//! Planet Nation Game Panel (Pterodactyl-based) control.
//!
//! The panel already signs people in with Planet Nation SSO, so the launcher **never asks for or
//! stores a panel API key**. Instead it opens the panel's own `/auth/planetnation` route in a
//! hidden window that shares the Planet Nation web session from the launcher sign-in. When the
//! panel finishes signing the user in, the resulting panel session cookies are copied into an
//! in-memory cookie jar and used for the panel's client API (`/api/client/...`) exactly like the
//! panel's own web UI does (session + XSRF token). Nothing is written to disk; quitting the
//! launcher ends the panel session, and signing out of Planet Nation drops it immediately.

use crate::config::PANEL_URL;
use crate::error::{AppError, Result};
use crate::state::AppState;
use futures_util::{SinkExt, StreamExt};
use reqwest::cookie::{CookieStore, Jar};
use reqwest::header::{ACCEPT, ORIGIN, REFERER};
use reqwest::Method;
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::{client::IntoClientRequest, Message};

pub const PANEL_WINDOW: &str = "panel-sso";

pub struct PanelSession {
    client: reqwest::Client,
    jar: Arc<Jar>,
    base: url::Url,
    pub account: Value,
}

pub async fn disconnect(state: &AppState) {
    *state.panel.lock().await = None;
    let senders: Vec<_> = state.consoles.lock().unwrap().drain().map(|(_, tx)| tx).collect();
    for tx in senders {
        let _ = tx.send("__close__".into());
    }
}

fn panel_base() -> url::Url {
    url::Url::parse(PANEL_URL).expect("valid PANEL_URL")
}

fn xsrf_token(jar: &Jar, base: &url::Url) -> Option<String> {
    let header = jar.cookies(base)?;
    let s = header.to_str().ok()?;
    s.split(';').map(str::trim).find_map(|kv| {
        kv.strip_prefix("XSRF-TOKEN=")
            .map(|v| percent_encoding::percent_decode_str(v).decode_utf8_lossy().into_owned())
    })
}

async fn request_inner(sess: &PanelSession, method: Method, path: &str, body: Option<Value>) -> Result<Value> {
    let url = sess.base.join(path).map_err(|e| AppError::msg(e.to_string()))?;
    let mut rb = sess
        .client
        .request(method, url)
        .header(ACCEPT, "application/json")
        .header("X-Requested-With", "XMLHttpRequest")
        .header(ORIGIN, PANEL_URL)
        .header(REFERER, format!("{PANEL_URL}/"));
    if let Some(x) = xsrf_token(&sess.jar, &sess.base) {
        rb = rb.header("X-XSRF-TOKEN", x);
    }
    if let Some(b) = body {
        rb = rb.json(&b);
    }
    let res = rb.send().await?;
    let status = res.status();
    if status.as_u16() == 401 || status.as_u16() == 419 {
        return Err(AppError::PanelNotConnected);
    }
    if status.as_u16() == 204 {
        return Ok(Value::Null);
    }
    let text = res.text().await?;
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::String(text));
    if !status.is_success() {
        let detail = v
            .pointer("/errors/0/detail")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| format!("Panel request failed (HTTP {status})"));
        return Err(AppError::Msg(detail));
    }
    Ok(v)
}

pub async fn request(state: &AppState, method: Method, path: &str, body: Option<Value>) -> Result<Value> {
    let guard = state.panel.lock().await;
    let sess = guard.as_ref().ok_or(AppError::PanelNotConnected)?;
    let r = request_inner(sess, method, path, body).await;
    drop(guard);
    if matches!(r, Err(AppError::PanelNotConnected)) {
        *state.panel.lock().await = None;
    }
    r
}

#[derive(Serialize)]
pub struct PanelStatus {
    connected: bool,
    url: String,
    account: Option<Value>,
}

#[tauri::command]
pub async fn panel_status(state: State<'_, AppState>) -> Result<PanelStatus> {
    let g = state.panel.lock().await;
    Ok(PanelStatus {
        connected: g.is_some(),
        url: PANEL_URL.to_string(),
        account: g.as_ref().map(|s| s.account.clone()),
    })
}

/// Sign in to the panel through its Planet Nation SSO. Silent when the user is already signed in
/// to Planet Nation; otherwise the window becomes visible so they can sign in / allow access.
#[tauri::command]
pub async fn panel_connect(app: AppHandle, state: State<'_, AppState>) -> Result<Value> {
    let _lock = state.panel_lock.lock().await;
    if let Some(s) = state.panel.lock().await.as_ref() {
        return Ok(s.account.clone());
    }
    if let Some(w) = app.get_webview_window(PANEL_WINDOW) {
        let _ = w.close();
    }
    let base = panel_base();
    let panel_host = base.host_str().unwrap_or_default().to_string();
    let start = base.join("/auth/planetnation").expect("valid url");

    let (tx, rx) = oneshot::channel::<std::result::Result<(), String>>();
    let tx = Arc::new(StdMutex::new(Some(tx)));
    let tx_load = tx.clone();
    let window = WebviewWindowBuilder::new(&app, PANEL_WINDOW, WebviewUrl::External(start))
        .title("Planet Nation Game Panel — sign in")
        .inner_size(520.0, 780.0)
        .center()
        .visible(false)
        .on_page_load(move |wv, payload| {
            if payload.event() != PageLoadEvent::Finished {
                return;
            }
            let u = payload.url();
            let on_panel = u.host_str() == Some(panel_host.as_str());
            if on_panel && u.path().starts_with("/auth/planetnation/callback") {
                // The callback normally redirects on; if it renders a page, it's an error — show it.
                let _ = wv.show();
                let _ = wv.set_focus();
                return;
            }
            if on_panel && u.path().starts_with("/auth/planetnation") {
                // A working SSO route answers with an HTTP redirect, so it never finishes loading
                // here. Finishing here means the panel served its normal page: SSO isn't installed.
                if let Some(t) = tx_load.lock().unwrap().take() {
                    let _ = t.send(Err(format!(
                        "The game panel doesn't have Planet Nation sign-in installed yet \
                         ({PANEL_URL}/auth/planetnation isn't set up). See docs/PANEL-SSO.md."
                    )));
                }
                return;
            }
            if on_panel && u.path().starts_with("/auth/login/checkpoint") {
                // Two-factor step after Planet Nation sign-in: let the user enter their code.
                let _ = wv.show();
                let _ = wv.set_focus();
                return;
            }
            if on_panel && u.path().starts_with("/auth/login") {
                // Panel showed its login page — usually an error flash (e.g. 2FA account). Show it.
                let _ = wv.show();
                if let Some(t) = tx_load.lock().unwrap().take() {
                    let _ = t.send(Err(
                        "The panel could not sign you in with Planet Nation. Check the panel window for details.".into(),
                    ));
                }
                return;
            }
            if on_panel {
                if let Some(t) = tx_load.lock().unwrap().take() {
                    let _ = t.send(Ok(()));
                }
                return;
            }
            // On planetnation.org: the user needs to sign in or allow access — show the window.
            let _ = wv.show();
            let _ = wv.set_focus();
        })
        .build()?;
    let tx_close = tx.clone();
    window.on_window_event(move |e| {
        if let tauri::WindowEvent::Destroyed = e {
            if let Some(t) = tx_close.lock().unwrap().take() {
                let _ = t.send(Err("Panel sign-in was cancelled.".into()));
            }
        }
    });

    // Watchdog: a silent SSO takes a few seconds. If nothing has happened after 20 s, show the
    // window so the user can see what the panel or Planet Nation is asking for.
    let watch = window.clone();
    let tx_watch = tx.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(20)).await;
        if tx_watch.lock().unwrap().is_some() {
            let _ = watch.show();
            let _ = watch.set_focus();
        }
    });

    let outcome = tokio::time::timeout(Duration::from_secs(10 * 60), rx).await;
    let result = match outcome {
        Ok(Ok(Ok(()))) => Ok(()),
        Ok(Ok(Err(e))) => Err(AppError::Msg(e)),
        Ok(Err(_)) => Err(AppError::msg("Panel sign-in was cancelled.")),
        Err(_) => Err(AppError::msg("Panel sign-in timed out.")),
    };
    if let Err(e) = result {
        // Leave a visible error page open for the user to read; otherwise close.
        if !window.is_visible().unwrap_or(false) {
            let _ = window.close();
        }
        return Err(e);
    }

    // Copy the panel session cookies into memory, then close the window.
    let cookies = window.cookies_for_url(base.clone())?;
    let _ = window.close();
    let jar = Arc::new(Jar::default());
    let secure = if base.scheme() == "https" { "; Secure" } else { "" };
    for c in cookies {
        jar.add_cookie_str(&format!("{}={}; Path=/{secure}", c.name(), c.value()), &base);
    }
    let client = reqwest::Client::builder()
        .user_agent(crate::config::USER_AGENT)
        .cookie_provider(jar.clone())
        .build()?;
    let mut sess = PanelSession { client, jar, base, account: Value::Null };
    let account = request_inner(&sess, Method::GET, "/api/client/account", None)
        .await
        .map_err(|e| match e {
            AppError::PanelNotConnected => AppError::msg("The panel session was not accepted. Please try again."),
            other => other,
        })?;
    sess.account = account.get("attributes").cloned().unwrap_or(account);
    let acc = sess.account.clone();
    *state.panel.lock().await = Some(sess);
    Ok(acc)
}

#[tauri::command]
pub async fn panel_disconnect(state: State<'_, AppState>) -> Result<()> {
    disconnect(&state).await;
    Ok(())
}

/// Generic, restricted proxy to the panel's client API. Only `/api/client/...` paths are allowed.
#[tauri::command]
pub async fn panel_request(
    state: State<'_, AppState>,
    method: String,
    path: String,
    body: Option<Value>,
) -> Result<Value> {
    if !path.starts_with("/api/client") || path.contains("..") || path.contains("://") {
        return Err(AppError::msg("That panel endpoint is not allowed."));
    }
    let method = match method.to_ascii_uppercase().as_str() {
        "GET" => Method::GET,
        "POST" => Method::POST,
        "PUT" => Method::PUT,
        "PATCH" => Method::PATCH,
        "DELETE" => Method::DELETE,
        _ => return Err(AppError::msg("Unsupported method.")),
    };
    request(&state, method, &path, body).await
}

// ---------------- live console (Wings websocket) ----------------

#[derive(Clone, Serialize)]
struct ConsoleEvent {
    server: String,
    event: String,
    args: Vec<Value>,
}

fn valid_server_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

async fn ws_credentials(state: &AppState, server: &str) -> Result<(String, String)> {
    let v = request(state, Method::GET, &format!("/api/client/servers/{server}/websocket"), None).await?;
    let token = v.pointer("/data/token").and_then(Value::as_str).unwrap_or_default().to_string();
    let socket = v.pointer("/data/socket").and_then(Value::as_str).unwrap_or_default().to_string();
    if token.is_empty() || socket.is_empty() {
        return Err(AppError::msg("The panel did not return console credentials."));
    }
    Ok((token, socket))
}

fn auth_msg(token: &str) -> Message {
    Message::Text(json!({"event": "auth", "args": [token]}).to_string().into())
}

async fn run_console(app: AppHandle, server: String, mut rx: mpsc::UnboundedReceiver<String>) -> Result<()> {
    let state = app.state::<AppState>();
    let (token, socket) = ws_credentials(&state, &server).await?;
    let mut req = socket.into_client_request().map_err(|e| AppError::msg(e.to_string()))?;
    req.headers_mut().insert("Origin", PANEL_URL.parse().expect("header"));
    let (ws, _) = tokio_tungstenite::connect_async(req)
        .await
        .map_err(|e| AppError::msg(format!("Console connection failed: {e}")))?;
    let (mut sink, mut stream) = ws.split();
    sink.send(auth_msg(&token)).await.map_err(|e| AppError::msg(e.to_string()))?;

    loop {
        tokio::select! {
            incoming = stream.next() => {
                let Some(Ok(msg)) = incoming else { break };
                let Message::Text(text) = msg else { continue };
                let Ok(v) = serde_json::from_str::<Value>(text.as_str()) else { continue };
                let event = v.get("event").and_then(Value::as_str).unwrap_or_default().to_string();
                let args = v.get("args").and_then(Value::as_array).cloned().unwrap_or_default();
                match event.as_str() {
                    "auth success" => {
                        let _ = sink.send(Message::Text(json!({"event":"send logs","args":[null]}).to_string().into())).await;
                    }
                    "token expiring" | "token expired" => {
                        if let Ok((t, _)) = ws_credentials(&state, &server).await {
                            let _ = sink.send(auth_msg(&t)).await;
                        }
                    }
                    _ => {}
                }
                let _ = app.emit("panel-console", ConsoleEvent { server: server.clone(), event, args });
            }
            cmd = rx.recv() => {
                match cmd {
                    None => break,
                    Some(c) if c == "__close__" => break,
                    Some(c) => {
                        let m = json!({"event": "send command", "args": [c]}).to_string();
                        if sink.send(Message::Text(m.into())).await.is_err() { break; }
                    }
                }
            }
        }
    }
    let _ = sink.close().await;
    Ok(())
}

#[tauri::command]
pub async fn console_open(app: AppHandle, state: State<'_, AppState>, server: String) -> Result<()> {
    if !valid_server_id(&server) {
        return Err(AppError::msg("Invalid server id."));
    }
    if state.panel.lock().await.is_none() {
        return Err(AppError::PanelNotConnected);
    }
    let (tx, rx) = mpsc::unbounded_channel();
    {
        let mut map = state.consoles.lock().unwrap();
        if map.contains_key(&server) {
            return Ok(());
        }
        map.insert(server.clone(), tx);
    }
    let app2 = app.clone();
    tauri::async_runtime::spawn(async move {
        let res = run_console(app2.clone(), server.clone(), rx).await;
        app2.state::<AppState>().consoles.lock().unwrap().remove(&server);
        let reason = res.err().map(|e| e.to_string()).unwrap_or_default();
        let _ = app2.emit(
            "panel-console",
            ConsoleEvent { server, event: "closed".into(), args: vec![Value::String(reason)] },
        );
    });
    Ok(())
}

#[tauri::command]
pub async fn console_send(state: State<'_, AppState>, server: String, command: String) -> Result<()> {
    let map = state.consoles.lock().unwrap();
    let tx = map.get(&server).ok_or_else(|| AppError::msg("Console is not connected."))?;
    tx.send(command).map_err(|_| AppError::msg("Console is not connected."))
}

#[tauri::command]
pub async fn console_close(state: State<'_, AppState>, server: String) -> Result<()> {
    if let Some(tx) = state.consoles.lock().unwrap().remove(&server) {
        let _ = tx.send("__close__".into());
    }
    Ok(())
}

// ---------------- installing files (plugins) on a panel server ----------------

/// Downloads a file (https only, up to 200 MB) and uploads it into a folder on a panel server
/// through the panel's own signed upload URL — the same way the panel's file manager uploads.
#[tauri::command]
pub async fn panel_install_file(
    state: State<'_, AppState>,
    server: String,
    directory: String,
    url: String,
    filename: String,
) -> Result<String> {
    if !valid_server_id(&server) {
        return Err(AppError::msg("Invalid server."));
    }
    if !directory.starts_with('/') || directory.contains("..") || directory.contains('\\') {
        return Err(AppError::msg("Invalid folder."));
    }
    let parsed = url::Url::parse(&url).map_err(|_| AppError::msg("Invalid download link."))?;
    if parsed.scheme() != "https" {
        return Err(AppError::msg("Only https downloads are allowed."));
    }
    let name = crate::content::sanitize_filename(&filename);
    const MAX: u64 = 200 * 1024 * 1024;
    let res = state.http.get(parsed).send().await?.error_for_status()?;
    if res.content_length().is_some_and(|n| n > MAX) {
        return Err(AppError::msg("That file is too big to upload (200 MB max)."));
    }
    let bytes = res.bytes().await?;
    if bytes.len() as u64 > MAX {
        return Err(AppError::msg("That file is too big to upload (200 MB max)."));
    }

    upload(&state, &server, &directory, &name, bytes.to_vec()).await?;
    Ok(name)
}

/// Uploads bytes into a folder on a panel server through the panel's signed upload URL.
async fn upload(state: &AppState, server: &str, directory: &str, name: &str, bytes: Vec<u8>) -> Result<()> {
    // Make sure the folder exists (ignore "already exists").
    let dir = directory.trim_end_matches('/');
    if let Some((parent, leaf)) = dir.rsplit_once('/') {
        if !leaf.is_empty() {
            let root = if parent.is_empty() { "/" } else { parent };
            let _ = request(state, Method::POST, &format!("/api/client/servers/{server}/files/create-folder"), Some(json!({"root": root, "name": leaf}))).await;
        }
    }
    let v = request(state, Method::GET, &format!("/api/client/servers/{server}/files/upload"), None).await?;
    let upload = v.pointer("/attributes/url").and_then(Value::as_str).ok_or_else(|| AppError::msg("The panel did not return an upload link."))?;
    let mut target = url::Url::parse(upload).map_err(|_| AppError::msg("The panel returned a bad upload link."))?;
    target.query_pairs_mut().append_pair("directory", if dir.is_empty() { "/" } else { dir });
    let part = reqwest::multipart::Part::bytes(bytes).file_name(name.to_string());
    let form = reqwest::multipart::Form::new().part("files", part);
    let r = state.http.post(target).multipart(form).send().await?;
    if !r.status().is_success() {
        return Err(AppError::msg(format!("The server rejected the upload (HTTP {}).", r.status())));
    }
    Ok(())
}

/// Server files the launcher may read and write directly on a panel server.
const EDITABLE: &[&str] = &["/server.properties", "/server-icon.png"];

fn check_file(server: &str, file: &str) -> Result<()> {
    if !valid_server_id(server) {
        return Err(AppError::msg("Invalid server."));
    }
    if !EDITABLE.contains(&file) {
        return Err(AppError::msg("That file can't be edited from the launcher."));
    }
    Ok(())
}

/// Writes a text file (server.properties) on a panel server. The panel expects the raw text as the body.
#[tauri::command]
pub async fn panel_write_file(state: State<'_, AppState>, server: String, file: String, text: String) -> Result<()> {
    check_file(&server, &file)?;
    if text.len() > 256 * 1024 {
        return Err(AppError::msg("That file is too big."));
    }
    let guard = state.panel.lock().await;
    let sess = guard.as_ref().ok_or(AppError::PanelNotConnected)?;
    let mut url = sess.base.join(&format!("/api/client/servers/{server}/files/write")).map_err(|e| AppError::msg(e.to_string()))?;
    url.query_pairs_mut().append_pair("file", &file);
    let mut rb = sess
        .client
        .post(url)
        .header(ACCEPT, "application/json")
        .header(reqwest::header::CONTENT_TYPE, "text/plain")
        .header("X-Requested-With", "XMLHttpRequest")
        .header(ORIGIN, PANEL_URL)
        .header(REFERER, format!("{PANEL_URL}/"));
    if let Some(x) = xsrf_token(&sess.jar, &sess.base) {
        rb = rb.header("X-XSRF-TOKEN", x);
    }
    let res = rb.body(text).send().await?;
    let status = res.status().as_u16();
    drop(guard);
    if status == 401 || status == 419 {
        *state.panel.lock().await = None;
        return Err(AppError::PanelNotConnected);
    }
    if !res.status().is_success() {
        return Err(AppError::msg(format!("The panel couldn't save {file} (HTTP {status}).")));
    }
    Ok(())
}

/// Reads a small binary file (the server icon) from a panel server as base64, or `None` if it doesn't exist.
#[tauri::command]
pub async fn panel_read_file_base64(state: State<'_, AppState>, server: String, file: String) -> Result<Option<String>> {
    use base64::Engine;
    check_file(&server, &file)?;
    let q = url::form_urlencoded::byte_serialize(file.as_bytes()).collect::<String>();
    let v = match request(&state, Method::GET, &format!("/api/client/servers/{server}/files/download?file={q}"), None).await {
        Ok(v) => v,
        Err(AppError::Msg(m)) if m.contains("404") || m.to_lowercase().contains("not found") || m.to_lowercase().contains("does not exist") => return Ok(None),
        Err(e) => return Err(e),
    };
    let link = v.pointer("/attributes/url").and_then(Value::as_str).ok_or_else(|| AppError::msg("The panel did not return a download link."))?;
    let link = url::Url::parse(link).map_err(|_| AppError::msg("The panel returned a bad download link."))?;
    let res = state.http.get(link).send().await?;
    if res.status().as_u16() == 404 {
        return Ok(None);
    }
    let bytes = res.error_for_status()?.bytes().await?;
    if bytes.len() > 1024 * 1024 {
        return Err(AppError::msg("That file is too big."));
    }
    Ok(Some(base64::engine::general_purpose::STANDARD.encode(bytes)))
}

/// Uploads a 64×64 PNG (base64) as the panel server's `server-icon.png`.
#[tauri::command]
pub async fn panel_set_icon(state: State<'_, AppState>, server: String, png: String) -> Result<()> {
    use base64::Engine;
    check_file(&server, "/server-icon.png")?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(png.trim()).map_err(|_| AppError::msg("That isn't a valid image."))?;
    crate::localserver::check_server_icon(&bytes)?;
    upload(&state, &server, "/", "server-icon.png", bytes).await
}

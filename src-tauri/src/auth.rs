//! "Log in with Planet Nation" — OpenID Connect Authorization Code flow with PKCE (S256).
//!
//! * Public client: no client secret exists anywhere in the launcher.
//! * The sign-in page opens in a separate window that has **no IPC access**; the redirect back to
//!   `org.planetnation.launcher:/callback` is intercepted before it loads.
//! * `state` is checked on return; the code is single-use and bound to our PKCE verifier.
//! * The access token lives in memory only. The refresh token (rotates on every use) is the only
//!   thing persisted, and it goes into the OS keychain — never into a file.

use crate::config::*;
use crate::error::{AppError, Result};
use crate::state::AppState;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::oneshot;

pub const LOGIN_WINDOW: &str = "pn-login";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PnUser {
    pub sub: String,
    pub preferred_username: Option<String>,
    pub name: Option<String>,
    pub email: Option<String>,
    pub email_verified: Option<bool>,
    /// Standard OIDC profile picture URL, if Planet Nation provides one.
    pub picture: Option<String>,
}

pub struct PnSession {
    pub access_token: String,
    pub expires_at: Instant,
    pub user: PnUser,
}

pub fn random_token(bytes: usize) -> String {
    let mut b = vec![0u8; bytes];
    rand::thread_rng().fill_bytes(&mut b);
    URL_SAFE_NO_PAD.encode(b)
}

fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

// ---------- keychain ----------

fn keyring_entry() -> Result<keyring::Entry> {
    keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER).map_err(|e| AppError::msg(format!("Keychain unavailable: {e}")))
}

fn load_refresh_token() -> Option<String> {
    keyring_entry().ok()?.get_password().ok()
}

fn save_refresh_token(token: &str) -> Result<()> {
    keyring_entry()?
        .set_password(token)
        .map_err(|e| AppError::msg(format!("Could not save sign-in to the keychain: {e}")))
}

fn forget_refresh_token() {
    if let Ok(e) = keyring_entry() {
        let _ = e.delete_credential();
    }
}

// ---------- token endpoint ----------

struct Tokens {
    access_token: String,
    expires_in: u64,
    refresh_token: Option<String>,
}

async fn token_request(http: &reqwest::Client, form: &[(&str, &str)]) -> Result<Tokens> {
    let res = http.post(format!("{PN_ISSUER}/oauth/token")).form(form).send().await?;
    let status = res.status();
    let body: Value = res.json().await.unwrap_or(Value::Null);
    if !status.is_success() || body.get("access_token").is_none() {
        let err = body.get("error").and_then(Value::as_str).unwrap_or("unknown_error");
        let desc = body.get("error_description").and_then(Value::as_str).unwrap_or("");
        return Err(AppError::msg(format!("Planet Nation sign-in failed ({err}) {desc}").trim().to_string()));
    }
    Ok(Tokens {
        access_token: body["access_token"].as_str().unwrap_or_default().to_string(),
        expires_in: body.get("expires_in").and_then(Value::as_u64).unwrap_or(3600),
        refresh_token: body.get("refresh_token").and_then(Value::as_str).map(str::to_string),
    })
}

async fn fetch_userinfo(http: &reqwest::Client, access_token: &str) -> Result<PnUser> {
    let res = http
        .get(format!("{PN_ISSUER}/oauth/userinfo"))
        .bearer_auth(access_token)
        .send()
        .await?
        .error_for_status()?;
    let user: PnUser = res.json().await?;
    if user.sub.is_empty() {
        return Err(AppError::msg("Planet Nation did not return an account ID."));
    }
    Ok(user)
}

async fn finish(state: &AppState, tokens: Tokens) -> Result<PnUser> {
    if let Some(rt) = &tokens.refresh_token {
        save_refresh_token(rt)?;
    }
    let user = fetch_userinfo(&state.http, &tokens.access_token).await?;
    *state.pn.lock().await = Some(PnSession {
        access_token: tokens.access_token,
        expires_at: Instant::now() + Duration::from_secs(tokens.expires_in.saturating_sub(60)),
        user: user.clone(),
    });
    Ok(user)
}

async fn refresh(state: &AppState) -> Result<PnUser> {
    let rt = load_refresh_token().ok_or(AppError::NotSignedIn)?;
    match token_request(
        &state.http,
        &[("grant_type", "refresh_token"), ("refresh_token", &rt), ("client_id", PN_CLIENT_ID)],
    )
    .await
    {
        Ok(t) => finish(state, t).await,
        Err(e) => {
            // Expired / revoked (e.g. removed at planetnation.org/account/apps) → sign in again.
            if e.to_string().contains("invalid_grant") || e.to_string().contains("invalid_client") {
                forget_refresh_token();
            }
            Err(e)
        }
    }
}

/// Returns a valid access token, refreshing it if it is about to expire.
pub async fn access_token(state: &AppState) -> Result<String> {
    {
        let guard = state.pn.lock().await;
        if let Some(s) = guard.as_ref() {
            if Instant::now() < s.expires_at {
                return Ok(s.access_token.clone());
            }
        }
    }
    refresh(state).await?;
    let guard = state.pn.lock().await;
    Ok(guard.as_ref().ok_or(AppError::NotSignedIn)?.access_token.clone())
}

// ---------- commands ----------

/// Silent sign-in on startup using the refresh token in the keychain.
#[tauri::command]
pub async fn pn_restore(state: State<'_, AppState>) -> Result<Option<PnUser>> {
    if let Some(s) = state.pn.lock().await.as_ref() {
        return Ok(Some(s.user.clone()));
    }
    if load_refresh_token().is_none() {
        return Ok(None);
    }
    match refresh(&state).await {
        Ok(u) => Ok(Some(u)),
        Err(AppError::NotSignedIn) => Ok(None),
        Err(e) if e.to_string().contains("invalid_grant") => Ok(None),
        Err(e) => Err(e),
    }
}

#[tauri::command]
pub async fn pn_user(state: State<'_, AppState>) -> Result<Option<PnUser>> {
    Ok(state.pn.lock().await.as_ref().map(|s| s.user.clone()))
}

/// Interactive sign-in in a dedicated window.
#[tauri::command]
pub async fn pn_login(app: AppHandle, state: State<'_, AppState>) -> Result<PnUser> {
    if let Some(w) = app.get_webview_window(LOGIN_WINDOW) {
        let _ = w.set_focus();
        return Err(AppError::msg("The sign-in window is already open."));
    }
    let _guard = state.login_lock.try_lock().map_err(|_| AppError::msg("Sign-in already in progress."))?;

    let verifier = random_token(48);
    let csrf_state = random_token(24);
    let nonce = random_token(24);
    let mut auth_url = url::Url::parse(&format!("{PN_ISSUER}/oauth/authorize")).expect("valid issuer");
    auth_url
        .query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", PN_CLIENT_ID)
        .append_pair("redirect_uri", PN_REDIRECT_URI)
        .append_pair("scope", PN_SCOPES)
        .append_pair("state", &csrf_state)
        .append_pair("nonce", &nonce)
        .append_pair("code_challenge", &pkce_challenge(&verifier))
        .append_pair("code_challenge_method", "S256");

    let (tx, rx) = oneshot::channel::<Option<url::Url>>();
    let tx = Arc::new(Mutex::new(Some(tx)));
    let tx_nav = tx.clone();
    let window = WebviewWindowBuilder::new(&app, LOGIN_WINDOW, WebviewUrl::External(auth_url))
        .title("Sign in with Planet Nation")
        .inner_size(520.0, 780.0)
        .center()
        .on_navigation(move |u| {
            if u.scheme() == PN_REDIRECT_SCHEME {
                if let Some(t) = tx_nav.lock().unwrap().take() {
                    let _ = t.send(Some(u.clone()));
                }
                return false; // never actually load the redirect
            }
            true
        })
        .build()?;
    let tx_close = tx.clone();
    window.on_window_event(move |e| {
        if let tauri::WindowEvent::Destroyed = e {
            if let Some(t) = tx_close.lock().unwrap().take() {
                let _ = t.send(None);
            }
        }
    });

    let result = tokio::time::timeout(Duration::from_secs(15 * 60), rx).await;
    let _ = window.close();
    let callback = match result {
        Ok(Ok(Some(u))) => u,
        Ok(_) => return Err(AppError::msg("Sign-in was cancelled.")),
        Err(_) => return Err(AppError::msg("Sign-in timed out. Please try again.")),
    };

    let q: std::collections::HashMap<String, String> = callback.query_pairs().into_owned().collect();
    if q.get("state").map(String::as_str) != Some(csrf_state.as_str()) {
        return Err(AppError::msg("Sign-in response did not match (state mismatch). Please try again."));
    }
    if let Some(err) = q.get("error") {
        return Err(AppError::msg(match err.as_str() {
            "access_denied" => "You cancelled the Planet Nation sign-in.".to_string(),
            other => format!("Planet Nation sign-in error: {other}"),
        }));
    }
    if let Some(iss) = q.get("iss") {
        if iss.trim_end_matches('/') != PN_ISSUER {
            return Err(AppError::msg("Sign-in response came from an unexpected issuer."));
        }
    }
    let code = q.get("code").ok_or_else(|| AppError::msg("No authorization code returned."))?;

    let tokens = token_request(
        &state.http,
        &[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", PN_REDIRECT_URI),
            ("client_id", PN_CLIENT_ID),
            ("code_verifier", &verifier),
        ],
    )
    .await?;
    finish(&state, tokens).await
}

/// Sign out: revoke the refresh token, wipe it from the keychain, drop the panel session and end
/// the Planet Nation web session used by the sign-in window.
#[tauri::command]
pub async fn pn_logout(app: AppHandle, state: State<'_, AppState>) -> Result<()> {
    if let Some(rt) = load_refresh_token() {
        let _ = state
            .http
            .post(format!("{PN_ISSUER}/oauth/revoke"))
            .form(&[("token", rt.as_str()), ("client_id", PN_CLIENT_ID)])
            .send()
            .await;
    }
    forget_refresh_token();
    *state.pn.lock().await = None;
    crate::panel::disconnect(&state).await;

    // End the Planet Nation cookie session shared by the login/panel windows.
    let logout = format!("{PN_ISSUER}/oauth/logout?client_id={PN_CLIENT_ID}");
    if let Ok(u) = url::Url::parse(&logout) {
        if let Ok(w) = WebviewWindowBuilder::new(&app, "pn-logout", WebviewUrl::External(u)).visible(false).build() {
            tokio::time::sleep(Duration::from_secs(3)).await;
            let _ = w.close();
        }
    }
    Ok(())
}

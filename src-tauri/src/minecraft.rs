//! Minecraft accounts, skins and capes.
//!
//! Microsoft sign-in is done by Prism (it owns the Microsoft refresh tokens). To change a skin or
//! cape we need the short-lived Minecraft access token Prism keeps for each account (`ygg`, valid
//! ~24 h). It is read here, used only for the one request to Mojang's official
//! `api.minecraftservices.com`, and never sent to the UI, logged or stored anywhere else.

use crate::config::prism_root;
use crate::error::{AppError, Result};
use crate::state::AppState;
use serde_json::{json, Value};
use tauri::{AppHandle, State};

const MC_API: &str = "https://api.minecraftservices.com/minecraft/profile";

fn read_accounts() -> Value {
    std::fs::read_to_string(prism_root().join("accounts.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null)
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn valid_uuid(u: &str) -> bool {
    !u.is_empty() && u.len() <= 36 && u.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// Accounts known to Prism — display data only (no tokens).
#[tauri::command]
pub async fn mc_accounts() -> Result<Vec<Value>> {
    let v = read_accounts();
    Ok(v["accounts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let p = a.get("profile")?;
            let name = p.get("name").and_then(Value::as_str)?;
            let exp = a.pointer("/ygg/exp").and_then(Value::as_i64).unwrap_or(0);
            Some(json!({
                "name": name,
                "uuid": p.get("id").and_then(Value::as_str),
                "type": a.get("type").and_then(Value::as_str).unwrap_or("MSA"),
                "active": a.get("active").and_then(Value::as_bool).unwrap_or(false),
                "skin_url": p.pointer("/skin/url").and_then(Value::as_str),
                "skin_variant": p.pointer("/skin/variant").and_then(Value::as_str),
                "cape_id": p.get("cape").and_then(Value::as_str),
                "capes": p.get("capes").cloned().unwrap_or(json!([])),
                "session_valid": exp > now() + 60,
            }))
        })
        .collect())
}

fn mc_token(uuid: &str) -> Result<(String, String)> {
    if !valid_uuid(uuid) {
        return Err(AppError::msg("Invalid account."));
    }
    let want = uuid.replace('-', "").to_ascii_lowercase();
    let v = read_accounts();
    let acc = v["accounts"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|a| a.pointer("/profile/id").and_then(Value::as_str).map(|i| i.replace('-', "").to_ascii_lowercase()) == Some(want.clone()))
        .ok_or_else(|| AppError::msg("That Minecraft account isn't in the launcher any more."))?;
    let name = acc.pointer("/profile/name").and_then(Value::as_str).unwrap_or("this account").to_string();
    let token = acc.pointer("/ygg/token").and_then(Value::as_str).unwrap_or_default();
    let exp = acc.pointer("/ygg/exp").and_then(Value::as_i64).unwrap_or(0);
    if token.is_empty() || exp <= now() + 30 {
        return Err(AppError::msg(format!(
            "The Minecraft session for {name} has expired."
        )));
    }
    Ok((token.to_string(), name))
}

/// A valid Minecraft token for the account, renewing the session first if it has expired.
async fn token(app: &AppHandle, state: &AppState, uuid: &str) -> Result<(String, String)> {
    match mc_token(uuid) {
        Ok(t) => Ok(t),
        Err(e) if e.to_string().contains("has expired") => {
            crate::msa::refresh(app, &state.http, uuid).await?;
            mc_token(uuid)
        }
        Err(e) => Err(e),
    }
}

async fn check(res: reqwest::Response, name: &str) -> Result<Value> {
    let status = res.status();
    let text = res.text().await.unwrap_or_default();
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    match status.as_u16() {
        200..=299 => Ok(v),
        401 => Err(AppError::msg(format!(
            "Mojang rejected the session for {name}. Press Play once with this account to refresh it, then try again."
        ))),
        429 => Err(AppError::msg("Mojang is rate-limiting skin changes. Wait a minute and try again.")),
        _ => {
            let msg = v
                .get("errorMessage")
                .or_else(|| v.get("error"))
                .and_then(Value::as_str)
                .unwrap_or("Mojang refused the change.")
                .to_string();
            Err(AppError::Msg(msg))
        }
    }
}

fn variant(v: &str) -> Result<&'static str> {
    match v.to_ascii_lowercase().as_str() {
        "classic" | "wide" | "steve" => Ok("classic"),
        "slim" | "alex" => Ok("slim"),
        _ => Err(AppError::msg("Skin model must be classic or slim.")),
    }
}

/// Live profile from Mojang: all skins and capes the account owns, with which are active.
#[tauri::command]
pub async fn mc_profile(app: AppHandle, state: State<'_, AppState>, uuid: String) -> Result<Value> {
    let (token, name) = token(&app, &state, &uuid).await?;
    check(state.http.get(MC_API).bearer_auth(token).send().await?, &name).await
}

/// Upload a skin PNG (64×64 or legacy 64×32).
#[tauri::command]
pub async fn mc_skin_upload(app: AppHandle, state: State<'_, AppState>, uuid: String, model: String, png: Vec<u8>) -> Result<Value> {
    let (token, name) = token(&app, &state, &uuid).await?;
    if png.len() > 64 * 1024 || !png.starts_with(&[0x89, b'P', b'N', b'G']) {
        return Err(AppError::msg("That isn't a skin file — pick a 64×64 PNG."));
    }
    let part = reqwest::multipart::Part::bytes(png).file_name("skin.png").mime_str("image/png")?;
    let form = reqwest::multipart::Form::new().text("variant", variant(&model)?).part("file", part);
    check(state.http.post(format!("{MC_API}/skins")).bearer_auth(token).multipart(form).send().await?, &name).await
}

/// Apply a skin from a public URL (e.g. a Planet Nation Skin Library `direct_url`).
#[tauri::command]
pub async fn mc_skin_url(app: AppHandle, state: State<'_, AppState>, uuid: String, model: String, url: String) -> Result<Value> {
    let (token, name) = token(&app, &state, &uuid).await?;
    if !url.starts_with("https://") {
        return Err(AppError::msg("Skin links must be https."));
    }
    let body = json!({"variant": variant(&model)?, "url": url});
    check(state.http.post(format!("{MC_API}/skins")).bearer_auth(token).json(&body).send().await?, &name).await
}

/// Go back to the default skin.
#[tauri::command]
pub async fn mc_skin_reset(app: AppHandle, state: State<'_, AppState>, uuid: String) -> Result<Value> {
    let (token, name) = token(&app, &state, &uuid).await?;
    check(state.http.delete(format!("{MC_API}/skins/active")).bearer_auth(token).send().await?, &name).await
}

/// Show one of the account's capes, or hide the cape (`cape_id = None`).
#[tauri::command]
pub async fn mc_cape(app: AppHandle, state: State<'_, AppState>, uuid: String, cape_id: Option<String>) -> Result<Value> {
    let (token, name) = token(&app, &state, &uuid).await?;
    let url = format!("{MC_API}/capes/active");
    let req = match cape_id {
        Some(id) if !id.is_empty() => {
            if !id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
                return Err(AppError::msg("Invalid cape."));
            }
            state.http.put(url).json(&json!({"capeId": id}))
        }
        _ => state.http.delete(url),
    };
    check(req.bearer_auth(token).send().await?, &name).await
}

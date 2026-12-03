//! Microsoft / Minecraft accounts, managed inside PN Launcher (no Prism window needed).
//!
//! Same flow Prism uses: Microsoft device-code sign-in → Xbox Live → XSTS → Minecraft token →
//! entitlements → profile. Accounts are written to Prism's `accounts.json` in Prism's own format
//! (format version 3), so Prism launches the game with them and keeps refreshing them.
//!
//! The Microsoft app ID is public (it's a "public client" with no secret). By default it is the
//! one Prism Launcher ships, so Prism can refresh the accounts; override with PN_MSA_CLIENT_ID at
//! build time to use your own Azure app (it must be approved for the Minecraft API).

use crate::config::prism_root;
use crate::error::{AppError, Result};
use crate::state::AppState;
use base64::Engine;
use serde::Serialize;
use serde_json::{json, Value};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

pub const MSA_CLIENT_ID: &str = match option_env!("PN_MSA_CLIENT_ID") {
    Some(v) if !v.is_empty() => v,
    _ => "c36a9fb6-4f2a-41ff-90bd-ae7cc92031eb",
};
const MS: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0";
const SCOPE: &str = "XboxLive.signin offline_access";

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn accounts_path() -> std::path::PathBuf {
    prism_root().join("accounts.json")
}

fn read_accounts() -> Value {
    std::fs::read_to_string(accounts_path())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| json!({"accounts": [], "formatVersion": 3}))
}

fn write_accounts(v: &Value) -> Result<()> {
    std::fs::create_dir_all(prism_root())?;
    let tmp = accounts_path().with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(v)?)?;
    std::fs::rename(tmp, accounts_path())?;
    Ok(())
}

/// Prism rewrites accounts.json from memory while it runs, so only edit it when it isn't running.
fn ensure_prism_idle() -> Result<()> {
    if !crate::prism::scan_running().is_empty() {
        return Err(AppError::msg("Close Minecraft first — accounts can't change while the game is running."));
    }
    Ok(())
}

#[derive(Clone, Serialize)]
struct Progress {
    stage: String,
    message: String,
}

fn progress(app: &AppHandle, stage: &str, message: impl Into<String>) {
    let _ = app.emit("msa-progress", Progress { stage: stage.into(), message: message.into() });
}

// ---------------- token chain ----------------

struct MsTokens {
    access: String,
    refresh: String,
    exp: i64,
    ext_expires_in: i64,
}

async fn ms_token(http: &reqwest::Client, form: &[(&str, &str)]) -> std::result::Result<MsTokens, String> {
    let res = http.post(format!("{MS}/token")).form(form).send().await.map_err(|e| e.to_string())?;
    let v: Value = res.json().await.map_err(|e| e.to_string())?;
    if let Some(err) = v.get("error").and_then(Value::as_str) {
        return Err(err.to_string());
    }
    Ok(MsTokens {
        access: v["access_token"].as_str().unwrap_or_default().to_string(),
        refresh: v["refresh_token"].as_str().unwrap_or_default().to_string(),
        exp: now() + v["expires_in"].as_i64().unwrap_or(3600),
        ext_expires_in: v["ext_expires_in"].as_i64().unwrap_or(3600),
    })
}

fn xbox_exp(v: &Value) -> i64 {
    v["NotAfter"]
        .as_str()
        .and_then(|s| chrono_like_parse(s))
        .unwrap_or(now() + 3600 * 16)
}

/// Parses "2026-12-03T10:00:00.1234567Z" without pulling in a date crate.
fn chrono_like_parse(s: &str) -> Option<i64> {
    let (date, time) = s.split_once('T')?;
    let mut d = date.split('-').map(|x| x.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let t: Vec<i64> = time.trim_end_matches('Z').split(['.', ':']).take(3).filter_map(|x| x.parse().ok()).collect();
    if t.len() < 3 {
        return None;
    }
    // days from civil (Howard Hinnant's algorithm)
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = if y2 >= 0 { y2 } else { y2 - 399 } / 400;
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(days * 86400 + t[0] * 3600 + t[1] * 60 + t[2])
}

/// Everything after Microsoft sign-in. Returns the Prism account JSON.
async fn finish_account(app: &AppHandle, http: &reqwest::Client, ms: MsTokens) -> Result<Value> {
    progress(app, "xbox", "Signing in to Xbox Live…");
    let xbl: Value = http
        .post("https://user.auth.xboxlive.com/user/authenticate")
        .header("Accept", "application/json")
        .json(&json!({
            "Properties": {"AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": format!("d={}", ms.access)},
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT"
        }))
        .send()
        .await?
        .error_for_status()
        .map_err(|_| AppError::msg("Xbox Live sign-in failed. Try again in a moment."))?
        .json()
        .await?;
    let xbl_token = xbl["Token"].as_str().unwrap_or_default().to_string();
    let uhs = xbl.pointer("/DisplayClaims/xui/0/uhs").and_then(Value::as_str).unwrap_or_default().to_string();

    let xsts_res = http
        .post("https://xsts.auth.xboxlive.com/xsts/authorize")
        .header("Accept", "application/json")
        .json(&json!({
            "Properties": {"SandboxId": "RETAIL", "UserTokens": [xbl_token]},
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT"
        }))
        .send()
        .await?;
    let xsts_status = xsts_res.status();
    let xsts: Value = xsts_res.json().await.unwrap_or(Value::Null);
    if !xsts_status.is_success() {
        let msg = match xsts["XErr"].as_i64() {
            Some(2148916233) => "This Microsoft account has no Xbox profile yet. Sign in once at xbox.com to create one, then try again.",
            Some(2148916235) => "Xbox Live isn't available in your country.",
            Some(2148916236) | Some(2148916237) => "This account needs adult verification on xbox.com first.",
            Some(2148916238) => "This is a child account — an adult needs to add it to a Microsoft Family first.",
            _ => "Xbox Live refused the sign-in (XSTS).",
        };
        return Err(AppError::msg(msg));
    }
    let xsts_token = xsts["Token"].as_str().unwrap_or_default().to_string();

    progress(app, "minecraft", "Signing in to Minecraft…");
    let mc: Value = http
        .post("https://api.minecraftservices.com/authentication/login_with_xbox")
        .json(&json!({"identityToken": format!("XBL3.0 x={uhs};{xsts_token}")}))
        .send()
        .await?
        .error_for_status()
        .map_err(|_| AppError::msg("Minecraft sign-in failed. Try again in a moment."))?
        .json()
        .await?;
    let mc_token = mc["access_token"].as_str().unwrap_or_default().to_string();
    let mc_exp = now() + mc["expires_in"].as_i64().unwrap_or(86400);

    progress(app, "profile", "Loading your Minecraft profile…");
    let ent: Value = http
        .get("https://api.minecraftservices.com/entitlements/mcstore")
        .bearer_auth(&mc_token)
        .send()
        .await?
        .json()
        .await
        .unwrap_or(Value::Null);
    let owns = ent["items"].as_array().map(|a| !a.is_empty()).unwrap_or(false);
    let prof_res = http.get("https://api.minecraftservices.com/minecraft/profile").bearer_auth(&mc_token).send().await?;
    if prof_res.status().as_u16() == 404 {
        return Err(AppError::msg(if owns {
            "This account owns Minecraft but hasn't picked a player name yet. Set one at minecraft.net, then try again."
        } else {
            "This Microsoft account doesn't own Minecraft: Java Edition."
        }));
    }
    let prof: Value = prof_res.error_for_status()?.json().await?;
    let skin = prof["skins"].as_array().and_then(|s| s.iter().find(|x| x["state"] == "ACTIVE")).cloned().unwrap_or(Value::Null);
    let mut skin_data = String::new();
    if let Some(u) = skin["url"].as_str() {
        if let Ok(r) = http.get(u.replace("http://", "https://")).send().await {
            if let Ok(b) = r.bytes().await {
                skin_data = base64::engine::general_purpose::STANDARD.encode(b);
            }
        }
    }
    let capes: Vec<Value> = prof["capes"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| json!({"id": c["id"], "url": c["url"], "alias": c["alias"]}))
        .collect();
    let active_cape = prof["capes"].as_array().and_then(|a| a.iter().find(|c| c["state"] == "ACTIVE")).and_then(|c| c["id"].as_str()).unwrap_or("");
    let iat = now();
    Ok(json!({
        "type": "MSA",
        "active": false,
        "msa-client-id": MSA_CLIENT_ID,
        "msa": {"token": ms.access, "refresh_token": ms.refresh, "exp": ms.exp, "iat": iat, "extra": {"ext_expires_in": ms.ext_expires_in}},
        "utoken": {"token": xbl["Token"], "exp": xbox_exp(&xbl), "iat": iat, "extra": {"uhs": uhs}},
        "xrp-mc": {"token": xsts_token, "exp": xbox_exp(&xsts), "iat": iat, "extra": {"uhs": uhs}},
        "ygg": {"token": mc_token, "exp": mc_exp, "iat": iat},
        "entitlement": {"ownsMinecraft": owns, "canPlayMinecraft": owns},
        "profile": {
            "id": prof["id"],
            "name": prof["name"],
            "skin": {"id": skin["id"].as_str().unwrap_or_default(), "url": skin["url"].as_str().unwrap_or_default(), "variant": skin["variant"].as_str().unwrap_or("CLASSIC"), "data": skin_data},
            "capes": capes,
            "cape": active_cape,
        },
    }))
}

fn upsert(account: Value) -> Result<String> {
    let mut all = read_accounts();
    let id = account.pointer("/profile/id").and_then(Value::as_str).unwrap_or_default().to_string();
    let name = account.pointer("/profile/name").and_then(Value::as_str).unwrap_or_default().to_string();
    let list = all["accounts"].as_array_mut().ok_or_else(|| AppError::msg("accounts.json is damaged."))?;
    let first = list.is_empty();
    let mut acc = account;
    if let Some(existing) = list.iter_mut().find(|a| a.pointer("/profile/id").and_then(Value::as_str) == Some(id.as_str())) {
        acc["active"] = existing["active"].clone();
        *existing = acc;
    } else {
        acc["active"] = json!(first);
        list.push(acc);
    }
    all["formatVersion"] = json!(3);
    write_accounts(&all)?;
    Ok(name)
}

// ---------------- commands ----------------

#[derive(Serialize)]
pub struct DeviceCode {
    user_code: String,
    verification_uri: String,
    expires_in: i64,
}

/// Starts Microsoft sign-in. Shows a short code the user enters at microsoft.com/link; the rest
/// happens in the background and is reported with `msa-progress` events.
#[tauri::command]
pub async fn msa_start(app: AppHandle, state: State<'_, AppState>) -> Result<DeviceCode> {
    ensure_prism_idle()?;
    let v: Value = state
        .http
        .post(format!("{MS}/devicecode"))
        .form(&[("client_id", MSA_CLIENT_ID), ("scope", SCOPE)])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let device_code = v["device_code"].as_str().unwrap_or_default().to_string();
    let interval = v["interval"].as_u64().unwrap_or(5).max(2);
    let expires_in = v["expires_in"].as_i64().unwrap_or(900);
    let out = DeviceCode {
        user_code: v["user_code"].as_str().unwrap_or_default().to_string(),
        verification_uri: v["verification_uri"].as_str().unwrap_or("https://www.microsoft.com/link").to_string(),
        expires_in,
    };
    let gen = state.msa_gen.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    let app2 = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app2.state::<AppState>();
        let deadline = now() + expires_in;
        let mut wait = interval;
        loop {
            tokio::time::sleep(Duration::from_secs(wait)).await;
            if state.msa_gen.load(std::sync::atomic::Ordering::SeqCst) != gen {
                return; // cancelled or restarted
            }
            if now() > deadline {
                progress(&app2, "error", "The sign-in code expired. Start again.");
                return;
            }
            match ms_token(
                &state.http,
                &[("grant_type", "urn:ietf:params:oauth:grant-type:device_code"), ("client_id", MSA_CLIENT_ID), ("device_code", &device_code)],
            )
            .await
            {
                Ok(t) => {
                    let r = async {
                        let acc = finish_account(&app2, &state.http, t).await?;
                        ensure_prism_idle()?;
                        upsert(acc)
                    }
                    .await;
                    match r {
                        Ok(name) => progress(&app2, "done", name),
                        Err(e) => progress(&app2, "error", e.to_string()),
                    }
                    return;
                }
                Err(e) if e == "authorization_pending" => {}
                Err(e) if e == "slow_down" => wait += 5,
                Err(e) if e == "authorization_declined" => return progress(&app2, "error", "Sign-in was declined."),
                Err(e) if e == "expired_token" => return progress(&app2, "error", "The sign-in code expired. Start again."),
                Err(e) => return progress(&app2, "error", format!("Microsoft sign-in failed ({e}).")),
            }
        }
    });
    Ok(out)
}

#[tauri::command]
pub async fn msa_cancel(state: State<'_, AppState>) -> Result<()> {
    state.msa_gen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    Ok(())
}

fn find_index(all: &Value, uuid: &str) -> Option<usize> {
    let want = uuid.replace('-', "").to_ascii_lowercase();
    all["accounts"].as_array()?.iter().position(|a| {
        a.pointer("/profile/id").and_then(Value::as_str).map(|i| i.replace('-', "").to_ascii_lowercase()) == Some(want.clone())
    })
}

/// Removes an account from the launcher (and Prism).
#[tauri::command]
pub async fn msa_remove(uuid: String) -> Result<()> {
    ensure_prism_idle()?;
    let mut all = read_accounts();
    let i = find_index(&all, &uuid).ok_or_else(|| AppError::msg("Account not found."))?;
    let list = all["accounts"].as_array_mut().unwrap();
    let was_active = list[i]["active"].as_bool().unwrap_or(false);
    list.remove(i);
    if was_active {
        if let Some(first) = list.first_mut() {
            first["active"] = json!(true);
        }
    }
    write_accounts(&all)
}

/// Makes an account Prism's default.
#[tauri::command]
pub async fn msa_set_default(uuid: String) -> Result<()> {
    ensure_prism_idle()?;
    let mut all = read_accounts();
    let i = find_index(&all, &uuid).ok_or_else(|| AppError::msg("Account not found."))?;
    for (n, a) in all["accounts"].as_array_mut().unwrap().iter_mut().enumerate() {
        a["active"] = json!(n == i);
    }
    write_accounts(&all)
}

/// Renews an account's Minecraft session with its saved Microsoft refresh token.
pub async fn refresh(app: &AppHandle, http: &reqwest::Client, uuid: &str) -> Result<()> {
    ensure_prism_idle()?;
    let all = read_accounts();
    let i = find_index(&all, uuid).ok_or_else(|| AppError::msg("Account not found."))?;
    let acc = &all["accounts"][i];
    let client = acc["msa-client-id"].as_str().unwrap_or(MSA_CLIENT_ID).to_string();
    let rt = acc.pointer("/msa/refresh_token").and_then(Value::as_str).unwrap_or_default().to_string();
    if rt.is_empty() {
        return Err(AppError::msg("This account needs to sign in again. Remove it and add it back."));
    }
    let ms = ms_token(http, &[("grant_type", "refresh_token"), ("client_id", &client), ("refresh_token", &rt), ("scope", SCOPE)])
        .await
        .map_err(|_| AppError::msg("Microsoft sign-in has expired for this account. Remove it and add it back."))?;
    let mut fresh = finish_account(app, http, ms).await?;
    fresh["msa-client-id"] = json!(client);
    upsert(fresh)?;
    Ok(())
}

#[tauri::command]
pub async fn msa_refresh(app: AppHandle, state: State<'_, AppState>, uuid: String) -> Result<()> {
    refresh(&app, &state.http, &uuid).await
}

#[cfg(test)]
mod tests {
    #[test]
    fn parses_xbox_dates() {
        assert_eq!(super::chrono_like_parse("1970-01-02T00:00:00Z"), Some(86400));
        assert_eq!(super::chrono_like_parse("2026-12-03T10:00:00.1234567Z"), Some(1796292000));
    }
}

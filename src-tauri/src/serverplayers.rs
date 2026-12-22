//! Players on a server on this PC: who's online, the whitelist, operators and bans.
//!
//! While the server runs, changes are sent as console commands (`whitelist add`, `op`, `ban` …) so
//! the server updates its own files and applies them at once. While it's stopped, the launcher
//! edits `whitelist.json`, `ops.json`, `banned-players.json` and `banned-ips.json` itself, the same
//! way the server would, looking up the player's UUID first.

use crate::error::{AppError, Result};
use crate::localserver::{log_since, log_total, read_meta, server_dir, set_property, write_stdin};
use crate::state::AppState;
use regex::Regex;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};

/// Players online per server, from the console's "joined/left the game" lines.
static ONLINE: LazyLock<Mutex<HashMap<String, BTreeSet<String>>>> = LazyLock::new(Default::default);

static JOIN_LEAVE: LazyLock<Regex> = LazyLock::new(|| {
    // `]: Name joined the game` — chat lines look like `]: <Name> text`, so chat can't fake one.
    Regex::new(r"\]:\s+(\.?[A-Za-z0-9_]{1,16}) (joined|left) the game\s*$").unwrap()
});
static ANSI: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\x1b\[[0-9;]*[A-Za-z]").unwrap());

#[derive(Serialize, Clone)]
struct OnlineEvent<'a> {
    id: &'a str,
    online: Vec<String>,
}

fn emit_online(app: &AppHandle, id: &str) {
    let online = ONLINE.lock().unwrap().get(id).map(|s| s.iter().cloned().collect()).unwrap_or_default();
    let _ = app.emit("local-server-players", OnlineEvent { id, online });
}

/// Called for every console line of a running server.
pub fn track(app: &AppHandle, id: &str, line: &str) {
    if !line.contains(" the game") {
        return;
    }
    let clean = ANSI.replace_all(line, "");
    let Some(c) = JOIN_LEAVE.captures(&clean) else { return };
    {
        let mut on = ONLINE.lock().unwrap();
        let set = on.entry(id.to_string()).or_default();
        if &c[2] == "joined" {
            set.insert(c[1].to_string());
        } else {
            set.remove(&c[1]);
        }
    }
    emit_online(app, id);
}

/// The server started or stopped: nobody is online.
pub fn clear(app: &AppHandle, id: &str) {
    ONLINE.lock().unwrap().remove(id);
    emit_online(app, id);
}

// ---------------- files ----------------

fn read_list(dir: &Path, file: &str) -> Vec<Value> {
    std::fs::read(dir.join(file)).ok().and_then(|b| serde_json::from_slice::<Vec<Value>>(&b).ok()).unwrap_or_default()
}
fn write_list(dir: &Path, file: &str, list: &[Value]) -> Result<()> {
    std::fs::write(dir.join(file), serde_json::to_vec_pretty(list)?)?;
    Ok(())
}
fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().to_string()
}
fn same_name(v: &Value, name: &str) -> bool {
    s(v, "name").eq_ignore_ascii_case(name)
}

fn properties(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("server.properties")).unwrap_or_default()
}
fn prop(text: &str, key: &str) -> Option<String> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .find(|(k, _)| k.trim() == key)
        .map(|(_, v)| v.trim().to_string())
}

#[derive(Serialize)]
pub struct Player {
    name: String,
    uuid: String,
}
#[derive(Serialize)]
pub struct Op {
    name: String,
    uuid: String,
    level: u8,
}
#[derive(Serialize)]
pub struct Ban {
    /// Player name, or the IP address for an IP ban.
    name: String,
    uuid: String,
    reason: String,
    source: String,
    created: String,
    expires: String,
}

#[derive(Serialize)]
pub struct PlayersInfo {
    running: bool,
    online: Vec<String>,
    whitelist_on: bool,
    online_mode: bool,
    max_players: u32,
    whitelist: Vec<Player>,
    ops: Vec<Op>,
    banned: Vec<Ban>,
    banned_ips: Vec<Ban>,
    /// Everyone who has joined before (usercache.json), newest first.
    known: Vec<Player>,
}

fn ban(v: &Value, key: &str) -> Ban {
    Ban { name: s(v, key), uuid: s(v, "uuid"), reason: s(v, "reason"), source: s(v, "source"), created: s(v, "created"), expires: s(v, "expires") }
}

#[tauri::command]
pub async fn server_players(id: String) -> Result<PlayersInfo> {
    let dir = server_dir(&id)?;
    let meta = read_meta(&dir)?;
    let props = properties(&dir);
    let player = |v: &Value| Player { name: s(v, "name"), uuid: s(v, "uuid") };
    let mut known: Vec<(String, Player)> = read_list(&dir, "usercache.json").iter().map(|v| (s(v, "expiresOn"), player(v))).collect();
    known.sort_by(|a, b| b.0.cmp(&a.0));
    Ok(PlayersInfo {
        running: meta.state == "running" || meta.state == "starting",
        online: ONLINE.lock().unwrap().get(&id).map(|s| s.iter().cloned().collect()).unwrap_or_default(),
        whitelist_on: prop(&props, "white-list").as_deref() == Some("true"),
        online_mode: prop(&props, "online-mode").as_deref() != Some("false"),
        max_players: prop(&props, "max-players").and_then(|v| v.parse().ok()).unwrap_or(20),
        whitelist: read_list(&dir, "whitelist.json").iter().map(player).collect(),
        ops: read_list(&dir, "ops.json")
            .iter()
            .map(|v| Op { name: s(v, "name"), uuid: s(v, "uuid"), level: v.get("level").and_then(Value::as_u64).unwrap_or(4) as u8 })
            .collect(),
        banned: read_list(&dir, "banned-players.json").iter().map(|v| ban(v, "name")).collect(),
        banned_ips: read_list(&dir, "banned-ips.json").iter().map(|v| ban(v, "ip")).collect(),
        known: known.into_iter().map(|(_, p)| p).collect(),
    })
}

// ---------------- actions ----------------

fn valid_name(n: &str) -> bool {
    static RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\.?[A-Za-z0-9_]{1,16}$").unwrap());
    RE.is_match(n)
}

fn dashed(hex: &str) -> String {
    let h: String = hex.chars().filter(|c| c.is_ascii_hexdigit()).collect::<String>().to_lowercase();
    if h.len() != 32 {
        return hex.to_string();
    }
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

/// The UUID an offline-mode server gives a player: UUID v3 of "OfflinePlayer:<name>".
fn offline_uuid(name: &str) -> String {
    use md5::{Digest, Md5};
    let mut b: [u8; 16] = Md5::digest(format!("OfflinePlayer:{name}").as_bytes()).into();
    b[6] = (b[6] & 0x0f) | 0x30;
    b[8] = (b[8] & 0x3f) | 0x80;
    dashed(&hex::encode(b))
}

/// Exact name and UUID for a player: people who have joined before, then Mojang (online mode)
/// or the offline UUID.
async fn resolve(http: &reqwest::Client, dir: &Path, name: &str, online_mode: bool) -> Result<(String, String)> {
    if let Some(v) = read_list(dir, "usercache.json").into_iter().find(|v| same_name(v, name)) {
        return Ok((s(&v, "name"), s(&v, "uuid")));
    }
    if !online_mode || name.starts_with('.') {
        return Ok((name.to_string(), offline_uuid(name)));
    }
    let res = http.get(format!("https://api.mojang.com/users/profiles/minecraft/{name}")).send().await?;
    if res.status().as_u16() == 404 || res.status().as_u16() == 204 {
        return Err(AppError::msg(format!("There's no Minecraft account called {name}.")));
    }
    let v: Value = res.error_for_status()?.json().await?;
    Ok((s(&v, "name"), dashed(&s(&v, "id"))))
}

/// "yyyy-MM-dd HH:mm:ss +0000", the date format of the server's ban files.
fn ban_date() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02} +0000", rem / 3600, rem % 3600 / 60, rem % 60)
}

#[derive(Serialize)]
pub struct ActionResult {
    /// What the server printed in reply (when running), e.g. "Made Steve a server operator".
    message: Option<String>,
}

/// The server's reply to a command: the lines it printed, without the `[time INFO]:` prefix.
fn reply(lines: &[String]) -> Option<String> {
    static PREFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^.*?\]:\s*").unwrap());
    let text: Vec<String> = lines
        .iter()
        .map(|l| PREFIX.replace(&ANSI.replace_all(l, ""), "").trim().to_string())
        .filter(|l| !l.is_empty() && !l.starts_with("> ") && !l.contains("joined the game") && !l.contains("left the game"))
        .take(2)
        .collect();
    (!text.is_empty()).then(|| text.join(" "))
}

#[tauri::command]
pub async fn server_player_action(state: State<'_, AppState>, id: String, action: String, target: String, reason: Option<String>) -> Result<ActionResult> {
    let dir = server_dir(&id)?;
    let meta = read_meta(&dir)?;
    let running = meta.state == "running";
    if meta.state == "starting" || meta.state == "stopping" {
        return Err(AppError::msg("Wait until the server has finished starting or stopping."));
    }
    let target = target.trim().to_string();
    let reason: String = reason.unwrap_or_default().replace(['\n', '\r'], " ").trim().chars().take(200).collect();
    let is_ip = action.ends_with("_ip");
    if is_ip {
        target.parse::<std::net::IpAddr>().map_err(|_| AppError::msg("That isn't a valid IP address."))?;
    } else if !action.starts_with("whitelist_o") && !valid_name(&target) {
        return Err(AppError::msg("That isn't a valid player name."));
    }

    if running {
        let with_reason = |c: &str| if reason.is_empty() { format!("{c} {target}") } else { format!("{c} {target} {reason}") };
        let cmd = match action.as_str() {
            "whitelist_add" => format!("whitelist add {target}"),
            "whitelist_remove" => format!("whitelist remove {target}"),
            "whitelist_on" => "whitelist on".into(),
            "whitelist_off" => "whitelist off".into(),
            "op" => format!("op {target}"),
            "deop" => format!("deop {target}"),
            "ban" => with_reason("ban"),
            "pardon" => format!("pardon {target}"),
            "ban_ip" => with_reason("ban-ip"),
            "pardon_ip" => format!("pardon-ip {target}"),
            "kick" => with_reason("kick"),
            _ => return Err(AppError::msg("Unknown action.")),
        };
        let since = log_total(&id);
        write_stdin(&id, &cmd)?;
        // Give the server a moment to answer (and to look the player up with Mojang).
        for _ in 0..12 {
            tokio::time::sleep(Duration::from_millis(250)).await;
            if log_total(&id) > since + 1 {
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
        return Ok(ActionResult { message: reply(&log_since(&id, since)) });
    }

    // Stopped: edit the files the way the server would.
    let props = properties(&dir);
    let online_mode = prop(&props, "online-mode").as_deref() != Some("false");
    match action.as_str() {
        "kick" => return Err(AppError::msg("The server isn't running, so nobody can be kicked.")),
        "whitelist_on" | "whitelist_off" => {
            let on = action == "whitelist_on";
            std::fs::write(dir.join("server.properties"), set_property(&props, "white-list", if on { "true" } else { "false" }))?;
            return Ok(ActionResult { message: Some(format!("Whitelist turned {}.", if on { "on" } else { "off" })) });
        }
        "whitelist_remove" | "deop" | "pardon" => {
            let file = match action.as_str() {
                "whitelist_remove" => "whitelist.json",
                "deop" => "ops.json",
                _ => "banned-players.json",
            };
            let mut list = read_list(&dir, file);
            let before = list.len();
            list.retain(|v| !same_name(v, &target));
            if list.len() == before {
                return Err(AppError::msg(format!("{target} isn't on that list.")));
            }
            write_list(&dir, file, &list)?;
        }
        "pardon_ip" => {
            let mut list = read_list(&dir, "banned-ips.json");
            list.retain(|v| s(v, "ip") != target);
            write_list(&dir, "banned-ips.json", &list)?;
        }
        "ban_ip" => {
            let mut list = read_list(&dir, "banned-ips.json");
            list.retain(|v| s(v, "ip") != target);
            list.push(json!({"ip": target, "created": ban_date(), "source": "PN Launcher", "expires": "forever", "reason": if reason.is_empty() { "Banned by an operator." } else { &reason }}));
            write_list(&dir, "banned-ips.json", &list)?;
        }
        "whitelist_add" | "op" | "ban" => {
            let (name, uuid) = resolve(&state.http, &dir, &target, online_mode).await?;
            let (file, entry) = match action.as_str() {
                "whitelist_add" => ("whitelist.json", json!({"uuid": uuid, "name": name})),
                "op" => {
                    let level: u8 = prop(&props, "op-permission-level").and_then(|v| v.parse().ok()).filter(|l| (1..=4).contains(l)).unwrap_or(4);
                    ("ops.json", json!({"uuid": uuid, "name": name, "level": level, "bypassesPlayerLimit": false}))
                }
                _ => (
                    "banned-players.json",
                    json!({"uuid": uuid, "name": name, "created": ban_date(), "source": "PN Launcher", "expires": "forever", "reason": if reason.is_empty() { "Banned by an operator." } else { &reason }}),
                ),
            };
            let mut list = read_list(&dir, file);
            list.retain(|v| !same_name(v, &name) && s(v, "uuid") != uuid);
            list.push(entry);
            write_list(&dir, file, &list)?;
        }
        _ => return Err(AppError::msg("Unknown action.")),
    }
    Ok(ActionResult { message: None })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn join_leave_lines() {
        let re = &*JOIN_LEAVE;
        let c = re.captures("[12:00:01] [Server thread/INFO]: Steve joined the game").unwrap();
        assert_eq!((&c[1], &c[2]), ("Steve", "joined"));
        let c = re.captures("[12:00:01 INFO]: Alex_2 left the game").unwrap();
        assert_eq!((&c[1], &c[2]), ("Alex_2", "left"));
        assert!(re.captures("[12:00:01 INFO]: .BedrockGuy joined the game").is_some());
        // Chat can't fake a join.
        assert!(re.captures("[12:00:01 INFO]: <Bob> Steve joined the game").is_none());
    }

    #[test]
    fn offline_uuids() {
        // What an offline-mode server gives "Notch".
        assert_eq!(offline_uuid("Notch"), "b50ad385-829d-3141-a216-7e7d7539ba7f");
        assert_eq!(dashed("069a79f444e94726a5befca90e38aaf5"), "069a79f4-44e9-4726-a5be-fca90e38aaf5");
    }

    #[test]
    fn names_and_dates() {
        assert!(valid_name("Steve") && valid_name(".Bedrock_1") && !valid_name("bad name") && !valid_name("x; stop"));
        assert_eq!(ban_date().len(), "2026-12-22 03:00:00 +0000".len());
        assert_eq!(reply(&["[12:00 INFO]: Made Steve a server operator".into()]).as_deref(), Some("Made Steve a server operator"));
    }
}

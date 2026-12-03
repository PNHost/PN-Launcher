//! Everything about an instance that players would otherwise open Prism for: the live game log,
//! crash reports, worlds, screenshots, the instance picture and per-instance settings.

use crate::config::prism_root;
use crate::error::{AppError, Result};
use crate::ini;
use crate::prism::{game_dir, icon_file, instance_dir, valid_id};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

fn mtime(p: &Path) -> i64 {
    p.metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn safe_name(n: &str) -> Result<()> {
    if n.is_empty() || n.contains(['/', '\\']) || n.starts_with('.') || n.len() > 255 {
        return Err(AppError::msg("Invalid file name."));
    }
    Ok(())
}

// ---------------- live log ----------------

#[derive(Serialize)]
pub struct LogChunk {
    text: String,
    offset: u64,
    /// The log was restarted (new game session) — the UI should clear what it shows.
    reset: bool,
}

const MAX_CHUNK: u64 = 512 * 1024;

/// Reads new lines of the game's `logs/latest.log` from `offset` (the UI polls this while the
/// console is open, so it works whether or not the game was started by the launcher).
#[tauri::command]
pub async fn game_log(id: String, offset: u64) -> Result<LogChunk> {
    let path = game_dir(&instance_dir(&id)?).join("logs").join("latest.log");
    let Ok(mut f) = std::fs::File::open(&path) else {
        return Ok(LogChunk { text: String::new(), offset: 0, reset: offset > 0 });
    };
    let len = f.metadata()?.len();
    let mut reset = false;
    let mut start = offset;
    if offset > len {
        reset = true;
        start = 0;
    }
    if start == 0 && len > MAX_CHUNK {
        start = len - MAX_CHUNK;
        reset = true;
    }
    let end = len.min(start + MAX_CHUNK);
    f.seek(SeekFrom::Start(start))?;
    let mut buf = vec![0u8; (end - start) as usize];
    f.read_exact(&mut buf)?;
    // Only hand over complete lines.
    let cut = buf.iter().rposition(|b| *b == b'\n').map(|i| i + 1).unwrap_or(0);
    buf.truncate(cut);
    Ok(LogChunk { text: String::from_utf8_lossy(&buf).into_owned(), offset: start + cut as u64, reset })
}

/// Logs and crash reports of an instance, newest first.
#[tauri::command]
pub async fn list_logs(id: String) -> Result<Vec<Value>> {
    let gd = game_dir(&instance_dir(&id)?);
    let mut out = Vec::new();
    for (sub, kind) in [("crash-reports", "crash"), ("logs", "log")] {
        let Ok(rd) = std::fs::read_dir(gd.join(sub)) else { continue };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if !(n.ends_with(".txt") || n.ends_with(".log") || n.ends_with(".log.gz")) {
                continue;
            }
            let p = e.path();
            out.push(json!({"name": n, "kind": kind, "size": p.metadata().map(|m| m.len()).unwrap_or(0), "modified": mtime(&p)}));
        }
    }
    out.sort_by(|a, b| b["modified"].as_i64().cmp(&a["modified"].as_i64()));
    Ok(out)
}

#[tauri::command]
pub async fn read_log(id: String, kind: String, name: String) -> Result<String> {
    safe_name(&name)?;
    let sub = if kind == "crash" { "crash-reports" } else { "logs" };
    let p = game_dir(&instance_dir(&id)?).join(sub).join(&name);
    let f = std::fs::File::open(&p)?;
    let mut s = String::new();
    let limit = 8 * 1024 * 1024;
    if name.ends_with(".gz") {
        flate2::read::GzDecoder::new(f).take(limit).read_to_string(&mut s)?;
    } else {
        let mut b = Vec::new();
        f.take(limit).read_to_end(&mut b)?;
        s = String::from_utf8_lossy(&b).into_owned();
    }
    Ok(s)
}

/// Newest crash report written after `since_ms`, if any.
pub fn crash_since(id: &str, since_ms: i64) -> Option<String> {
    let dir = game_dir(&instance_dir(id).ok()?).join("crash-reports");
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| mtime(&e.path()) >= since_ms)
        .max_by_key(|e| mtime(&e.path()))
        .map(|e| e.file_name().to_string_lossy().to_string())
}

#[tauri::command]
pub async fn open_game_folder(id: String, sub: String) -> Result<()> {
    let allowed = ["", "logs", "crash-reports", "saves", "screenshots", "mods", "resourcepacks", "shaderpacks", "config"];
    if !allowed.contains(&sub.as_str()) {
        return Err(AppError::msg("Unknown folder."));
    }
    let p = game_dir(&instance_dir(&id)?).join(&sub);
    std::fs::create_dir_all(&p)?;
    tauri_plugin_opener::open_path(p, None::<&str>).map_err(|e| AppError::msg(e.to_string()))
}

// ---------------- worlds & screenshots ----------------

fn dir_size(p: &Path) -> u64 {
    std::fs::read_dir(p)
        .map(|rd| {
            rd.flatten()
                .map(|e| {
                    let p = e.path();
                    if p.is_dir() { dir_size(&p) } else { p.metadata().map(|m| m.len()).unwrap_or(0) }
                })
                .sum()
        })
        .unwrap_or(0)
}

#[tauri::command]
pub async fn list_worlds(id: String) -> Result<Vec<Value>> {
    let saves = game_dir(&instance_dir(&id)?).join("saves");
    let Ok(rd) = std::fs::read_dir(&saves) else { return Ok(vec![]) };
    let mut out: Vec<Value> = rd
        .flatten()
        .filter(|e| e.path().join("level.dat").is_file())
        .map(|e| {
            let p = e.path();
            let icon = p.join("icon.png");
            json!({
                "folder": e.file_name().to_string_lossy(),
                "modified": mtime(&p.join("level.dat")),
                "size": dir_size(&p),
                "icon": if icon.is_file() { Some(icon.to_string_lossy().to_string()) } else { None },
            })
        })
        .collect();
    out.sort_by(|a, b| b["modified"].as_i64().cmp(&a["modified"].as_i64()));
    Ok(out)
}

#[tauri::command]
pub async fn list_screenshots(id: String) -> Result<Vec<Value>> {
    let dir = game_dir(&instance_dir(&id)?).join("screenshots");
    let Ok(rd) = std::fs::read_dir(&dir) else { return Ok(vec![]) };
    let mut out: Vec<Value> = rd
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().to_ascii_lowercase().ends_with(".png"))
        .map(|e| json!({"name": e.file_name().to_string_lossy(), "path": e.path().to_string_lossy(), "modified": mtime(&e.path())}))
        .collect();
    out.sort_by(|a, b| b["modified"].as_i64().cmp(&a["modified"].as_i64()));
    Ok(out)
}

/// Deletes a screenshot (the UI asks first).
#[tauri::command]
pub async fn delete_screenshot(id: String, name: String) -> Result<()> {
    safe_name(&name)?;
    std::fs::remove_file(game_dir(&instance_dir(&id)?).join("screenshots").join(name))?;
    Ok(())
}

// ---------------- instance picture ----------------

fn image_ext(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("png")
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if b.starts_with(b"GIF8") {
        Some("gif")
    } else if b.len() > 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

fn remove_icon_files(key: &str) {
    while let Some(p) = icon_file(key) {
        if std::fs::remove_file(p).is_err() {
            break;
        }
    }
}

/// Sets any image as the instance's picture. It's stored as a Prism icon, so Prism shows it too.
#[tauri::command]
pub async fn set_instance_icon(id: String, image: Vec<u8>) -> Result<String> {
    let dir = instance_dir(&id)?;
    if image.len() > 8 * 1024 * 1024 {
        return Err(AppError::msg("That image is too big (8 MB max)."));
    }
    let ext = image_ext(&image).ok_or_else(|| AppError::msg("Use a PNG, JPG, GIF or WebP image."))?;
    let key: String = format!("pn-{id}").chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    if !valid_id(&key) {
        return Err(AppError::msg("Invalid instance."));
    }
    let icons = prism_root().join("icons");
    std::fs::create_dir_all(&icons)?;
    remove_icon_files(&key);
    let path = icons.join(format!("{key}.{ext}"));
    std::fs::write(&path, image)?;
    ini::set(&dir.join("instance.cfg"), &[("iconKey", Some(key))])?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn clear_instance_icon(id: String) -> Result<()> {
    let dir = instance_dir(&id)?;
    let key = ini::read(&dir.join("instance.cfg")).get("iconKey").cloned().unwrap_or_default();
    if key.starts_with("pn-") {
        remove_icon_files(&key);
    }
    ini::set(&dir.join("instance.cfg"), &[("iconKey", Some("default".into()))])?;
    Ok(())
}

// ---------------- settings (memory, Java arguments, window) ----------------

#[derive(Serialize, Deserialize)]
pub struct InstanceSettings {
    pub override_memory: bool,
    pub min_mem: u32,
    pub max_mem: u32,
    pub override_java_args: bool,
    pub jvm_args: String,
    pub override_window: bool,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

#[derive(Serialize, Deserialize)]
pub struct GlobalSettings {
    pub min_mem: u32,
    pub max_mem: u32,
    pub jvm_args: String,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
    /// Total system memory in MiB, for the UI's slider.
    #[serde(default)]
    pub system_mem: u64,
}

fn num(m: &std::collections::HashMap<String, String>, k: &str, d: u32) -> u32 {
    m.get(k).and_then(|v| v.parse().ok()).unwrap_or(d)
}
fn flag(m: &std::collections::HashMap<String, String>, k: &str) -> bool {
    m.get(k).map(|v| v == "true").unwrap_or(false)
}
fn global_cfg() -> PathBuf {
    prism_root().join("prismlauncher.cfg")
}

fn ensure_not_running(id: Option<&str>) -> Result<()> {
    let running = crate::prism::scan_running();
    let busy = match id {
        Some(i) => running.contains_key(i),
        None => !running.is_empty(),
    };
    if busy {
        return Err(AppError::msg("Close the game first — settings can't change while it's running."));
    }
    Ok(())
}

#[tauri::command]
pub async fn get_global_settings() -> Result<GlobalSettings> {
    let g = ini::read(&global_cfg());
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    Ok(GlobalSettings {
        min_mem: num(&g, "MinMemAlloc", 512),
        max_mem: num(&g, "MaxMemAlloc", 4096),
        jvm_args: g.get("JvmArgs").cloned().unwrap_or_default(),
        width: num(&g, "MinecraftWinWidth", 854),
        height: num(&g, "MinecraftWinHeight", 480),
        maximized: flag(&g, "LaunchMaximized"),
        system_mem: sys.total_memory() / 1024 / 1024,
    })
}

fn check_mem(min: u32, max: u32) -> Result<()> {
    if !(128..=262_144).contains(&max) || min > max || min < 128 {
        return Err(AppError::msg("Memory must be between 128 MB and 256 GB, and the minimum can't be above the maximum."));
    }
    Ok(())
}

#[tauri::command]
pub async fn save_global_settings(s: GlobalSettings) -> Result<()> {
    ensure_not_running(None)?;
    check_mem(s.min_mem, s.max_mem)?;
    ini::set(
        &global_cfg(),
        &[
            ("MinMemAlloc", Some(s.min_mem.to_string())),
            ("MaxMemAlloc", Some(s.max_mem.to_string())),
            ("JvmArgs", Some(s.jvm_args.replace(['\n', '\r'], " "))),
            ("MinecraftWinWidth", Some(s.width.clamp(320, 16384).to_string())),
            ("MinecraftWinHeight", Some(s.height.clamp(240, 16384).to_string())),
            ("LaunchMaximized", Some(s.maximized.to_string())),
        ],
    )?;
    Ok(())
}

#[tauri::command]
pub async fn get_instance_settings(id: String) -> Result<InstanceSettings> {
    let c = ini::read(&instance_dir(&id)?.join("instance.cfg"));
    let g = ini::read(&global_cfg());
    Ok(InstanceSettings {
        override_memory: flag(&c, "OverrideMemory"),
        min_mem: num(&c, "MinMemAlloc", num(&g, "MinMemAlloc", 512)),
        max_mem: num(&c, "MaxMemAlloc", num(&g, "MaxMemAlloc", 4096)),
        override_java_args: flag(&c, "OverrideJavaArgs"),
        jvm_args: c.get("JvmArgs").cloned().unwrap_or_default(),
        override_window: flag(&c, "OverrideWindow"),
        width: num(&c, "MinecraftWinWidth", num(&g, "MinecraftWinWidth", 854)),
        height: num(&c, "MinecraftWinHeight", num(&g, "MinecraftWinHeight", 480)),
        maximized: flag(&c, "LaunchMaximized"),
    })
}

#[tauri::command]
pub async fn save_instance_settings(id: String, s: InstanceSettings) -> Result<()> {
    let dir = instance_dir(&id)?;
    ensure_not_running(Some(&id))?;
    if s.override_memory {
        check_mem(s.min_mem, s.max_mem)?;
    }
    ini::set(
        &dir.join("instance.cfg"),
        &[
            ("OverrideMemory", Some(s.override_memory.to_string())),
            ("MinMemAlloc", Some(s.min_mem.to_string())),
            ("MaxMemAlloc", Some(s.max_mem.to_string())),
            ("OverrideJavaArgs", Some(s.override_java_args.to_string())),
            ("JvmArgs", Some(s.jvm_args.replace(['\n', '\r'], " "))),
            ("OverrideWindow", Some(s.override_window.to_string())),
            ("MinecraftWinWidth", Some(s.width.clamp(320, 16384).to_string())),
            ("MinecraftWinHeight", Some(s.height.clamp(240, 16384).to_string())),
            ("LaunchMaximized", Some(s.maximized.to_string())),
            ("OverrideConsole", Some("false".into())),
        ],
    )?;
    Ok(())
}

/// Change an instance's Minecraft version and/or mod loader (Prism's "Version" page).
#[tauri::command]
pub async fn change_instance_version(id: String, mc_version: String, loader: Option<String>, loader_version: Option<String>) -> Result<()> {
    let dir = instance_dir(&id)?;
    ensure_not_running(Some(&id))?;
    let pack_path = dir.join("mmc-pack.json");
    let old: Value = std::fs::read_to_string(&pack_path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
    let managed = ["net.minecraft", "net.fabricmc.intermediary", "org.lwjgl", "org.lwjgl3"]
        .iter()
        .copied()
        .chain(crate::prism::LOADERS.iter().map(|(_, u)| *u))
        .collect::<Vec<_>>();
    // Keep anything extra the user added (e.g. custom jar mods), replace the game/loader parts.
    let extra: Vec<Value> = old["components"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| !managed.contains(&c["uid"].as_str().unwrap_or_default()))
        .cloned()
        .collect();
    let mut components = vec![json!({"uid": "net.minecraft", "version": mc_version, "important": true})];
    if let (Some(l), Some(lv)) = (loader.as_deref().filter(|l| !l.is_empty()), loader_version.as_deref().filter(|v| !v.is_empty())) {
        let uid = crate::prism::loader_uid(l).ok_or_else(|| AppError::msg("Unknown mod loader."))?;
        if matches!(l, "fabric" | "quilt") {
            components.push(json!({"uid": "net.fabricmc.intermediary", "version": mc_version, "dependencyOnly": true}));
        }
        components.push(json!({"uid": uid, "version": lv}));
    }
    components.extend(extra);
    std::fs::write(&pack_path, serde_json::to_string_pretty(&json!({"components": components, "formatVersion": 1}))?)?;
    Ok(())
}

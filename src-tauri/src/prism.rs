//! Prism Launcher engine.
//!
//! PN Launcher uses Prism Launcher as its game engine: Prism handles Microsoft/Minecraft account
//! sign-in, Java runtimes, libraries/assets, mod loaders and actually starting the game. We keep a
//! dedicated Prism data folder (`-d <data>/prism`) and create/read Prism instances directly in its
//! documented on-disk format (`instance.cfg` + `mmc-pack.json`), then call Prism's CLI to launch.
//!
//! Minecraft account tokens stay inside Prism's own files — the launcher only ever reads the
//! profile *name* and UUID for display.

use crate::config::{prism_root, PRISM_META};
use crate::error::{AppError, Result};
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, Manager, State};

const FLATPAK_ID: &str = "org.prismlauncher.PrismLauncher";

#[derive(Clone, Debug)]
pub enum PrismBin {
    Native(PathBuf, &'static str),
    Flatpak,
}

fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|d| d.join(name)).find(|p| p.is_file())
}

pub fn locate(app: &AppHandle) -> Option<PrismBin> {
    if let Ok(p) = std::env::var("PN_PRISM") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Some(PrismBin::Native(p, "custom"));
        }
    }
    // 1. Bundled copy shipped inside the PN Launcher installer.
    if let Ok(res) = app.path().resource_dir() {
        let dir = res.join("prism");
        for c in [
            "prismlauncher.exe",
            "PrismLauncher.exe",
            "PrismLauncher.AppImage",
            "bin/prismlauncher",
            "prismlauncher",
            "Prism Launcher.app/Contents/MacOS/prismlauncher",
        ] {
            let p = dir.join(c);
            if p.is_file() {
                return Some(PrismBin::Native(p, "bundled"));
            }
        }
    }
    // 2. A system install.
    for name in ["prismlauncher", "prismlauncher.exe"] {
        if let Some(p) = which(name) {
            return Some(PrismBin::Native(p, "system"));
        }
    }
    let mut extra: Vec<PathBuf> = vec![PathBuf::from("/Applications/Prism Launcher.app/Contents/MacOS/prismlauncher")];
    if let Some(local) = dirs::data_local_dir() {
        extra.push(local.join("Programs/PrismLauncher/prismlauncher.exe"));
    }
    if let Some(p) = extra.into_iter().find(|p| p.is_file()) {
        return Some(PrismBin::Native(p, "system"));
    }
    // 3. Flatpak (Linux).
    #[cfg(target_os = "linux")]
    {
        let ok = std::process::Command::new("flatpak")
            .args(["info", FLATPAK_ID])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            return Some(PrismBin::Flatpak);
        }
    }
    None
}

/// Writes sensible defaults the first time so Prism doesn't show its setup wizard and runs
/// quietly in the background (no console window unless the game crashes).
fn ensure_prism_config(root: &Path) -> Result<()> {
    std::fs::create_dir_all(root.join("instances"))?;
    let cfg = root.join("prismlauncher.cfg");
    let have = crate::ini::read(&cfg);
    let mut set: Vec<(&str, Option<String>)> = Vec::new();
    // First-run defaults (never overwrite the user's choices)…
    for (k, v) in [
        ("ConfigVersion", "1.2"), ("Language", "en_US"), ("ApplicationTheme", "dark"), ("IconTheme", "pe_colored"),
        ("AutomaticJavaDownload", "true"), ("AutomaticJavaSwitch", "true"), ("UserAskedAboutAutomaticJavaDownload", "true"),
    ] {
        if !have.contains_key(k) {
            set.push((k, Some(v.into())));
        }
    }
    // …but always keep Prism's own windows out of the way: PN Launcher has its own console.
    for (k, v) in [("ShowConsole", "false"), ("ShowConsoleOnError", "false"), ("AutoCloseConsole", "true")] {
        if have.get(k).map(String::as_str) != Some(v) {
            set.push((k, Some(v.into())));
        }
    }
    if !set.is_empty() {
        crate::ini::set(&cfg, &set)?;
    }
    Ok(())
}

pub fn command(app: &AppHandle, args: &[String]) -> Result<tokio::process::Command> {
    let bin = locate(app).ok_or(AppError::PrismMissing)?;
    let root = prism_root();
    ensure_prism_config(&root)?;
    let mut cmd = match bin {
        PrismBin::Native(p, _) => {
            let mut c = tokio::process::Command::new(p);
            c.arg("-d").arg(&root);
            c
        }
        PrismBin::Flatpak => {
            let mut c = tokio::process::Command::new("flatpak");
            c.arg("run")
                .arg(format!("--filesystem={}", root.display()))
                .arg(FLATPAK_ID)
                .arg("-d")
                .arg(&root);
            c
        }
    };
    cmd.args(args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    Ok(cmd)
}

// ---------------- instances ----------------

#[derive(Clone, Debug, Serialize)]
pub struct Instance {
    pub id: String,
    pub name: String,
    pub mc_version: Option<String>,
    pub loader: Option<String>,
    pub loader_version: Option<String>,
    pub icon_key: Option<String>,
    pub last_launch: Option<i64>,
    pub total_played: Option<i64>,
    pub path: String,
    /// Custom image file for the instance (Prism icon), if any.
    pub icon_path: Option<String>,
}

pub const LOADERS: [(&str, &str); 4] = [
    ("fabric", "net.fabricmc.fabric-loader"),
    ("quilt", "org.quiltmc.quilt-loader"),
    ("forge", "net.minecraftforge"),
    ("neoforge", "net.neoforged"),
];

pub fn loader_uid(loader: &str) -> Option<&'static str> {
    LOADERS.iter().find(|(n, _)| *n == loader).map(|(_, u)| *u)
}

fn parse_cfg(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().trim_matches('"').to_string()))
        .collect()
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && !id.starts_with('.')
        && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ' ' | '(' | ')'))
}

pub fn instance_dir(id: &str) -> Result<PathBuf> {
    if !valid_id(id) {
        return Err(AppError::msg("Invalid instance id."));
    }
    let dir = prism_root().join("instances").join(id);
    if !dir.join("instance.cfg").is_file() {
        return Err(AppError::msg("That instance no longer exists."));
    }
    Ok(dir)
}

/// The game folder inside an instance (`minecraft`, or `.minecraft` for older instances).
pub fn game_dir(inst: &Path) -> PathBuf {
    let dotted = inst.join(".minecraft");
    if dotted.is_dir() && !inst.join("minecraft").is_dir() {
        dotted
    } else {
        inst.join("minecraft")
    }
}

/// Prism keeps instance icons in `<data>/icons/<iconKey>.<ext>`.
pub fn icon_file(key: &str) -> Option<PathBuf> {
    if key.is_empty() || key == "default" || !valid_id(key) {
        return None;
    }
    ["png", "jpg", "jpeg", "gif", "webp"].iter().map(|e| prism_root().join("icons").join(format!("{key}.{e}"))).find(|p| p.is_file())
}

pub fn read_instance(dir: &Path) -> Option<Instance> {
    let cfg = parse_cfg(&std::fs::read_to_string(dir.join("instance.cfg")).ok()?);
    let id = dir.file_name()?.to_string_lossy().to_string();
    let mut inst = Instance {
        name: cfg.get("name").cloned().unwrap_or_else(|| id.clone()),
        id,
        mc_version: None,
        loader: None,
        loader_version: None,
        icon_key: cfg.get("iconKey").cloned(),
        last_launch: cfg.get("lastLaunchTime").and_then(|v| v.parse().ok()),
        total_played: cfg.get("totalTimePlayed").and_then(|v| v.parse().ok()),
        path: dir.to_string_lossy().to_string(),
        icon_path: cfg.get("iconKey").and_then(|k| icon_file(k)).map(|p| p.to_string_lossy().to_string()),
    };
    if let Ok(pack) = std::fs::read_to_string(dir.join("mmc-pack.json")) {
        if let Ok(v) = serde_json::from_str::<Value>(&pack) {
            for c in v["components"].as_array().into_iter().flatten() {
                let uid = c["uid"].as_str().unwrap_or_default();
                let ver = c["version"].as_str().map(str::to_string);
                if uid == "net.minecraft" {
                    inst.mc_version = ver;
                } else if let Some((name, _)) = LOADERS.iter().find(|(_, u)| *u == uid) {
                    inst.loader = Some(name.to_string());
                    inst.loader_version = ver;
                }
            }
        }
    }
    Some(inst)
}

#[tauri::command]
pub async fn list_instances() -> Result<Vec<Instance>> {
    let dir = prism_root().join("instances");
    std::fs::create_dir_all(&dir)?;
    let mut out: Vec<Instance> = std::fs::read_dir(&dir)?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().join("instance.cfg").is_file())
        .filter_map(|e| read_instance(&e.path()))
        .collect();
    out.sort_by(|a, b| b.last_launch.unwrap_or(0).cmp(&a.last_launch.unwrap_or(0)).then(a.name.cmp(&b.name)));
    Ok(out)
}

fn slugify(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_string();
    if s.is_empty() { "instance".into() } else { s.chars().take(48).collect() }
}

pub fn create_instance_sync(
    name: &str,
    mc_version: &str,
    loader: Option<&str>,
    loader_version: Option<&str>,
    icon_key: Option<&str>,
) -> Result<Instance> {
    let name = name.trim();
    if name.is_empty() || name.len() > 100 {
        return Err(AppError::msg("Give the instance a name (up to 100 characters)."));
    }
    if mc_version.is_empty() || !mc_version.chars().all(|c| c.is_ascii_alphanumeric() || "._- ".contains(c)) {
        return Err(AppError::msg("Pick a Minecraft version."));
    }
    let root = prism_root();
    ensure_prism_config(&root)?;
    let base = slugify(name);
    let mut id = base.clone();
    let mut n = 2;
    while root.join("instances").join(&id).exists() {
        id = format!("{base}-{n}");
        n += 1;
    }
    let dir = root.join("instances").join(&id);
    std::fs::create_dir_all(dir.join("minecraft"))?;

    let mut components = vec![json!({"uid": "net.minecraft", "version": mc_version, "important": true})];
    if let (Some(l), Some(lv)) = (loader, loader_version) {
        let uid = loader_uid(l).ok_or_else(|| AppError::msg("Unknown mod loader."))?;
        if matches!(l, "fabric" | "quilt") {
            components.push(json!({"uid": "net.fabricmc.intermediary", "version": mc_version, "dependencyOnly": true}));
        }
        components.push(json!({"uid": uid, "version": lv}));
    }
    std::fs::write(
        dir.join("mmc-pack.json"),
        serde_json::to_string_pretty(&json!({"components": components, "formatVersion": 1}))?,
    )?;
    let safe_name = name.replace(['\n', '\r'], " ");
    std::fs::write(
        dir.join("instance.cfg"),
        format!(
            "[General]\nConfigVersion=1.2\nInstanceType=OneSix\nname={safe_name}\niconKey={}\nManagedPack=false\n",
            icon_key.unwrap_or("default")
        ),
    )?;
    read_instance(&dir).ok_or_else(|| AppError::msg("Could not read the new instance."))
}

#[derive(Deserialize)]
pub struct NewInstance {
    name: String,
    mc_version: String,
    loader: Option<String>,
    loader_version: Option<String>,
}

#[tauri::command]
pub async fn create_instance(spec: NewInstance) -> Result<Instance> {
    create_instance_sync(&spec.name, &spec.mc_version, spec.loader.as_deref(), spec.loader_version.as_deref(), None)
}

#[tauri::command]
pub async fn rename_instance(id: String, name: String) -> Result<()> {
    let dir = instance_dir(&id)?;
    let name = name.trim().replace(['\n', '\r'], " ");
    if name.is_empty() {
        return Err(AppError::msg("Name can't be empty."));
    }
    let cfg_path = dir.join("instance.cfg");
    let text = std::fs::read_to_string(&cfg_path)?;
    let mut found = false;
    let mut out: Vec<String> = text
        .lines()
        .map(|l| {
            if l.trim_start().starts_with("name=") {
                found = true;
                format!("name={name}")
            } else {
                l.to_string()
            }
        })
        .collect();
    if !found {
        out.push(format!("name={name}"));
    }
    std::fs::write(cfg_path, out.join("\n") + "\n")?;
    Ok(())
}

#[tauri::command]
pub async fn delete_instance(id: String) -> Result<()> {
    let dir = instance_dir(&id)?;
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[tauri::command]
pub async fn open_instance_folder(id: String) -> Result<()> {
    let dir = instance_dir(&id)?;
    let gd = game_dir(&dir);
    std::fs::create_dir_all(&gd)?;
    tauri_plugin_opener::open_path(gd, None::<&str>).map_err(|e| AppError::msg(e.to_string()))
}

fn safe_file(file: &str) -> Result<()> {
    if file.is_empty() || file.contains(['/', '\\']) || file.starts_with('.') {
        return Err(AppError::msg("Invalid file name."));
    }
    Ok(())
}

/// Lists one content folder (mods, resourcepacks, shaderpacks) of an instance, with the
/// Prism/packwiz metadata (name, source, version) for anything installed from Modrinth/CurseForge.
#[tauri::command]
pub async fn list_instance_content(id: String, kind: String) -> Result<Vec<Value>> {
    let folder = content_folder(&kind)?;
    let dir = game_dir(&instance_dir(&id)?).join(folder);
    if !dir.is_dir() {
        return Ok(vec![]);
    }
    let index = crate::index::read_all(&dir);
    let mut v: Vec<Value> = std::fs::read_dir(&dir)?
        .filter_map(|e| e.ok())
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            !n.starts_with('.') && !n.ends_with(".part")
        })
        .map(|e| {
            let raw = e.file_name().to_string_lossy().to_string();
            let file = raw.trim_end_matches(".disabled").to_string();
            let size = e.metadata().map(|m| m.len()).unwrap_or(0);
            let meta = index.get(&file).map(|(_, t)| crate::index::describe(t)).unwrap_or(Value::Null);
            json!({"file": file, "enabled": !raw.ends_with(".disabled"), "size": size, "raw": raw, "meta": meta})
        })
        .collect();
    v.sort_by(|a, b| {
        let key = |x: &Value| x.pointer("/meta/name").and_then(Value::as_str).unwrap_or(x["file"].as_str().unwrap_or("")).to_lowercase();
        key(a).cmp(&key(b))
    });
    Ok(v)
}

#[tauri::command]
pub async fn remove_instance_content(id: String, kind: String, file: String) -> Result<()> {
    let folder = content_folder(&kind)?;
    safe_file(&file)?;
    let dir = game_dir(&instance_dir(&id)?).join(folder);
    let p = dir.join(&file);
    if p.is_dir() {
        std::fs::remove_dir_all(&p)?;
    } else if p.exists() {
        std::fs::remove_file(&p)?;
    }
    crate::index::remove_for(&dir, &file);
    Ok(())
}

/// Enable/disable a mod or pack the way Prism does: by adding/removing a `.disabled` suffix.
#[tauri::command]
pub async fn toggle_instance_content(id: String, kind: String, file: String, enabled: bool) -> Result<String> {
    let folder = content_folder(&kind)?;
    safe_file(&file)?;
    let dir = game_dir(&instance_dir(&id)?).join(folder);
    let base = file.trim_end_matches(".disabled").to_string();
    let (from, to) = if enabled { (format!("{base}.disabled"), base.clone()) } else { (base.clone(), format!("{base}.disabled")) };
    if dir.join(&from).exists() {
        std::fs::rename(dir.join(&from), dir.join(&to))?;
    }
    Ok(to)
}

pub fn content_folder(kind: &str) -> Result<&'static str> {
    Ok(match kind {
        "mods" | "mod" => "mods",
        "resourcepacks" | "resourcepack" => "resourcepacks",
        "shaderpacks" | "shader" | "shaders" => "shaderpacks",
        _ => return Err(AppError::msg("Unknown content type.")),
    })
}

// ---------------- launching & running state ----------------

#[derive(Clone, Serialize)]
pub struct GameEvent {
    pub id: String,
    /// "launching" | "running" | "stopped"
    pub state: String,
    pub detail: Option<String>,
}

/// Instances whose game process is currently running, keyed by instance id → Java PID.
static RUNNING: std::sync::LazyLock<std::sync::Mutex<HashMap<String, u32>>> =
    std::sync::LazyLock::new(Default::default);

/// Finds running Minecraft (Java) processes that belong to one of our instances. Prism starts the
/// game with paths inside `<data>/prism/instances/<id>/…` on the command line, which identifies it.
pub fn scan_running() -> HashMap<String, u32> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let root = prism_root().join("instances");
    let root_s = root.to_string_lossy().to_string();
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always));
    let mut out = HashMap::new();
    for (pid, p) in sys.processes() {
        let cmd: Vec<String> = p.cmd().iter().map(|a| a.to_string_lossy().to_string()).collect();
        let Some(first) = cmd.first() else { continue };
        let exe = first.rsplit(['/', '\\']).next().unwrap_or(first).to_ascii_lowercase();
        if !exe.starts_with("java") {
            continue;
        }
        for arg in &cmd {
            if let Some(i) = arg.find(&root_s) {
                let rest = arg[i + root_s.len()..].trim_start_matches(['/', '\\']);
                let id = rest.split(['/', '\\']).next().unwrap_or_default();
                if valid_id(id) {
                    out.insert(id.to_string(), pid.as_u32());
                    break;
                }
            }
        }
    }
    out
}

/// Background watcher: emits `game-state` running/stopped whenever an instance's game starts or ends.
pub fn start_monitor(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            let now = tauri::async_runtime::spawn_blocking(scan_running).await.unwrap_or_default();
            let changes: Vec<(String, bool)> = {
                let mut prev = RUNNING.lock().unwrap();
                let mut c: Vec<(String, bool)> = now.keys().filter(|k| !prev.contains_key(*k)).map(|k| (k.clone(), true)).collect();
                c.extend(prev.keys().filter(|k| !now.contains_key(*k)).map(|k| (k.clone(), false)));
                *prev = now;
                c
            };
            for (id, running) in changes {
                let state = if running { "running" } else { "stopped" };
                // A crash report written in the last two minutes means the game crashed.
                let detail = if running {
                    None
                } else {
                    let since = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis() as i64 - 120_000)
                        .unwrap_or(0);
                    crate::game::crash_since(&id, since).map(|f| format!("crash:{f}"))
                };
                let _ = app.emit("game-state", GameEvent { id, state: state.into(), detail });
            }
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        }
    });
}

/// A game from any instance is running.
pub fn any_running() -> bool {
    !RUNNING.lock().unwrap().is_empty()
}

fn is_running(id: &str) -> bool {
    RUNNING.lock().unwrap().contains_key(id) || scan_running().contains_key(id)
}

#[tauri::command]
pub async fn running_instances() -> Result<Vec<String>> {
    Ok(RUNNING.lock().unwrap().keys().cloned().collect())
}

pub(crate) fn kill_pid(pid: u32) -> bool {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, Signal, System};
    let pid = Pid::from_u32(pid);
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, ProcessRefreshKind::nothing());
    match sys.process(pid) {
        Some(p) => p.kill_with(Signal::Term).unwrap_or_else(|| p.kill()),
        None => false,
    }
}

/// Closes the running game for an instance (like closing the game window — unsaved progress
/// since the last autosave can be lost).
#[tauri::command]
pub async fn stop_instance(id: String) -> Result<()> {
    let pid = scan_running().get(&id).copied().ok_or_else(|| AppError::msg("That instance isn't running."))?;
    if !kill_pid(pid) {
        return Err(AppError::msg("Couldn't stop the game. Close it from its window instead."));
    }
    // Give the game a moment to save and close; force it if it hangs (like Prism's "Kill").
    tauri::async_runtime::spawn(async move {
        for _ in 0..16 {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            if !scan_running().contains_key(&id) {
                return;
            }
        }
        use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
        let pid = Pid::from_u32(pid);
        let mut sys = System::new();
        sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, ProcessRefreshKind::nothing());
        if let Some(p) = sys.process(pid) {
            p.kill();
        }
    });
    Ok(())
}

#[tauri::command]
pub async fn launch_instance(
    app: AppHandle,
    id: String,
    server: Option<String>,
    profile: Option<String>,
    restart: Option<bool>,
) -> Result<()> {
    instance_dir(&id)?;
    let mut args = vec!["-l".to_string(), id.clone()];
    if let Some(s) = server.filter(|s| !s.trim().is_empty()) {
        let s = s.trim().to_string();
        if !s.chars().all(|c| c.is_ascii_alphanumeric() || ".-:_[]".contains(c)) {
            return Err(AppError::msg("That server address doesn't look right."));
        }
        args.push("-s".into());
        args.push(s);
    }
    if let Some(p) = profile.filter(|p| !p.is_empty()) {
        if !p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(AppError::msg("Invalid Minecraft account name."));
        }
        args.push("-a".into());
        args.push(p);
    }

    // Prism ignores a launch request for an instance that is already running, so handle it here.
    if is_running(&id) {
        if !restart.unwrap_or(false) {
            return Err(AppError::msg("ALREADY_RUNNING"));
        }
        if let Some(pid) = scan_running().get(&id).copied() {
            kill_pid(pid);
        }
        for _ in 0..40 {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            if !scan_running().contains_key(&id) {
                break;
            }
        }
        if scan_running().contains_key(&id) {
            return Err(AppError::msg("The game is still closing. Try again in a moment."));
        }
        RUNNING.lock().unwrap().remove(&id);
        tokio::time::sleep(std::time::Duration::from_millis(800)).await; // let Prism notice the exit
    }

    let cfg = instance_dir(&id)?.join("instance.cfg");
    if crate::ini::read(&cfg).get("OverrideConsole").map(String::as_str) == Some("true") {
        crate::ini::set(&cfg, &[("OverrideConsole", Some("false".into()))])?;
    }
    let mut child = command(&app, &args)?.spawn()?;
    let _ = app.emit("game-state", GameEvent { id: id.clone(), state: "launching".into(), detail: None });
    let app2 = app.clone();
    tauri::async_runtime::spawn(async move {
        let status = child.wait().await;
        // Prism exits when the game closes, or straight away if it handed the request to an
        // already-open Prism. Give the game a moment to show up before declaring it stopped.
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        if !scan_running().contains_key(&id) {
            let detail = status.ok().and_then(|s| s.code()).map(|c| c.to_string());
            let _ = app2.emit("game-state", GameEvent { id, state: "stopped".into(), detail });
        }
    });
    Ok(())
}

/// Opens Prism's own window (Microsoft accounts, Java settings, advanced instance options).
#[tauri::command]
pub async fn open_prism(app: AppHandle, instance: Option<String>) -> Result<()> {
    let args = match instance {
        Some(i) if valid_id(&i) => vec!["--show".to_string(), i],
        _ => vec![],
    };
    command(&app, &args)?.spawn()?;
    Ok(())
}

#[derive(Serialize)]
pub struct PrismInfo {
    found: bool,
    kind: Option<String>,
    path: Option<String>,
    data_dir: String,
}

#[tauri::command]
pub async fn prism_info(app: AppHandle) -> Result<PrismInfo> {
    let found = locate(&app);
    Ok(PrismInfo {
        found: found.is_some(),
        kind: found.as_ref().map(|b| match b {
            PrismBin::Native(_, k) => k.to_string(),
            PrismBin::Flatpak => "flatpak".into(),
        }),
        path: found.and_then(|b| match b {
            PrismBin::Native(p, _) => Some(p.to_string_lossy().to_string()),
            PrismBin::Flatpak => Some(FLATPAK_ID.into()),
        }),
        data_dir: prism_root().to_string_lossy().to_string(),
    })
}

// ---------------- version metadata (every Java Edition version) ----------------

#[tauri::command]
pub async fn mc_versions(state: State<'_, AppState>) -> Result<Vec<Value>> {
    let v: Value = state
        .http
        .get(format!("{PRISM_META}/net.minecraft/index.json"))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(v["versions"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|x| {
            json!({
                "version": x["version"],
                "type": x["type"],
                "released": x["releaseTime"],
                "recommended": x["recommended"].as_bool().unwrap_or(false),
            })
        })
        .collect())
}

#[tauri::command]
pub async fn loader_versions(state: State<'_, AppState>, loader: String, mc_version: String) -> Result<Vec<Value>> {
    let uid = loader_uid(&loader).ok_or_else(|| AppError::msg("Unknown mod loader."))?;
    let get = |uid: &str| {
        let http = state.http.clone();
        let url = format!("{PRISM_META}/{uid}/index.json");
        async move { http.get(url).send().await?.error_for_status()?.json::<Value>().await }
    };
    if matches!(loader.as_str(), "fabric" | "quilt") {
        // Fabric/Quilt loaders are version-independent; they need intermediary mappings for this MC.
        let inter = get("net.fabricmc.intermediary").await?;
        let has = inter["versions"].as_array().into_iter().flatten().any(|v| v["version"] == mc_version.as_str());
        if !has {
            return Ok(vec![]);
        }
    }
    let idx = get(uid).await?;
    Ok(idx["versions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|v| {
            let reqs = v["requires"].as_array();
            match reqs {
                Some(r) if !matches!(loader.as_str(), "fabric" | "quilt") => r
                    .iter()
                    .any(|q| q["uid"] == "net.minecraft" && q["equals"] == mc_version.as_str()),
                _ => true,
            }
        })
        .map(|v| json!({"version": v["version"], "recommended": v["recommended"].as_bool().unwrap_or(false), "released": v["releaseTime"]}))
        .collect())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// Spawns a fake "java" whose command line points into an instance folder (like Prism does),
    /// then checks we detect it and can stop it.
    #[test]
    fn detects_and_stops_a_running_game() {
        let home = std::env::temp_dir().join(format!("pn-run-test-{}", std::process::id()));
        std::env::set_var("PN_LAUNCHER_HOME", &home);
        let natives = prism_root().join("instances").join("Test-1").join("natives");
        let mut child = std::process::Command::new("bash")
            .arg("-c")
            .arg(format!("exec -a java python3 -c 'import time; time.sleep(60)' -Djava.library.path={}", natives.display()))
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(500));
        let found = scan_running();
        assert_eq!(found.get("Test-1"), Some(&child.id()), "found: {found:?}");
        assert!(kill_pid(child.id()), "kill_pid returned false");
        let status = child.wait().unwrap();
        assert!(!status.success());
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(!scan_running().contains_key("Test-1"));
    }
}

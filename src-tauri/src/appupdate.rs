//! Launcher self-updates from GitHub Releases (`latest.json`, signed with the updater key).
//!
//! With auto-update on, the launcher checks shortly after it starts and then every few hours,
//! downloads a new version in the background, waits until no game, server or setup is running,
//! then installs it and restarts. With it off, it still tells you about a new version and
//! installs it when you press Update now. Every download is checked against the public key in
//! tauri.conf.json before it's installed, so only builds signed by Planet Nation are accepted.

use crate::config::data_root;
use crate::error::{AppError, Result};
use serde::{Deserialize, Serialize};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::{Update, UpdaterExt};

const FIRST_CHECK: Duration = Duration::from_secs(20);
const CHECK_EVERY: Duration = Duration::from_secs(4 * 3600);
const IDLE_POLL: Duration = Duration::from_secs(15);

#[derive(Serialize, Deserialize, Default)]
struct Prefs {
    #[serde(default = "yes")]
    auto_update: bool,
    /// Version we were on before installing an update, so the next start can say "Updated to …".
    #[serde(default)]
    updated_from: Option<String>,
}
fn yes() -> bool {
    true
}

fn prefs_path() -> std::path::PathBuf {
    data_root().join("launcher.json")
}
fn load_prefs() -> Prefs {
    std::fs::read(prefs_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Prefs { auto_update: true, updated_from: None })
}
fn save_prefs(p: &Prefs) -> Result<()> {
    std::fs::create_dir_all(data_root())?;
    std::fs::write(prefs_path(), serde_json::to_vec_pretty(p)?)?;
    Ok(())
}

#[derive(Serialize, Clone, Default)]
pub struct Status {
    current: String,
    auto: bool,
    /// idle | checking | up_to_date | available | downloading | ready | installing | error
    state: String,
    version: Option<String>,
    notes: Option<String>,
    /// 0–1 while downloading.
    progress: Option<f64>,
    error: Option<String>,
    last_check: Option<u64>,
    /// Set on the first start after an update: the version we came from.
    updated_from: Option<String>,
    /// Updates aren't installed from development builds.
    dev: bool,
}

static STATUS: LazyLock<Mutex<Status>> = LazyLock::new(Default::default);
/// The update that was found, and its downloaded (signature-checked) bytes once downloaded.
static PENDING: LazyLock<Mutex<Option<(Update, Option<Vec<u8>>)>>> = LazyLock::new(Default::default);
/// One check/download at a time.
static BUSY: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// An automatic install that failed (e.g. the password prompt was cancelled) isn't retried for this version.
static GAVE_UP: LazyLock<Mutex<Option<String>>> = LazyLock::new(Default::default);

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn update_status(app: &AppHandle, f: impl FnOnce(&mut Status)) {
    let s = {
        let mut s = STATUS.lock().unwrap();
        f(&mut s);
        s.clone()
    };
    let _ = app.emit("app-update", s);
}

/// Something the update must not interrupt: a game, a local server, or a server being set up.
fn busy() -> bool {
    crate::prism::any_running() || crate::localserver::any_busy()
}

pub fn start(app: AppHandle) {
    let prefs = load_prefs();
    {
        let mut s = STATUS.lock().unwrap();
        s.current = app.package_info().version.to_string();
        s.auto = prefs.auto_update;
        s.state = "idle".into();
        s.dev = cfg!(debug_assertions);
        s.updated_from = prefs.updated_from.filter(|v| *v != s.current);
    }
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_CHECK).await;
        loop {
            if STATUS.lock().unwrap().auto {
                let _ = check(&app, true).await;
            }
            tokio::time::sleep(CHECK_EVERY).await;
        }
    });
}

/// Checks for an update; with `install` (auto-update, or the Update now button) also downloads
/// it and installs it once the launcher is idle.
async fn check(app: &AppHandle, install: bool) -> Result<Status> {
    let Ok(_guard) = BUSY.try_lock() else {
        return Ok(STATUS.lock().unwrap().clone());
    };
    // Already downloaded and waiting: nothing to fetch again.
    let ready = PENDING.lock().unwrap().as_ref().is_some_and(|(_, b)| b.is_some());
    if ready {
        if install {
            *GAVE_UP.lock().unwrap() = None;
            install_when_idle(app.clone());
        }
        return Ok(STATUS.lock().unwrap().clone());
    }

    update_status(app, |s| {
        s.state = "checking".into();
        s.error = None;
    });
    let found = match app.updater().map_err(|e| AppError::msg(e.to_string())) {
        Ok(u) => u.check().await.map_err(|e| AppError::msg(e.to_string())),
        Err(e) => Err(e),
    };
    let update = match found {
        Ok(Some(u)) => u,
        Ok(None) => {
            *PENDING.lock().unwrap() = None;
            update_status(app, |s| {
                s.state = "up_to_date".into();
                s.version = None;
                s.notes = None;
                s.last_check = Some(now_ms());
            });
            return Ok(STATUS.lock().unwrap().clone());
        }
        Err(e) => {
            update_status(app, |s| {
                s.state = "error".into();
                s.error = Some(format!("Couldn't check for updates: {e}"));
                s.last_check = Some(now_ms());
            });
            return Err(e);
        }
    };

    let version = update.version.clone();
    update_status(app, |s| {
        s.state = "available".into();
        s.version = Some(version.clone());
        s.notes = update.body.clone().filter(|b| !b.trim().is_empty());
        s.last_check = Some(now_ms());
    });
    *PENDING.lock().unwrap() = Some((update.clone(), None));
    if !install || cfg!(debug_assertions) || GAVE_UP.lock().unwrap().as_deref() == Some(version.as_str()) {
        return Ok(STATUS.lock().unwrap().clone());
    }

    update_status(app, |s| {
        s.state = "downloading".into();
        s.progress = Some(0.0);
    });
    let mut got = 0usize;
    let mut last = 0.0f64;
    let app2 = app.clone();
    let bytes = update
        .download(
            |chunk, total| {
                got += chunk;
                if let Some(t) = total.filter(|t| *t > 0) {
                    let p = got as f64 / t as f64;
                    if p - last >= 0.02 {
                        last = p;
                        update_status(&app2, |s| s.progress = Some(p.min(1.0)));
                    }
                }
            },
            || {},
        )
        .await;
    match bytes {
        Ok(b) => {
            *PENDING.lock().unwrap() = Some((update, Some(b)));
            update_status(app, |s| {
                s.state = "ready".into();
                s.progress = None;
            });
            install_when_idle(app.clone());
        }
        Err(e) => {
            update_status(app, |s| {
                s.state = "error".into();
                s.progress = None;
                s.error = Some(format!("Couldn't download PN Launcher {version}: {e}"));
            });
            return Err(AppError::msg(e.to_string()));
        }
    }
    Ok(STATUS.lock().unwrap().clone())
}

static WAITING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Installs the downloaded update as soon as nothing important is running, then restarts.
fn install_when_idle(app: AppHandle) {
    if WAITING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        while busy() {
            tokio::time::sleep(IDLE_POLL).await;
        }
        WAITING.store(false, std::sync::atomic::Ordering::SeqCst);
        let Some((update, Some(bytes))) = PENDING.lock().unwrap().clone() else { return };
        let version = update.version.clone();
        update_status(&app, |s| s.state = "installing".into());
        // Give the window a moment to show the "installing" notice.
        tokio::time::sleep(Duration::from_secs(3)).await;
        let mut prefs = load_prefs();
        prefs.updated_from = Some(STATUS.lock().unwrap().current.clone());
        let _ = save_prefs(&prefs);
        // Windows runs the installer and exits here; Linux .deb asks for the system password.
        let r = tauri::async_runtime::spawn_blocking(move || update.install(bytes)).await;
        let msg = match r {
            Ok(Ok(())) => app.restart(),
            Ok(Err(e)) => e.to_string(),
            Err(e) => e.to_string(),
        };
        prefs.updated_from = None;
        let _ = save_prefs(&prefs);
        *GAVE_UP.lock().unwrap() = Some(version.clone());
        update_status(&app, |s| {
            s.state = "ready".into();
            s.error = Some(format!("PN Launcher {version} didn't install: {msg}"));
        });
    });
}

#[tauri::command]
pub async fn app_update_status() -> Result<Status> {
    Ok(STATUS.lock().unwrap().clone())
}

/// The Check for updates button: checks, and with auto-update on also downloads and installs.
#[tauri::command]
pub async fn check_app_update(app: AppHandle) -> Result<Status> {
    let auto = STATUS.lock().unwrap().auto;
    check(&app, auto).await
}

/// The Update now button.
#[tauri::command]
pub async fn install_app_update(app: AppHandle) -> Result<Status> {
    if cfg!(debug_assertions) {
        return Err(AppError::msg("Updates aren't installed from development builds."));
    }
    *GAVE_UP.lock().unwrap() = None;
    check(&app, true).await
}

#[tauri::command]
pub async fn set_auto_update(app: AppHandle, enabled: bool) -> Result<Status> {
    let mut p = load_prefs();
    p.auto_update = enabled;
    save_prefs(&p)?;
    update_status(&app, |s| s.auto = enabled);
    if enabled {
        tauri::async_runtime::spawn(async move {
            let _ = check(&app, true).await;
        });
    }
    Ok(STATUS.lock().unwrap().clone())
}

/// Clears the "Updated to …" notice once it has been shown.
#[tauri::command]
pub async fn ack_app_update() -> Result<()> {
    let mut p = load_prefs();
    p.updated_from = None;
    save_prefs(&p)?;
    STATUS.lock().unwrap().updated_from = None;
    Ok(())
}

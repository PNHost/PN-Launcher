//! Downloads from the Planet Nation content directories (mods, shaders, resource packs, modpacks)
//! straight into Prism instances.

use crate::config::data_root;
use crate::error::{AppError, Result};
use crate::prism::{self, content_folder, game_dir, instance_dir, Instance};
use crate::state::AppState;
use futures_util::StreamExt;
use serde::Serialize;
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use tauri::{AppHandle, Emitter, State};
use tokio::io::AsyncWriteExt;

#[derive(Clone, Serialize)]
struct Progress {
    job: String,
    label: String,
    done: u64,
    total: Option<u64>,
    stage: String,
}

pub(crate) fn emit(app: &AppHandle, job: &str, label: &str, done: u64, total: Option<u64>, stage: &str) {
    let _ = app.emit(
        "download-progress",
        Progress { job: job.into(), label: label.into(), done, total, stage: stage.into() },
    );
}

fn check_url(u: &str) -> Result<url::Url> {
    let url = url::Url::parse(u).map_err(|_| AppError::msg("Invalid download link."))?;
    if url.scheme() != "https" {
        return Err(AppError::msg("Only https downloads are allowed."));
    }
    Ok(url)
}

pub(crate) fn sanitize_filename(name: &str) -> String {
    let n: String = name
        .chars()
        .map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c })
        .collect();
    let n = n.trim().trim_start_matches('.').to_string();
    if n.is_empty() { "download".into() } else { n.chars().take(150).collect() }
}

fn filename_from_disposition(h: &str) -> Option<String> {
    if let Some(i) = h.find("filename*=") {
        let v = h[i + 10..].split(';').next()?.trim().trim_matches('"');
        let v = v.splitn(2, "''").last()?;
        return Some(percent_encoding::percent_decode_str(v).decode_utf8_lossy().into_owned());
    }
    let i = h.find("filename=")?;
    Some(h[i + 9..].split(';').next()?.trim().trim_matches('"').to_string())
}

/// Downloads `url` into `dir`, returning the saved path. Web pages are refused (ExternalPage).
pub(crate) async fn download(
    app: &AppHandle,
    http: &reqwest::Client,
    url: &str,
    dir: &Path,
    fallback_name: &str,
    job: &str,
) -> Result<PathBuf> {
    let url = check_url(url)?;
    let res = http.get(url.clone()).send().await?.error_for_status()?;
    let final_url = res.url().clone();
    let ctype = res
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if ctype.starts_with("text/html") {
        return Err(AppError::ExternalPage(final_url.to_string()));
    }
    let name = res
        .headers()
        .get(reqwest::header::CONTENT_DISPOSITION)
        .and_then(|v| v.to_str().ok())
        .and_then(filename_from_disposition)
        .or_else(|| {
            final_url
                .path_segments()
                .and_then(|mut s| s.next_back().map(str::to_string))
                .filter(|s| s.contains('.'))
                .map(|s| percent_encoding::percent_decode_str(&s).decode_utf8_lossy().into_owned())
        })
        .unwrap_or_else(|| fallback_name.to_string());
    let name = sanitize_filename(&name);
    tokio::fs::create_dir_all(dir).await?;
    let dest = dir.join(&name);
    let part = dir.join(format!(".{name}.part"));
    let total = res.content_length();
    let mut file = tokio::fs::File::create(&part).await?;
    let mut stream = res.bytes_stream();
    let mut done: u64 = 0;
    let mut last_emit = 0u64;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        file.write_all(&chunk).await?;
        done += chunk.len() as u64;
        if done - last_emit > 256 * 1024 {
            emit(app, job, &name, done, total, "downloading");
            last_emit = done;
        }
    }
    file.flush().await?;
    drop(file);
    tokio::fs::rename(&part, &dest).await?;
    emit(app, job, &name, done, total, "done");
    Ok(dest)
}

/// Install a mod / resource pack / shader pack into an instance.
#[tauri::command]
pub async fn install_content(
    app: AppHandle,
    state: State<'_, AppState>,
    instance: String,
    kind: String,
    url: String,
    name: String,
    meta: Option<crate::index::ContentMeta>,
) -> Result<String> {
    let folder = content_folder(&kind)?;
    let dir = game_dir(&instance_dir(&instance)?).join(folder);
    let ext = if folder == "mods" { "jar" } else { "zip" };
    let fallback = format!("{}.{ext}", sanitize_filename(&name));
    let job = format!("{kind}:{instance}:{name}");
    emit(&app, &job, &name, 0, None, "starting");
    let path = match download(&app, &state.http, &url, &dir, &fallback, &job).await {
        Ok(p) => p,
        Err(e) => {
            emit(&app, &job, &name, 0, None, "error");
            return Err(e);
        }
    };
    let filename = path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();

    if let Some(m) = meta {
        // Updating: remove the old file (enabled or disabled) and its metadata.
        if let Some(old) = m.replaces.as_deref().filter(|o| !o.contains(['/', '\\']) && !o.starts_with('.')) {
            let old = old.trim_end_matches(".disabled");
            if old != filename {
                for f in [old.to_string(), format!("{old}.disabled")] {
                    let _ = std::fs::remove_file(dir.join(f));
                }
            }
            crate::index::remove_for(&dir, old);
        }
        crate::index::remove_for(&dir, &filename);
        let bytes = tokio::fs::read(&path).await?;
        let (fmt, hash) = if m.provider == "curseforge" {
            ("sha1", hex::encode(Sha1::digest(&bytes)))
        } else {
            ("sha512", hex::encode(sha2::Sha512::digest(&bytes)))
        };
        crate::index::write(&dir, &filename, &url, fmt, &hash, &m)?;
    }
    Ok(filename)
}

// ---------------- modpacks ----------------

fn safe_rel_path(p: &str) -> Option<PathBuf> {
    let path = Path::new(p);
    if path.is_absolute() {
        return None;
    }
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::Normal(s) => out.push(s),
            Component::CurDir => {}
            _ => return None,
        }
    }
    if out.as_os_str().is_empty() { None } else { Some(out) }
}

#[derive(Serialize)]
pub struct ModpackResult {
    instance: Option<Instance>,
    handed_to_prism: bool,
    /// CurseForge files whose authors don't allow third-party downloads (download these by hand).
    blocked: Vec<Value>,
}

/// Install a modpack. Modrinth `.mrpack` packs are installed natively as a new instance; any
/// other format (CurseForge, Prism/MultiMC export, ATLauncher...) is passed to Prism's importer.
#[tauri::command]
pub async fn install_modpack(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
    name: String,
) -> Result<ModpackResult> {
    let job = format!("modpack:{name}");
    let tmp = data_root().join("downloads");
    emit(&app, &job, &name, 0, None, "starting");
    let archive = download(&app, &state.http, &url, &tmp, &format!("{}.zip", sanitize_filename(&name)), &job).await?;

    let index: Option<Value> = {
        let f = std::fs::File::open(&archive)?;
        let mut zip = zip::ZipArchive::new(f)?;
        let r = match zip.by_name("modrinth.index.json") {
            Ok(mut e) => {
                let mut s = String::new();
                e.read_to_string(&mut s)?;
                Some(serde_json::from_str(&s)?)
            }
            Err(_) => None,
        };
        r
    };

    let Some(index) = index else {
        let r = install_other_pack(&app, &state, &archive, &name, &job).await;
        let _ = std::fs::remove_file(&archive);
        return r;
    };

    // --- Modrinth pack ---
    let deps = &index["dependencies"];
    let mc = deps["minecraft"].as_str().ok_or_else(|| AppError::msg("Modpack doesn't say which Minecraft version it needs."))?;
    let (loader, lv) = [("fabric", "fabric-loader"), ("quilt", "quilt-loader"), ("forge", "forge"), ("neoforge", "neoforge")]
        .iter()
        .find_map(|(l, key)| deps[*key].as_str().map(|v| (Some(*l), Some(v.to_string()))))
        .unwrap_or((None, None));
    let pack_name = index["name"].as_str().unwrap_or(&name).to_string();
    let inst = prism::create_instance_sync(&pack_name, mc, loader, lv.as_deref(), None)?;
    let gdir = game_dir(Path::new(&inst.path));

    let files: Vec<Value> = index["files"].as_array().cloned().unwrap_or_default();
    let wanted: Vec<Value> = files
        .into_iter()
        .filter(|f| f.pointer("/env/client").and_then(Value::as_str) != Some("unsupported"))
        .collect();
    let total = wanted.len() as u64;
    let mut done = 0u64;
    let results = futures_util::stream::iter(wanted.into_iter().map(|f| {
        let http = state.http.clone();
        let gdir = gdir.clone();
        async move {
            let rel = f["path"].as_str().and_then(safe_rel_path).ok_or_else(|| AppError::msg("Modpack contains an unsafe file path."))?;
            let url = f["downloads"][0].as_str().ok_or_else(|| AppError::msg("Modpack file has no download link."))?.to_string();
            check_url(&url)?;
            let bytes = http.get(&url).send().await?.error_for_status()?.bytes().await?;
            if let Some(expected) = f.pointer("/hashes/sha1").and_then(Value::as_str) {
                let got = hex::encode(Sha1::digest(&bytes));
                if !got.eq_ignore_ascii_case(expected) {
                    return Err(AppError::msg(format!("Checksum mismatch for {}", rel.display())));
                }
            }
            let dest = gdir.join(&rel);
            if let Some(parent) = dest.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }
            tokio::fs::write(dest, &bytes).await?;
            Ok::<_, AppError>(())
        }
    }))
    .buffer_unordered(6);
    futures_util::pin_mut!(results);
    while let Some(r) = results.next().await {
        r?;
        done += 1;
        emit(&app, &job, &pack_name, done, Some(total), "installing");
    }

    // overrides/ and client-overrides/ are copied over the game folder.
    {
        let f = std::fs::File::open(&archive)?;
        let mut zip = zip::ZipArchive::new(f)?;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i)?;
            let Some(enclosed) = entry.enclosed_name() else { continue };
            let rel = enclosed
                .strip_prefix("client-overrides")
                .or_else(|_| enclosed.strip_prefix("overrides"))
                .ok()
                .map(Path::to_path_buf);
            let Some(rel) = rel.filter(|r| !r.as_os_str().is_empty()) else { continue };
            let dest = gdir.join(rel);
            if entry.is_dir() {
                std::fs::create_dir_all(&dest)?;
                continue;
            }
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut out = std::fs::File::create(&dest)?;
            std::io::copy(&mut entry, &mut out)?;
        }
    }
    let _ = std::fs::remove_file(&archive);
    emit(&app, &job, &pack_name, total, Some(total), "done");
    Ok(ModpackResult { instance: Some(inst), handed_to_prism: false, blocked: vec![] })
}

// ---------------- CurseForge (through Planet Nation) ----------------

/// CurseForge's API requires a secret key, so the launcher never calls it directly. Requests go to
/// the Planet Nation panel's `/api/launcher/curseforge/…` relay, which holds the key server-side
/// and only answers callers with a valid Planet Nation login (our OIDC access token).
#[tauri::command]
pub async fn cf_request(
    state: State<'_, AppState>,
    path: String,
    query: Option<std::collections::HashMap<String, String>>,
) -> Result<Value> {
    if path.is_empty() || path.len() > 120 || path.contains("..") || !path.chars().all(|c| c.is_ascii_alphanumeric() || c == '/' || c == '-') {
        return Err(AppError::msg("Invalid CurseForge request."));
    }
    let token = crate::auth::access_token(&state).await?;
    let url = format!("{}/api/launcher/curseforge/{}", crate::config::PANEL_URL, path.trim_start_matches('/'));
    let res = state
        .http
        .get(url)
        .query(&query.unwrap_or_default())
        .bearer_auth(token)
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await?;
    let status = res.status();
    let text = res.text().await.unwrap_or_default();
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if status.is_success() && !v.is_null() {
        return Ok(v);
    }
    if v.is_null() && (status.as_u16() == 404 || status.is_success()) {
        return Err(AppError::msg("CurseForge isn't available yet — the Planet Nation relay isn't installed."));
    }
    let msg = v.get("error").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| format!("CurseForge request failed (HTTP {status})."));
    Err(AppError::Msg(msg))
}

// ---------------- CurseForge & Prism/MultiMC packs (no Prism window) ----------------

fn read_zip_json(archive: &Path, name: &str) -> Option<Value> {
    let f = std::fs::File::open(archive).ok()?;
    let mut zip = zip::ZipArchive::new(f).ok()?;
    let mut e = zip.by_name(name).ok()?;
    let mut s = String::new();
    e.read_to_string(&mut s).ok()?;
    serde_json::from_str(&s).ok()
}

/// Copies every zip entry under `prefix` into `dest` (path-traversal safe).
fn extract_prefix(archive: &Path, prefix: &Path, dest: &Path) -> Result<()> {
    let f = std::fs::File::open(archive)?;
    let mut zip = zip::ZipArchive::new(f)?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let Some(enclosed) = entry.enclosed_name() else { continue };
        let Ok(rel) = enclosed.strip_prefix(prefix) else { continue };
        if rel.as_os_str().is_empty() {
            continue;
        }
        let out = dest.join(rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut w = std::fs::File::create(&out)?;
        std::io::copy(&mut entry, &mut w)?;
    }
    Ok(())
}

async fn install_other_pack(app: &AppHandle, state: &AppState, archive: &Path, name: &str, job: &str) -> Result<ModpackResult> {
    // --- CurseForge (manifest.json) ---
    if let Some(m) = read_zip_json(archive, "manifest.json").filter(|m| m["manifestType"] == "minecraftModpack") {
        let mc = m.pointer("/minecraft/version").and_then(Value::as_str).ok_or_else(|| AppError::msg("Modpack has no Minecraft version."))?;
        let loader_id = m.pointer("/minecraft/modLoaders").and_then(Value::as_array).and_then(|a| {
            a.iter().find(|l| l["primary"].as_bool().unwrap_or(false)).or_else(|| a.first()).and_then(|l| l["id"].as_str())
        });
        let (loader, lv) = match loader_id.and_then(|id| id.split_once('-')) {
            Some((l @ ("forge" | "neoforge" | "fabric" | "quilt"), v)) => (Some(l), Some(v.to_string())),
            _ => (None, None),
        };
        let pack_name = m["name"].as_str().unwrap_or(name).to_string();
        let inst = prism::create_instance_sync(&pack_name, mc, loader, lv.as_deref(), None)?;
        let gdir = game_dir(Path::new(&inst.path));
        let files: Vec<Value> = m["files"].as_array().cloned().unwrap_or_default();
        let total = files.len() as u64;
        let token = crate::auth::access_token(state).await?;
        let mut blocked = Vec::new();
        for (n, f) in files.iter().enumerate() {
            let (Some(p), Some(fid)) = (f["projectID"].as_i64(), f["fileID"].as_i64()) else { continue };
            let res: Value = state
                .http
                .get(format!("{}/api/launcher/curseforge/mod/{p}/files/{fid}/download", crate::config::PANEL_URL))
                .bearer_auth(&token)
                .header(reqwest::header::ACCEPT, "application/json")
                .send()
                .await?
                .json()
                .await
                .map_err(|_| AppError::msg("CurseForge isn't available yet — the Planet Nation relay isn't installed."))?;
            if let Some(err) = res.get("error").and_then(Value::as_str) {
                return Err(AppError::msg(err.to_string()));
            }
            match res["url"].as_str() {
                Some(url) => {
                    let fname = url.rsplit('/').next().unwrap_or("file.jar");
                    let fname = percent_encoding::percent_decode_str(fname).decode_utf8_lossy().to_string();
                    let folder = if fname.ends_with(".zip") { "resourcepacks" } else { "mods" };
                    download(app, &state.http, url, &gdir.join(folder), &sanitize_filename(&fname), job).await?;
                }
                None => blocked.push(json!({"project_id": p, "file_id": fid, "page_url": res["page_url"]})),
            }
            emit(app, job, &pack_name, n as u64 + 1, Some(total), "installing");
        }
        let overrides = m["overrides"].as_str().unwrap_or("overrides");
        extract_prefix(archive, Path::new(overrides), &gdir)?;
        emit(app, job, &pack_name, total, Some(total), "done");
        return Ok(ModpackResult { instance: Some(inst), handed_to_prism: false, blocked });
    }

    // --- Prism / MultiMC export (instance.cfg at the root or in one top folder) ---
    let top = {
        let f = std::fs::File::open(archive)?;
        let zip = zip::ZipArchive::new(f)?;
        let names: Vec<String> = zip.file_names().map(str::to_string).collect();
        names.iter().find(|n| n.ends_with("instance.cfg") && n.matches('/').count() <= 1).map(|n| n.trim_end_matches("instance.cfg").to_string())
    };
    if let Some(top) = top {
        let cfg_text = {
            let f = std::fs::File::open(archive)?;
            let mut zip = zip::ZipArchive::new(f)?;
            let mut e = zip.by_name(&format!("{top}instance.cfg"))?;
            let mut s = String::new();
            e.read_to_string(&mut s)?;
            s
        };
        let pack_name = cfg_text
            .lines()
            .find_map(|l| l.strip_prefix("name="))
            .map(|n| n.trim().trim_matches('"').to_string())
            .unwrap_or_else(|| name.to_string());
        // Create the folder through the normal path (unique id), then overwrite with the pack.
        let inst = prism::create_instance_sync(&pack_name, "1.21.4", None, None, None)?;
        let dir = PathBuf::from(&inst.path);
        let _ = std::fs::remove_dir_all(dir.join("minecraft"));
        extract_prefix(archive, Path::new(top.trim_end_matches('/')), &dir)?;
        if !dir.join("mmc-pack.json").is_file() {
            return Err(AppError::msg("That pack is missing its mmc-pack.json."));
        }
        crate::ini::set(&dir.join("instance.cfg"), &[("name", Some(pack_name.clone()))])?;
        emit(app, job, &pack_name, 1, Some(1), "done");
        let inst = prism::read_instance(&dir).ok_or_else(|| AppError::msg("Couldn't read the imported instance."))?;
        return Ok(ModpackResult { instance: Some(inst), handed_to_prism: false, blocked: vec![] });
    }

    emit(app, job, name, 0, None, "error");
    Err(AppError::msg("That modpack format isn't supported (use Modrinth .mrpack, CurseForge or Prism/MultiMC exports)."))
}

//! Maps (worlds), schematics (WorldEdit / Litematica) and per-world datapacks.

use crate::config::data_root;
use crate::content::{download, emit, sanitize_filename};
use crate::error::{AppError, Result};
use crate::prism::{game_dir, instance_dir};
use crate::state::AppState;
use serde_json::{json, Value};
use std::path::{Component, Path, PathBuf};
use tauri::{AppHandle, State};

fn safe_name(n: &str) -> Result<()> {
    if n.is_empty() || n.contains(['/', '\\']) || n.starts_with('.') || n.len() > 255 {
        return Err(AppError::msg("Invalid name."));
    }
    Ok(())
}

fn world_dir(id: &str, world: &str) -> Result<PathBuf> {
    safe_name(world)?;
    let p = game_dir(&instance_dir(id)?).join("saves").join(world);
    if !p.join("level.dat").is_file() {
        return Err(AppError::msg("That world no longer exists."));
    }
    Ok(p)
}

fn unique_dir(parent: &Path, base: &str) -> PathBuf {
    let base = sanitize_filename(base);
    let mut p = parent.join(&base);
    let mut n = 2;
    while p.exists() {
        p = parent.join(format!("{base} ({n})"));
        n += 1;
    }
    p
}

// ---------------- maps ----------------

/// Downloads a map (a zipped world) and adds it to the instance's worlds. The world folder is
/// found by its `level.dat`, wherever it sits inside the zip. A map's resource pack, if it has one,
/// goes into the instance's resource packs.
#[tauri::command]
pub async fn install_map(
    app: AppHandle,
    state: State<'_, AppState>,
    instance: String,
    url: String,
    name: String,
    resource_pack_url: Option<String>,
) -> Result<String> {
    let gd = game_dir(&instance_dir(&instance)?);
    let job = format!("map:{instance}:{name}");
    emit(&app, &job, &name, 0, None, "starting");
    let archive = download(&app, &state.http, &url, &data_root().join("downloads"), &format!("{}.zip", sanitize_filename(&name)), &job).await?;
    let result = (|| -> Result<String> {
        let f = std::fs::File::open(&archive)?;
        let mut zip = zip::ZipArchive::new(f).map_err(|_| AppError::msg("That map isn't a zip file."))?;
        // The shallowest level.dat marks the world root.
        let root: PathBuf = (0..zip.len())
            .filter_map(|i| zip.by_index(i).ok().and_then(|e| e.enclosed_name()))
            .filter(|p| p.file_name().map(|n| n == "level.dat").unwrap_or(false))
            .min_by_key(|p| p.components().count())
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .ok_or_else(|| AppError::msg("No Minecraft world (level.dat) found in that map."))?;
        // Use the zip's folder name unless it's a generic one like "world".
        let folder_name = root
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|n| !n.is_empty() && !["world", "saves", "map", "level", "new world"].contains(&n.to_ascii_lowercase().as_str()))
            .unwrap_or_else(|| name.clone());
        let saves = gd.join("saves");
        std::fs::create_dir_all(&saves)?;
        let dest = unique_dir(&saves, &folder_name);
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i)?;
            let Some(p) = entry.enclosed_name() else { continue };
            let Ok(rel) = p.strip_prefix(&root) else { continue };
            if rel.as_os_str().is_empty() || rel.components().any(|c| !matches!(c, Component::Normal(_))) {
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
        Ok(dest.file_name().unwrap().to_string_lossy().to_string())
    })();
    let _ = std::fs::remove_file(&archive);
    let world = result?;
    if let Some(rp) = resource_pack_url.filter(|u| u.starts_with("https://")) {
        let _ = download(&app, &state.http, &rp, &gd.join("resourcepacks"), &format!("{} resources.zip", sanitize_filename(&name)), &job).await;
    }
    emit(&app, &job, &name, 1, Some(1), "done");
    Ok(world)
}

// ---------------- schematics ----------------

/// Where each schematic format goes: Litematica reads `schematics/` (.litematic, and structure
/// .nbt files); WorldEdit on Fabric/Forge/NeoForge reads `config/worldedit/schematics/`.
fn schematic_folder(format: &str) -> Result<&'static str> {
    Ok(match format {
        "litematic" | "nbt" => "schematics",
        "schem" | "schematic" => "config/worldedit/schematics",
        _ => return Err(AppError::msg("Unknown schematic format.")),
    })
}

#[tauri::command]
pub async fn install_schematic(
    app: AppHandle,
    state: State<'_, AppState>,
    instance: String,
    url: String,
    name: String,
    format: String,
) -> Result<String> {
    let dir = game_dir(&instance_dir(&instance)?).join(schematic_folder(&format)?);
    let job = format!("schematic:{instance}:{name}");
    emit(&app, &job, &name, 0, None, "starting");
    let p = download(&app, &state.http, &url, &dir, &format!("{}.{format}", sanitize_filename(&name)), &job).await?;
    Ok(p.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default())
}

#[tauri::command]
pub async fn list_schematics(id: String) -> Result<Vec<Value>> {
    let gd = game_dir(&instance_dir(&id)?);
    let mut out = Vec::new();
    for folder in ["schematics", "config/worldedit/schematics"] {
        let Ok(rd) = std::fs::read_dir(gd.join(folder)) else { continue };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            let ext = n.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
            if !["litematic", "nbt", "schem", "schematic"].contains(&ext.as_str()) {
                continue;
            }
            out.push(json!({
                "file": n, "folder": folder, "format": ext,
                "size": e.metadata().map(|m| m.len()).unwrap_or(0),
                "mod": if folder == "schematics" { "Litematica" } else { "WorldEdit" },
            }));
        }
    }
    out.sort_by(|a, b| a["file"].as_str().cmp(&b["file"].as_str()));
    Ok(out)
}

#[tauri::command]
pub async fn remove_schematic(id: String, folder: String, file: String) -> Result<()> {
    if !["schematics", "config/worldedit/schematics"].contains(&folder.as_str()) {
        return Err(AppError::msg("Unknown folder."));
    }
    safe_name(&file)?;
    std::fs::remove_file(game_dir(&instance_dir(&id)?).join(folder).join(file))?;
    Ok(())
}

// ---------------- datapacks ----------------

#[tauri::command]
pub async fn install_datapack(
    app: AppHandle,
    state: State<'_, AppState>,
    instance: String,
    world: String,
    url: String,
    name: String,
) -> Result<String> {
    let dir = world_dir(&instance, &world)?.join("datapacks");
    let job = format!("datapack:{instance}:{world}:{name}");
    emit(&app, &job, &name, 0, None, "starting");
    let p = download(&app, &state.http, &url, &dir, &format!("{}.zip", sanitize_filename(&name)), &job).await?;
    Ok(p.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default())
}

#[tauri::command]
pub async fn list_datapacks(id: String, world: String) -> Result<Vec<Value>> {
    let dir = world_dir(&id, &world)?.join("datapacks");
    let Ok(rd) = std::fs::read_dir(dir) else { return Ok(vec![]) };
    let mut v: Vec<Value> = rd
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .map(|e| json!({"file": e.file_name().to_string_lossy(), "size": e.metadata().map(|m| m.len()).unwrap_or(0), "folder": e.path().is_dir()}))
        .collect();
    v.sort_by(|a, b| a["file"].as_str().cmp(&b["file"].as_str()));
    Ok(v)
}

#[tauri::command]
pub async fn remove_datapack(id: String, world: String, file: String) -> Result<()> {
    safe_name(&file)?;
    let p = world_dir(&id, &world)?.join("datapacks").join(file);
    if p.is_dir() {
        std::fs::remove_dir_all(p)?;
    } else {
        std::fs::remove_file(p)?;
    }
    Ok(())
}

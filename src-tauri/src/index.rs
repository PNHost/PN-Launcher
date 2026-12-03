//! Prism Launcher-compatible content metadata (packwiz `.pw.toml` files in `<folder>/.index/`).
//!
//! Prism writes one file per mod/resource pack/shader it installs from Modrinth or CurseForge, so it
//! can show the real name and offer updates. PN Launcher reads and writes the exact same files, so
//! content installed by either app is recognised by both.

use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use toml::{Table, Value};

#[derive(Debug, Clone, Deserialize)]
pub struct ContentMeta {
    /// "modrinth" or "curseforge"
    pub provider: String,
    pub slug: String,
    pub name: String,
    pub project_id: String,
    pub version_id: String,
    pub version_number: Option<String>,
    pub release_type: Option<String>,
    #[serde(default)]
    pub loaders: Vec<String>,
    #[serde(default)]
    pub mc_versions: Vec<String>,
    pub side: Option<String>,
    /// When updating: the file name being replaced.
    pub replaces: Option<String>,
}

pub fn index_dir(folder: &Path) -> PathBuf {
    folder.join(".index")
}

fn slug_file(slug: &str) -> String {
    let s: String = slug
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c.to_ascii_lowercase() } else { '-' })
        .collect();
    format!("{}.pw.toml", if s.is_empty() { "content".into() } else { s })
}

/// All index entries in a folder, keyed by the content file name they describe.
pub fn read_all(folder: &Path) -> HashMap<String, (PathBuf, Table)> {
    let mut out = HashMap::new();
    let Ok(rd) = std::fs::read_dir(index_dir(folder)) else { return out };
    for e in rd.flatten() {
        let p = e.path();
        if !p.to_string_lossy().ends_with(".pw.toml") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&p) else { continue };
        let Ok(t) = text.parse::<Table>() else { continue };
        if let Some(f) = t.get("filename").and_then(Value::as_str) {
            out.insert(f.to_string(), (p, t));
        }
    }
    out
}

/// Removes the index entry that describes `filename` (if any).
pub fn remove_for(folder: &Path, filename: &str) {
    let base = filename.trim_end_matches(".disabled");
    if let Some((p, _)) = read_all(folder).remove(base) {
        let _ = std::fs::remove_file(p);
    }
}

/// Writes the index entry for a freshly installed file, in Prism's format.
pub fn write(folder: &Path, filename: &str, url: &str, hash_format: &str, hash: &str, m: &ContentMeta) -> std::io::Result<()> {
    let dir = index_dir(folder);
    std::fs::create_dir_all(&dir)?;
    let mut t = Table::new();
    t.insert("filename".into(), filename.into());
    t.insert("name".into(), m.name.clone().into());
    t.insert("side".into(), m.side.clone().unwrap_or_else(|| "both".into()).into());
    t.insert("x-prismlauncher-loaders".into(), Value::Array(m.loaders.iter().map(|l| l.clone().into()).collect()));
    t.insert("x-prismlauncher-mc-versions".into(), Value::Array(m.mc_versions.iter().map(|l| l.clone().into()).collect()));
    t.insert("x-prismlauncher-release-type".into(), m.release_type.clone().unwrap_or_else(|| "release".into()).into());
    t.insert("x-prismlauncher-version-number".into(), m.version_number.clone().unwrap_or_default().into());

    let mut dl = Table::new();
    let curseforge = m.provider == "curseforge";
    dl.insert("mode".into(), (if curseforge { "metadata:curseforge" } else { "url" }).into());
    dl.insert("url".into(), url.into());
    dl.insert("hash-format".into(), hash_format.into());
    dl.insert("hash".into(), hash.into());
    t.insert("download".into(), Value::Table(dl));

    let mut provider = Table::new();
    if curseforge {
        provider.insert("file-id".into(), Value::Integer(m.version_id.parse().unwrap_or(0)));
        provider.insert("project-id".into(), Value::Integer(m.project_id.parse().unwrap_or(0)));
    } else {
        provider.insert("mod-id".into(), m.project_id.clone().into());
        provider.insert("version".into(), m.version_id.clone().into());
    }
    let mut update = Table::new();
    update.insert(m.provider.clone(), Value::Table(provider));
    t.insert("update".into(), Value::Table(update));

    let text = toml::to_string(&t).map_err(std::io::Error::other)?;
    std::fs::write(dir.join(slug_file(&m.slug)), text)
}

/// Display/update info for one index entry, as JSON for the UI.
pub fn describe(t: &Table) -> serde_json::Value {
    let upd = t.get("update").and_then(Value::as_table);
    let (provider, project_id, version_id) = if let Some(cf) = upd.and_then(|u| u.get("curseforge")).and_then(Value::as_table) {
        (
            "curseforge",
            cf.get("project-id").map(|v| v.to_string().trim_matches('"').to_string()),
            cf.get("file-id").map(|v| v.to_string().trim_matches('"').to_string()),
        )
    } else if let Some(mr) = upd.and_then(|u| u.get("modrinth")).and_then(Value::as_table) {
        (
            "modrinth",
            mr.get("mod-id").and_then(Value::as_str).map(str::to_string),
            mr.get("version").and_then(Value::as_str).map(str::to_string),
        )
    } else {
        ("", None, None)
    };
    let dl = t.get("download").and_then(Value::as_table);
    serde_json::json!({
        "name": t.get("name").and_then(Value::as_str),
        "provider": if provider.is_empty() { None } else { Some(provider) },
        "project_id": project_id,
        "version_id": version_id,
        "version_number": t.get("x-prismlauncher-version-number").and_then(Value::as_str).filter(|s| !s.is_empty()),
        "hash": dl.and_then(|d| d.get("hash")).and_then(Value::as_str),
        "hash_format": dl.and_then(|d| d.get("hash-format")).and_then(Value::as_str),
        "locked": t.get("x-prismlauncher-lock-update").and_then(Value::as_bool).unwrap_or(false),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(provider: &str) -> ContentMeta {
        ContentMeta {
            provider: provider.into(),
            slug: "Sodium Extra!".into(),
            name: "Sodium Extra".into(),
            project_id: if provider == "curseforge" { "394468".into() } else { "PtjYWJkn".into() },
            version_id: if provider == "curseforge" { "5938204".into() } else { "abc123".into() },
            version_number: Some("0.6.0".into()),
            release_type: Some("release".into()),
            loaders: vec!["fabric".into()],
            mc_versions: vec!["1.21.4".into()],
            side: None,
            replaces: None,
        }
    }

    #[test]
    fn modrinth_roundtrip_matches_prism_layout() {
        let dir = std::env::temp_dir().join(format!("pn-index-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        write(&dir, "sodium-extra-0.6.0.jar", "https://cdn.modrinth.com/x.jar", "sha512", "deadbeef", &meta("modrinth")).unwrap();
        let file = dir.join(".index/sodium-extra-.pw.toml");
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("[update.modrinth]"), "{text}");
        assert!(text.contains("mod-id = \"PtjYWJkn\""));
        let all = read_all(&dir);
        let (_, t) = all.get("sodium-extra-0.6.0.jar").expect("indexed by filename");
        let d = describe(t);
        assert_eq!(d["provider"], "modrinth");
        assert_eq!(d["project_id"], "PtjYWJkn");
        assert_eq!(d["version_id"], "abc123");
        assert_eq!(d["hash_format"], "sha512");
        remove_for(&dir, "sodium-extra-0.6.0.jar.disabled");
        assert!(!file.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn curseforge_uses_integer_ids() {
        let dir = std::env::temp_dir().join(format!("pn-index-test-cf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        write(&dir, "a.jar", "https://edge.forgecdn.net/a.jar", "sha1", "abcd", &meta("curseforge")).unwrap();
        let text = std::fs::read_to_string(dir.join(".index/sodium-extra-.pw.toml")).unwrap();
        assert!(text.contains("mode = \"metadata:curseforge\""), "{text}");
        assert!(text.contains("file-id = 5938204") && text.contains("project-id = 394468"), "{text}");
        let all = read_all(&dir);
        let d = describe(&all.get("a.jar").unwrap().1);
        assert_eq!(d["provider"], "curseforge");
        assert_eq!(d["project_id"], "394468");
        assert_eq!(d["version_id"], "5938204");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

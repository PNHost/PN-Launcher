//! Mod compatibility check — the same checks the mod loaders do at startup, done before launch.
//!
//! Every mod jar declares what it is and what it needs:
//!   * Fabric:  `fabric.mod.json`  (depends / breaks / conflicts, nested jars in META-INF/jars)
//!   * Quilt:   `quilt.mod.json`   (quilt_loader.depends / breaks)
//!   * Forge / NeoForge: `META-INF/mods.toml` / `META-INF/neoforge.mods.toml`
//!     ([[dependencies.<id>]] with mandatory / type, Maven version ranges; jar-in-jar via
//!     META-INF/jarjar/metadata.json)
//! We read all of that (including mods bundled inside other mods) and report missing or
//! wrong-version dependencies, declared incompatibilities, duplicates, wrong-loader jars and mods
//! made for another Minecraft version.

use crate::error::Result;
use crate::prism::{game_dir, instance_dir, read_instance};
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read, Seek};

// ---------------- versions & ranges ----------------

/// Comparable version: numeric parts first, then a pre-release marker (sorts before the release).
fn parse_ver(v: &str) -> Option<(Vec<u64>, Option<String>)> {
    let v = v.trim().trim_start_matches('v');
    // "1.21.2-" (Fabric) means "1.21.2 including its pre-releases": the lowest 1.21.2 version.
    let (core, pre) = match v.find(['-', '+']) {
        Some(i) if v.as_bytes()[i] == b'-' => (&v[..i], Some(v[i + 1..].split('+').next().unwrap_or("").to_string())),
        Some(i) => (&v[..i], None),
        None => (v, None),
    };
    let nums: Option<Vec<u64>> = core.split('.').map(|p| p.parse::<u64>().ok()).collect();
    nums.filter(|n| !n.is_empty()).map(|n| (n, pre))
}

fn cmp_ver(a: &str, b: &str) -> Option<std::cmp::Ordering> {
    let (an, ap) = parse_ver(a)?;
    let (bn, bp) = parse_ver(b)?;
    for i in 0..an.len().max(bn.len()) {
        let o = an.get(i).unwrap_or(&0).cmp(bn.get(i).unwrap_or(&0));
        if o != std::cmp::Ordering::Equal {
            return Some(o);
        }
    }
    Some(match (ap, bp) {
        (None, None) => std::cmp::Ordering::Equal,
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (Some(x), Some(y)) => x.cmp(&y),
    })
}

/// One Fabric/Quilt-style predicate: "*", "1.2.3", ">=1.2", "<2", "~1.21.4", "^1.21", "1.21.x".
fn semver_pred(pred: &str, v: &str) -> bool {
    let p = pred.trim();
    if p.is_empty() || p == "*" || p.eq_ignore_ascii_case("x") {
        return true;
    }
    use std::cmp::Ordering::*;
    let check = |op: &str, rest: &str| -> Option<bool> {
        let rest = rest.trim();
        if rest.contains(['x', 'X', '*']) {
            let prefix: Vec<&str> = rest.split('.').take_while(|s| !matches!(*s, "x" | "X" | "*")).collect();
            let vparts: Vec<&str> = v.split(['.', '-', '+']).collect();
            return Some(prefix.iter().enumerate().all(|(i, s)| vparts.get(i) == Some(s)));
        }
        let o = cmp_ver(v, rest)?;
        Some(match op {
            ">=" => o != Less,
            "<=" => o != Greater,
            ">" => o == Greater,
            "<" => o == Less,
            "=" | "" => o == Equal,
            "~" => {
                // >= rest, < next minor
                let (n, _) = parse_ver(rest)?;
                let upper = if n.len() >= 2 { format!("{}.{}", n[0], n[1] + 1) } else { format!("{}", n[0] + 1) };
                o != Less && cmp_ver(v, &upper)? == Less
            }
            "^" => {
                let (n, _) = parse_ver(rest)?;
                let upper = if n[0] > 0 { format!("{}", n[0] + 1) } else { format!("0.{}", n.get(1).unwrap_or(&0) + 1) };
                o != Less && cmp_ver(v, &upper)? == Less
            }
            _ => return None,
        })
    };
    for op in [">=", "<=", ">", "<", "=", "~", "^"] {
        if let Some(rest) = p.strip_prefix(op) {
            return check(op, rest).unwrap_or(true);
        }
    }
    check("", p).unwrap_or(true)
}

/// Fabric "depends" value: a string (space-separated predicates, all must match) or an array (any).
fn fabric_range_ok(range: &Value, v: &str) -> bool {
    match range {
        Value::String(s) => s.split_whitespace().all(|p| semver_pred(p, v)),
        Value::Array(a) => a.is_empty() || a.iter().any(|r| fabric_range_ok(r, v)),
        _ => true,
    }
}

/// Maven range (Forge/NeoForge): "[1.21.4]", "[1.21,1.22)", "[1.20.1,)", "(,1.21]", comma-joined
/// alternatives, or a bare "1.21" (meaning at least that version).
pub fn maven_range_ok(range: &str, v: &str) -> bool {
    let r = range.trim();
    if r.is_empty() || r == "*" {
        return true;
    }
    if !r.starts_with(['[', '(']) {
        return cmp_ver(v, r).map(|o| o != std::cmp::Ordering::Less).unwrap_or(true);
    }
    // Split into bracketed groups.
    let mut groups = Vec::new();
    let mut cur = String::new();
    for ch in r.chars() {
        cur.push(ch);
        if ch == ']' || ch == ')' {
            groups.push(cur.trim().trim_start_matches(',').trim().to_string());
            cur.clear();
        }
    }
    groups.iter().any(|g| {
        let (open, close) = (g.chars().next().unwrap_or('['), g.chars().last().unwrap_or(']'));
        let inner = &g[1..g.len().saturating_sub(1)];
        let (lo, hi) = match inner.split_once(',') {
            Some((a, b)) => (a.trim(), b.trim()),
            None => (inner.trim(), inner.trim()),
        };
        let lo_ok = lo.is_empty() || match cmp_ver(v, lo) {
            Some(o) => if open == '[' { o != std::cmp::Ordering::Less } else { o == std::cmp::Ordering::Greater },
            None => true,
        };
        let hi_ok = hi.is_empty() || match cmp_ver(v, hi) {
            Some(o) => if close == ']' { o != std::cmp::Ordering::Greater } else { o == std::cmp::Ordering::Less },
            None => true,
        };
        lo_ok && hi_ok
    })
}

// ---------------- reading jars ----------------

#[derive(Debug, Clone)]
enum Range {
    Fabric(Value),
    Maven(String),
}

impl Range {
    fn ok(&self, v: &str) -> bool {
        match self {
            Range::Fabric(r) => fabric_range_ok(r, v),
            Range::Maven(r) => maven_range_ok(r, v),
        }
    }
    fn text(&self) -> String {
        match self {
            Range::Fabric(Value::String(s)) => s.clone(),
            Range::Fabric(Value::Array(a)) => a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" or "),
            Range::Fabric(_) => "*".into(),
            Range::Maven(s) => s.clone(),
        }
    }
    fn is_any(&self) -> bool {
        matches!(self.text().trim(), "" | "*")
    }
}

#[derive(Debug, Clone, Default)]
struct ModInfo {
    id: String,
    name: String,
    version: String,
    loader: &'static str, // "fabric" | "quilt" | "forge" | "neoforge"
    depends: Vec<(String, Option<Range>)>,
    breaks: Vec<(String, Option<Range>)>,
    conflicts: Vec<(String, Option<Range>)>,
    provides: Vec<String>,
}

fn read_entry<R: Read + Seek>(zip: &mut zip::ZipArchive<R>, name: &str) -> Option<Vec<u8>> {
    let mut e = zip.by_name(name).ok()?;
    if e.size() > 8 * 1024 * 1024 {
        return None;
    }
    let mut b = Vec::new();
    e.read_to_end(&mut b).ok()?;
    Some(b)
}

/// fabric.mod.json sometimes has comments; strip `//` lines so serde_json can read it.
fn loose_json(b: &[u8]) -> Option<Value> {
    let s = String::from_utf8_lossy(b);
    serde_json::from_str(&s).ok().or_else(|| {
        // Fabric reads these leniently: allow `//` comment lines and raw line breaks/tabs inside
        // strings (joining lines with spaces is safe — whitespace between tokens is ignored).
        let cleaned: String = s.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join(" ").replace('\t', " ");
        serde_json::from_str(&cleaned).ok()
    })
}

fn fabric_map(v: &Value) -> Vec<(String, Option<Range>)> {
    v.as_object()
        .map(|o| o.iter().map(|(k, r)| (k.clone(), Some(Range::Fabric(r.clone())))).collect())
        .unwrap_or_default()
}

/// Reads every mod in a jar (the jar's own plus nested jar-in-jar mods).
fn read_jar<R: Read + Seek>(zip: &mut zip::ZipArchive<R>, depth: u8, out: &mut Vec<ModInfo>) {
    // --- Fabric ---
    if let Some(j) = read_entry(zip, "fabric.mod.json").and_then(|b| loose_json(&b)) {
        let id = j["id"].as_str().unwrap_or_default().to_string();
        if !id.is_empty() {
            out.push(ModInfo {
                name: j["name"].as_str().unwrap_or(&id).to_string(),
                version: j["version"].as_str().unwrap_or("0").to_string(),
                loader: "fabric",
                depends: fabric_map(&j["depends"]),
                breaks: fabric_map(&j["breaks"]),
                conflicts: fabric_map(&j["conflicts"]),
                provides: j["provides"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default(),
                id,
            });
        }
        if depth < 3 {
            for nested in j["jars"].as_array().into_iter().flatten().filter_map(|x| x["file"].as_str()) {
                if let Some(b) = read_entry(zip, nested) {
                    if let Ok(mut z) = zip::ZipArchive::new(Cursor::new(b)) {
                        read_jar(&mut z, depth + 1, out);
                    }
                }
            }
        }
        return;
    }
    // --- Quilt ---
    if let Some(j) = read_entry(zip, "quilt.mod.json").and_then(|b| loose_json(&b)) {
        let q = &j["quilt_loader"];
        let id = q["id"].as_str().unwrap_or_default().to_string();
        let list = |v: &Value| -> Vec<(String, Option<Range>)> {
            v.as_array()
                .into_iter()
                .flatten()
                .filter_map(|d| match d {
                    Value::String(s) => Some((s.clone(), None)),
                    Value::Object(_) if !d["optional"].as_bool().unwrap_or(false) => {
                        Some((d["id"].as_str()?.to_string(), d.get("versions").map(|r| Range::Fabric(r.clone()))))
                    }
                    _ => None,
                })
                .collect()
        };
        if !id.is_empty() {
            out.push(ModInfo {
                name: q.pointer("/metadata/name").and_then(Value::as_str).unwrap_or(&id).to_string(),
                version: q["version"].as_str().unwrap_or("0").to_string(),
                loader: "quilt",
                depends: list(&q["depends"]),
                breaks: list(&q["breaks"]),
                provides: q["provides"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().or_else(|| x["id"].as_str()).map(str::to_string)).collect()).unwrap_or_default(),
                id,
                ..Default::default()
            });
        }
        if depth < 3 {
            for nested in q["jars"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                if let Some(b) = read_entry(zip, nested) {
                    if let Ok(mut z) = zip::ZipArchive::new(Cursor::new(b)) {
                        read_jar(&mut z, depth + 1, out);
                    }
                }
            }
        }
        return;
    }
    // --- Forge / NeoForge ---
    let (toml_bytes, loader) = match read_entry(zip, "META-INF/neoforge.mods.toml") {
        Some(b) => (Some(b), "neoforge"),
        None => (read_entry(zip, "META-INF/mods.toml"), "forge"),
    };
    if let Some(t) = toml_bytes.and_then(|b| String::from_utf8(b).ok()).and_then(|s| s.parse::<toml::Table>().ok()) {
        let manifest_ver = read_entry(zip, "META-INF/MANIFEST.MF")
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .and_then(|m| m.lines().find_map(|l| l.strip_prefix("Implementation-Version:").map(|v| v.trim().to_string())));
        let deps = t.get("dependencies").and_then(|d| d.as_table());
        for m in t.get("mods").and_then(|m| m.as_array()).into_iter().flatten() {
            let Some(id) = m.get("modId").and_then(|v| v.as_str()) else { continue };
            let mut version = m.get("version").and_then(|v| v.as_str()).unwrap_or("0").to_string();
            if version.contains("${") {
                version = manifest_ver.clone().unwrap_or_else(|| "0".into());
            }
            let mut info = ModInfo {
                id: id.to_string(),
                name: m.get("displayName").and_then(|v| v.as_str()).unwrap_or(id).to_string(),
                version,
                loader,
                ..Default::default()
            };
            for d in deps.and_then(|d| d.get(id)).and_then(|v| v.as_array()).into_iter().flatten() {
                let Some(dep) = d.get("modId").and_then(|v| v.as_str()) else { continue };
                let side = d.get("side").and_then(|v| v.as_str()).unwrap_or("BOTH");
                if side.eq_ignore_ascii_case("SERVER") {
                    continue;
                }
                let range = d.get("versionRange").and_then(|v| v.as_str()).map(|r| Range::Maven(r.to_string()));
                let kind = d
                    .get("type")
                    .and_then(|v| v.as_str())
                    .map(str::to_ascii_lowercase)
                    .unwrap_or_else(|| if d.get("mandatory").and_then(|v| v.as_bool()).unwrap_or(false) { "required".into() } else { "optional".into() });
                match kind.as_str() {
                    "required" => info.depends.push((dep.to_string(), range)),
                    "incompatible" => info.breaks.push((dep.to_string(), range)),
                    "discouraged" => info.conflicts.push((dep.to_string(), range)),
                    _ => {}
                }
            }
            out.push(info);
        }
        if depth < 3 {
            if let Some(meta) = read_entry(zip, "META-INF/jarjar/metadata.json").and_then(|b| loose_json(&b)) {
                for p in meta["jars"].as_array().into_iter().flatten().filter_map(|j| j["path"].as_str()) {
                    if let Some(b) = read_entry(zip, p) {
                        if let Ok(mut z) = zip::ZipArchive::new(Cursor::new(b)) {
                            read_jar(&mut z, depth + 1, out);
                        }
                    }
                }
            }
        }
    }
}

// ---------------- the check ----------------

#[derive(Serialize, Clone)]
pub struct Issue {
    /// "error" (the game will refuse to start or crash) or "warning" (may cause problems).
    pub severity: &'static str,
    /// missing | version | breaks | conflicts | duplicate | loader | minecraft | unknown
    pub kind: &'static str,
    /// Jar file the problem is about.
    pub file: String,
    pub mod_name: String,
    pub message: String,
    /// For missing/version problems: the mod id to look for.
    pub needs: Option<String>,
    /// For duplicates / conflicts: the other jar involved.
    pub other_file: Option<String>,
    /// Mod id the problem is about (the jar's own mod, or the one declaring the clash).
    pub mod_id: Option<String>,
    /// For breaks/conflicts: the other mod's id.
    pub other_mod_id: Option<String>,
    /// The version range involved ("0.9.x", "<=1.12.0" …).
    pub range: Option<String>,
}

#[derive(Serialize)]
pub struct Report {
    pub checked: usize,
    pub mods: Vec<serde_json::Value>,
    pub issues: Vec<Issue>,
}

/// Fabric API is split into ~40 parts ("fabric-resource-loader-v0", …) and mods usually depend on
/// those parts rather than on "fabric-api" itself. They all come from one download: Fabric API.
fn is_fabric_api_part(id: &str) -> bool {
    id == "fabric" || id == "fabric-api" || (id.starts_with("fabric-") && !id.starts_with("fabric-language-") && id != "fabric-loader")
}

/// Ids that are always present: the game, Java and the loader itself.
fn builtin(loader: &str, mc: &str, loader_ver: &str) -> HashMap<String, String> {
    let mut m = HashMap::new();
    m.insert("minecraft".into(), mc.to_string());
    m.insert("java".into(), "999".into());
    match loader {
        "fabric" => {
            m.insert("fabricloader".into(), loader_ver.into());
            m.insert("fabric-loader".into(), loader_ver.into());
            m.insert("mixinextras".into(), "999".into()); // bundled with Fabric Loader 0.15+
        }
        "quilt" => {
            m.insert("quilt_loader".into(), loader_ver.into());
            m.insert("fabricloader".into(), "999".into()); // Quilt provides Fabric Loader's API
            m.insert("quilted_fabric_api".into(), "0".into());
        }
        "forge" => {
            m.insert("forge".into(), loader_ver.into());
            m.insert("javafml".into(), "999".into());
        }
        "neoforge" => {
            m.insert("neoforge".into(), loader_ver.into());
            m.insert("javafml".into(), "999".into());
            m.insert("forge".into(), "999".into());
        }
        _ => {}
    }
    m
}

/// Checks every enabled jar in the instance's mods folder. `extra` lets the UI check a set of
/// jars that's about to be installed (paths of already-downloaded files are not needed — this is
/// for the installed state).
#[tauri::command]
pub async fn check_mods(id: String) -> Result<Report> {
    let dir = instance_dir(&id)?;
    let inst = read_instance(&dir).ok_or_else(|| crate::error::AppError::msg("Instance not found."))?;
    let mc = inst.mc_version.clone().unwrap_or_default();
    let loader = inst.loader.clone().unwrap_or_default();
    let loader_ver = inst.loader_version.clone().unwrap_or_default();
    let mods_dir = game_dir(&dir).join("mods");

    // file -> mods it contains (first = the jar's own mod)
    let mut jars: Vec<(String, Vec<ModInfo>)> = Vec::new();
    let mut issues = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&mods_dir) {
        let mut files: Vec<_> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().map(|e| e == "jar").unwrap_or(false)).collect();
        files.sort();
        for p in files {
            let file = p.file_name().unwrap().to_string_lossy().to_string();
            let mut found = Vec::new();
            if let Ok(f) = std::fs::File::open(&p) {
                if let Ok(mut z) = zip::ZipArchive::new(f) {
                    read_jar(&mut z, 0, &mut found);
                }
            }
            if found.is_empty() {
                issues.push(Issue {
                    severity: "warning",
                    kind: "unknown",
                    mod_name: file.clone(),
                    message: "This file doesn't look like a mod for any loader (or it's damaged).".into(),
                    file: file.clone(),
                    needs: None,
                    other_file: None,
                    mod_id: None,
                    other_mod_id: None,
                    range: None,
                });
            }
            jars.push((file, found));
        }
    }

    // What's available: built-ins + every mod (and what it provides), with its version.
    let mut present: HashMap<String, (String, String)> = builtin(&loader, &mc, &loader_ver).into_iter().map(|(k, v)| (k, (v, String::new()))).collect();
    for (file, mods) in &jars {
        for m in mods {
            present.entry(m.id.clone()).or_insert((m.version.clone(), file.clone()));
            for p in &m.provides {
                present.entry(p.clone()).or_insert((m.version.clone(), file.clone()));
            }
        }
    }

    let fabric_like = matches!(loader.as_str(), "fabric" | "quilt");
    let mut seen_ids: HashMap<String, String> = HashMap::new();
    let mut reported: HashSet<String> = HashSet::new();
    for (file, mods) in &jars {
        let Some(top) = mods.first() else { continue };
        // Wrong loader for the jar's own mod.
        let wrong = match (loader.as_str(), top.loader) {
            ("fabric", "fabric") | ("quilt", "fabric" | "quilt") | ("forge", "forge") | ("neoforge", "neoforge") => None,
            ("neoforge", "forge") => Some("warning"),
            ("", _) => Some("error"),
            _ => Some("error"),
        };
        if let Some(sev) = wrong {
            issues.push(Issue {
                severity: sev,
                kind: "loader",
                file: file.clone(),
                mod_name: top.name.clone(),
                message: if loader.is_empty() {
                    format!("{} is a {} mod, but this instance has no mod loader.", top.name, cap(top.loader))
                } else if sev == "warning" {
                    format!("{} is made for Forge. Some Forge mods work on NeoForge, many don't.", top.name)
                } else {
                    format!("{} is a {} mod and won't load in a {} instance.", top.name, cap(top.loader), cap(&loader))
                },
                needs: None,
                other_file: None,
                mod_id: None,
                other_mod_id: None,
                range: None,
            });
            continue;
        }
        // Duplicates (only top-level mods; bundled copies are resolved by the loader).
        if let Some(other) = seen_ids.get(&top.id) {
            issues.push(Issue {
                severity: "error",
                kind: "duplicate",
                file: file.clone(),
                mod_name: top.name.clone(),
                message: format!("{} is installed twice ({} and {}). Keep one.", top.name, other, file),
                needs: None,
                other_file: Some(other.clone()),
                mod_id: Some(top.id.clone()),
                other_mod_id: None,
                range: None,
            });
        } else {
            seen_ids.insert(top.id.clone(), file.clone());
        }

        for m in mods.iter().filter(|m| fabric_like || m.loader == top.loader) {
            for (dep, range) in &m.depends {
                let fapi = fabric_like && is_fabric_api_part(dep);
                let key = if fapi { format!("{file}|fabric-api") } else { format!("{file}|dep|{dep}") };
                if reported.contains(&key) {
                    continue;
                }
                match present.get(dep) {
                    None => {
                        reported.insert(key);
                        if fapi {
                            issues.push(Issue {
                                severity: "error",
                                kind: "missing",
                                file: file.clone(),
                                mod_name: top.name.clone(),
                                message: format!("{} needs Fabric API, which isn't installed.", m.name),
                                needs: Some("fabric-api".into()),
                                other_file: None,
                                mod_id: Some(m.id.clone()),
                                other_mod_id: None,
                                range: None,
                            });
                            continue;
                        }
                        issues.push(Issue {
                            severity: "error",
                            kind: "missing",
                            file: file.clone(),
                            mod_name: top.name.clone(),
                            message: format!(
                                "{} needs {}{}, which isn't installed.",
                                m.name,
                                dep,
                                range.as_ref().filter(|r| !r.is_any()).map(|r| format!(" ({})", r.text())).unwrap_or_default()
                            ),
                            needs: Some(dep.clone()),
                            other_file: None,
                            mod_id: Some(m.id.clone()),
                            other_mod_id: None,
                            range: range.as_ref().filter(|r| !r.is_any()).map(|r| r.text()),
                        });
                    }
                    Some((have, _)) => {
                        if let Some(r) = range {
                            if !r.ok(have) {
                                reported.insert(key);
                                if fapi {
                                    issues.push(Issue {
                                        severity: "error",
                                        kind: "version",
                                        file: file.clone(),
                                        mod_name: top.name.clone(),
                                        message: if dep == "fabric-api" {
                                            format!("{} needs Fabric API {}, but {} is installed.", m.name, r.text(), have)
                                        } else {
                                            format!("{} needs a newer Fabric API (its {} part must be {}, you have {}).", m.name, dep, r.text(), have)
                                        },
                                        needs: Some("fabric-api".into()),
                                        other_file: None,
                                        mod_id: Some(m.id.clone()),
                                        other_mod_id: None,
                                        // A part's version isn't Fabric API's own version — keep the
                                        // range only when the mod asked for "fabric-api" itself.
                                        range: (dep == "fabric-api").then(|| r.text()),
                                    });
                                    continue;
                                }
                                let (kind, msg) = if dep == "minecraft" {
                                    ("minecraft", format!("{} is made for Minecraft {}, this instance is {}.", m.name, pretty_range(&r.text()), have))
                                } else {
                                    ("version", format!("{} needs {} {}, but {} is installed.", m.name, dep, r.text(), have))
                                };
                                issues.push(Issue {
                                    severity: "error",
                                    kind,
                                    file: file.clone(),
                                    mod_name: top.name.clone(),
                                    message: msg,
                                    needs: if dep == "minecraft" { None } else { Some(dep.clone()) },
                                    other_file: None,
                                    mod_id: Some(m.id.clone()),
                                    other_mod_id: None,
                                    range: Some(r.text()),
                                });
                            }
                        }
                    }
                }
            }
            for (list, severity, kind) in [(&m.breaks, "error", "breaks"), (&m.conflicts, "warning", "conflicts")] {
                for (other, range) in list {
                    let Some((have, other_file)) = present.get(other) else { continue };
                    if other_file.is_empty() || other_file == file || other == &m.id {
                        continue;
                    }
                    // Another copy of the same mod is reported as a duplicate, not a clash.
                    let other_top = jars.iter().find(|(f, _)| f == other_file).and_then(|(_, ms)| ms.first()).map(|x| x.id.as_str());
                    if other_top == Some(top.id.as_str()) {
                        continue;
                    }
                    if range.as_ref().map(|r| r.ok(have)).unwrap_or(true) {
                        let key = format!("{file}|{kind}|{other}");
                        if reported.insert(key) {
                            let other_name = jars.iter().find(|(f, _)| f == other_file).and_then(|(_, ms)| ms.first()).map(|m| m.name.clone()).unwrap_or_else(|| other.clone());
                            issues.push(Issue {
                                severity,
                                kind,
                                file: file.clone(),
                                mod_name: top.name.clone(),
                                message: {
                                    let rng = range.as_ref().filter(|r| !r.is_any()).map(|r| r.text());
                                    let which = match &rng {
                                        Some(r) => format!("{other_name} {}", r.replace("<=", "").replace('<', "older than ").trim()),
                                        None => other_name.clone(),
                                    };
                                    let which = if rng.as_deref().map(|r| r.starts_with("<=")).unwrap_or(false) { format!("{which} or older") } else { which };
                                    if severity == "error" {
                                        format!("{} {} doesn't work with {which} — you have {other_name} {have}.", m.name, m.version)
                                    } else {
                                        format!("{} {} may have problems with {which} — you have {other_name} {have}.", m.name, m.version)
                                    }
                                },
                                needs: None,
                                other_file: Some(other_file.clone()),
                                mod_id: Some(m.id.clone()),
                                other_mod_id: Some(other.clone()),
                                range: range.as_ref().map(|r| r.text()),
                            });
                        }
                    }
                }
            }
        }
    }

    issues.sort_by_key(|i| if i.severity == "error" { 0 } else { 1 });
    let mods = jars
        .iter()
        .filter_map(|(f, ms)| ms.first().map(|m| serde_json::json!({"file": f, "id": m.id, "name": m.name, "version": m.version, "loader": m.loader})))
        .collect();
    Ok(Report { checked: jars.len(), mods, issues })
}

/// Range text in words: ">=1.21- <1.21.2-" → "1.21 to before 1.21.2", "[1.20,1.21)" → "1.20 to before 1.21".
fn pretty_range(r: &str) -> String {
    let r = r.trim();
    if let Some(inner) = r.strip_prefix('[').or_else(|| r.strip_prefix('(')) {
        let inner = inner.trim_end_matches([']', ')']);
        return match inner.split_once(',') {
            Some((a, b)) if !a.trim().is_empty() && !b.trim().is_empty() => {
                format!("{} to {}{}", a.trim(), if r.ends_with(')') { "before " } else { "" }, b.trim())
            }
            Some((a, _)) if !a.trim().is_empty() => format!("{} or newer", a.trim()),
            Some((_, b)) => format!("up to {}", b.trim()),
            None => inner.trim().to_string(),
        };
    }
    let words: Vec<String> = r
        .split_whitespace()
        .map(|t| {
            let t = t.trim_end_matches('-');
            if let Some(v) = t.strip_prefix(">=") { v.trim_end_matches('-').to_string() }
            else if let Some(v) = t.strip_prefix("<=") { format!("up to {}", v.trim_end_matches('-')) }
            else if let Some(v) = t.strip_prefix('<') { format!("before {}", v.trim_end_matches('-')) }
            else if let Some(v) = t.strip_prefix('>') { format!("after {}", v.trim_end_matches('-')) }
            else { t.trim_start_matches(['=', '~', '^']).to_string() }
        })
        .collect();
    let out = words.join(" to ");
    if words.len() == 1 && r.starts_with(">=") { format!("{out} or newer") } else { out }
}

fn cap(s: &str) -> String {
    match s {
        "neoforge" => "NeoForge".into(),
        _ => {
            let mut c = s.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fabric_predicates() {
        assert!(semver_pred(">=1.21.2", "1.21.4"));
        assert!(!semver_pred(">=1.21.5", "1.21.4"));
        assert!(semver_pred("~1.21.4", "1.21.4"));
        assert!(!semver_pred("~1.21.4", "1.22"));
        assert!(semver_pred("1.21.x", "1.21.4"));
        assert!(!semver_pred("1.20.x", "1.21.4"));
        assert!(semver_pred("*", "26.3"));
        assert!(fabric_range_ok(&Value::String(">=1.21 <1.22".into()), "1.21.4"));
        assert!(!fabric_range_ok(&Value::String(">=1.21 <1.22".into()), "1.22.1"));
        assert!(fabric_range_ok(&serde_json::json!(["1.20.1", "1.21.4"]), "1.21.4"));
        assert!(semver_pred(">=0.16.0", "0.16.9"));
        assert!(!semver_pred(">=1.21.4", "1.21.4-rc1"));
        // Fabric API 1.21.1 declares ">=1.21- <1.21.2-": not for 1.21.4.
        assert!(fabric_range_ok(&Value::String(">=1.21- <1.21.2-".into()), "1.21.1"));
        assert!(!fabric_range_ok(&Value::String(">=1.21- <1.21.2-".into()), "1.21.4"));
        assert!(fabric_range_ok(&Value::String(">=1.21.2-".into()), "1.21.2-rc.1"));
        assert!(semver_pred(">=0.16.0", "0.16.9+build.1"));
        assert_eq!(pretty_range(">=1.21- <1.21.2-"), "1.21 to before 1.21.2");
        assert_eq!(pretty_range("[1.20,1.21)"), "1.20 to before 1.21");
        assert_eq!(pretty_range("26.3.x"), "26.3.x");
    }

    #[test]
    fn maven_ranges() {
        assert!(maven_range_ok("[1.21.4]", "1.21.4"));
        assert!(!maven_range_ok("[1.21.4]", "1.21.3"));
        assert!(maven_range_ok("[1.21,1.22)", "1.21.4"));
        assert!(!maven_range_ok("[1.21,1.22)", "1.22"));
        assert!(maven_range_ok("[1.20.1,)", "26.3"));
        assert!(maven_range_ok("(,1.21]", "1.20.1"));
        assert!(maven_range_ok("[1.19,1.19.2],[1.20,1.21)", "1.20.4"));
        assert!(maven_range_ok("47", "47.3.0"));
    }
}

#[cfg(test)]
mod real_mods {
    /// Run with: PN_LAUNCHER_HOME=<dir with prism/instances/T> cargo test --lib real_mod_report -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_mod_report() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let r = rt.block_on(super::check_mods(std::env::var("PN_CHECK_ID").unwrap_or_else(|_| "T".into()))).unwrap();
        println!("checked {} jars", r.checked);
        for m in &r.mods { println!("  mod {}", m); }
        for i in &r.issues { println!("  [{}:{}] {} — {}", i.severity, i.kind, i.file, i.message); }
    }
}

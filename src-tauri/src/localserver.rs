//! Local servers: run a Minecraft server on this computer.
//!
//! Server software only comes from the official sources: Mojang (vanilla), PaperMC (Paper),
//! PurpurMC (Purpur), FabricMC, QuiltMC, MinecraftForge and NeoForged. Java comes from the
//! launcher's own runtimes, Prism's, the system, or, if none fits, Eclipse Adoptium (Temurin).
//! No API keys are needed for any of them.

use crate::config::{data_root, prism_root};
use crate::content::{download, emit};
use crate::error::{AppError, Result};
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

const KINDS: &[&str] = &["vanilla", "paper", "purpur", "folia", "fabric", "quilt", "forge", "neoforge", "velocity", "bungeecord"];
/// Proxies sit in front of other servers: their "version" is the proxy's own, not Minecraft's.
fn is_proxy(kind: &str) -> bool {
    matches!(kind, "velocity" | "bungeecord")
}
/// Kinds Planet Nation's jar mirror has.
fn mirrored(kind: &str) -> bool {
    matches!(kind, "vanilla" | "paper" | "purpur" | "folia" | "velocity" | "bungeecord")
}
const BUNGEE_CI: &str = "https://ci.md-5.net/job/BungeeCord/lastSuccessfulBuild/artifact/bootstrap/target/BungeeCord.jar";
/// Planet Nation's server jar mirror (Vanilla, Paper, Purpur…). Public, no key; jars carry a hash.
const PN_JARS: &str = concat!("https://planetnation.org", "/api/jars");
const MOJANG_MANIFEST: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const FILL_API: &str = "https://fill.papermc.io/v3/projects";
const PURPUR_API: &str = "https://api.purpurmc.org/v2/purpur";
const FABRIC_META: &str = "https://meta.fabricmc.net/v2";
const QUILT_META: &str = "https://meta.quiltmc.org/v3";
const FORGE_MAVEN: &str = "https://maven.minecraftforge.net/net/minecraftforge/forge";
const NEOFORGE_MAVEN: &str = "https://maven.neoforged.net/releases/net/neoforged";
const ADOPTIUM_API: &str = "https://api.adoptium.net/v3/binary/latest";
const LOG_LINES: usize = 1500;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LocalServer {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub mc_version: String,
    #[serde(default)]
    pub loader_version: Option<String>,
    pub memory_mb: u32,
    pub port: u16,
    #[serde(default)]
    pub java_major: u32,
    #[serde(default)]
    pub created: u64,
    /// How the server starts: `jar:<file>` (java -jar) or `args:<file>` (java @file, new Forge/NeoForge).
    #[serde(default)]
    pub launch: String,
    #[serde(default, skip_deserializing)]
    pub path: String,
    #[serde(default, skip_deserializing)]
    pub state: String,
}

struct Proc {
    pid: u32,
    stdin: ChildStdin,
    state: String,
    started: Instant,
    /// `stop` for servers, `end` for proxies.
    stop_cmd: &'static str,
}

static PROCS: LazyLock<Mutex<HashMap<String, Proc>>> = LazyLock::new(Default::default);
static LOGS: LazyLock<Mutex<HashMap<String, VecDeque<String>>>> = LazyLock::new(Default::default);
/// Lines ever logged per server (LOGS only keeps the last ones), to find what a command printed.
static TOTAL: LazyLock<Mutex<HashMap<String, u64>>> = LazyLock::new(Default::default);

/// Lines logged after `since` (a TOTAL count), oldest first.
pub(crate) fn log_since(id: &str, since: u64) -> Vec<String> {
    let now = TOTAL.lock().unwrap().get(id).copied().unwrap_or(0);
    let n = now.saturating_sub(since) as usize;
    LOGS.lock().unwrap().get(id).map(|b| b.iter().skip(b.len().saturating_sub(n)).cloned().collect()).unwrap_or_default()
}
pub(crate) fn log_total(id: &str) -> u64 {
    TOTAL.lock().unwrap().get(id).copied().unwrap_or(0)
}
/// Servers whose software is being downloaded/installed right now.
static INSTALLING: LazyLock<Mutex<std::collections::HashSet<String>>> = LazyLock::new(Default::default);
static SYS: LazyLock<Mutex<sysinfo::System>> = LazyLock::new(|| Mutex::new(sysinfo::System::new()));

#[derive(Serialize, Clone)]
struct LineEvent<'a> {
    id: &'a str,
    line: &'a str,
}
#[derive(Serialize, Clone)]
struct StateEvent<'a> {
    id: &'a str,
    state: &'a str,
}

fn servers_dir() -> PathBuf {
    data_root().join("servers")
}

pub(crate) fn server_dir(id: &str) -> Result<PathBuf> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(AppError::msg("Invalid server."));
    }
    let d = servers_dir().join(id);
    if !d.join("server.json").is_file() {
        return Err(AppError::msg("That server doesn't exist any more."));
    }
    Ok(d)
}

pub(crate) fn read_meta(dir: &Path) -> Result<LocalServer> {
    let mut s: LocalServer = serde_json::from_slice(&std::fs::read(dir.join("server.json"))?)?;
    s.path = dir.to_string_lossy().into_owned();
    s.state = match PROCS.lock().unwrap().get(&s.id) {
        Some(p) => p.state.clone(),
        None if INSTALLING.lock().unwrap().contains(&s.id) => "installing".into(),
        None if s.launch.is_empty() => "failed".into(),
        None => "stopped".into(),
    };
    Ok(s)
}

fn write_meta(dir: &Path, s: &LocalServer) -> Result<()> {
    std::fs::write(dir.join("server.json"), serde_json::to_vec_pretty(s)?)?;
    Ok(())
}

fn push_log(app: &AppHandle, id: &str, line: &str) {
    {
        let mut logs = LOGS.lock().unwrap();
        let buf = logs.entry(id.to_string()).or_default();
        if buf.len() >= LOG_LINES {
            buf.pop_front();
        }
        buf.push_back(line.to_string());
        *TOTAL.lock().unwrap().entry(id.to_string()).or_default() += 1;
    }
    let _ = app.emit("local-server", LineEvent { id, line });
}

fn set_state(app: &AppHandle, id: &str, state: &str) {
    if let Some(p) = PROCS.lock().unwrap().get_mut(id) {
        p.state = state.to_string();
    }
    let _ = app.emit("local-server-state", StateEvent { id, state });
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn slug(name: &str) -> String {
    let s: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let s = s.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    let s: String = s.chars().take(40).collect();
    if s.is_empty() { "server".into() } else { s }
}

/// Numeric-aware version comparison ("1.21.10" > "1.21.9", "26.1" > "1.21").
fn cmp_version(a: &str, b: &str) -> std::cmp::Ordering {
    let parts = |s: &str| s.split(|c: char| !c.is_ascii_alphanumeric()).map(|p| p.parse::<u64>().map_err(|_| p.to_string())).collect::<Vec<_>>();
    let (pa, pb) = (parts(a), parts(b));
    for (x, y) in pa.iter().zip(pb.iter()) {
        let o = match (x, y) {
            (Ok(x), Ok(y)) => x.cmp(y),
            (Ok(_), Err(_)) => std::cmp::Ordering::Greater,
            (Err(_), Ok(_)) => std::cmp::Ordering::Less,
            (Err(x), Err(y)) => x.cmp(y),
        };
        if o != std::cmp::Ordering::Equal {
            return o;
        }
    }
    pa.len().cmp(&pb.len())
}

async fn get_json(http: &reqwest::Client, url: &str) -> Result<Value> {
    Ok(http.get(url).send().await?.error_for_status()?.json().await?)
}

async fn mojang_version(http: &reqwest::Client, mc: &str) -> Result<Value> {
    let m = get_json(http, MOJANG_MANIFEST).await?;
    let url = m["versions"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|v| v["id"] == mc)
        .and_then(|v| v["url"].as_str())
        .ok_or_else(|| AppError::msg(format!("Mojang doesn't list Minecraft {mc}.")))?
        .to_string();
    get_json(http, &url).await
}

// ---------------- Java ----------------

/// The Java major to look for: Temurin publishes 8, 11, 17, 21 and 25 (LTS).
fn wanted_java(major: u32) -> u32 {
    match major {
        0..=8 => 8,
        9..=11 => 11,
        12..=17 => 17,
        18..=21 => 21,
        m => m,
    }
}

fn parse_major(v: &str) -> Option<u32> {
    let v = v.trim().trim_matches('"');
    let mut it = v.split(|c: char| c == '.' || c == '_' || c == '+' || c == '-');
    let first: u32 = it.next()?.parse().ok()?;
    if first == 1 { it.next()?.parse().ok() } else { Some(first) }
}

fn java_exe() -> &'static str {
    if cfg!(windows) { "java.exe" } else { "java" }
}

/// A Java home (or a folder holding one, as archives unpack) → (major, path to the java binary).
fn java_in(dir: &Path, depth: u8) -> Option<(u32, PathBuf)> {
    for home in [dir.to_path_buf(), dir.join("Contents/Home")] {
        let bin = home.join("bin").join(java_exe());
        if bin.is_file() {
            let rel = std::fs::read_to_string(home.join("release")).unwrap_or_default();
            let major = rel.lines().find_map(|l| l.strip_prefix("JAVA_VERSION=")).and_then(parse_major)?;
            return Some((major, bin));
        }
    }
    if depth > 0 {
        for e in std::fs::read_dir(dir).ok()?.flatten() {
            if e.path().is_dir() {
                if let Some(j) = java_in(&e.path(), depth - 1) {
                    return Some(j);
                }
            }
        }
    }
    None
}

fn system_java() -> Option<(u32, PathBuf)> {
    let mut cands = vec![];
    if let Ok(h) = std::env::var("JAVA_HOME") {
        cands.push(PathBuf::from(h).join("bin").join(java_exe()));
    }
    cands.push(PathBuf::from(java_exe()));
    for c in cands {
        let mut cmd = Command::new(&c);
        cmd.arg("-version").stdout(Stdio::null()).stderr(Stdio::piped());
        no_window(&mut cmd);
        let Ok(out) = cmd.output() else { continue };
        let text = String::from_utf8_lossy(&out.stderr);
        let v = text.split('"').nth(1).and_then(parse_major);
        if let Some(v) = v {
            return Some((v, c));
        }
    }
    None
}

/// Finds an installed Java for a server: the same major, or for Java 17+ the closest newer one.
fn find_java(want: u32) -> Option<PathBuf> {
    let mut found: Vec<(u32, PathBuf)> = vec![];
    for root in [data_root().join("java"), prism_root().join("java")] {
        for e in std::fs::read_dir(root).into_iter().flatten().flatten() {
            if let Some(j) = java_in(&e.path(), 2) {
                found.push(j);
            }
        }
    }
    found.extend(system_java());
    if let Some((_, p)) = found.iter().find(|(m, _)| *m == want) {
        return Some(p.clone());
    }
    if want >= 17 {
        return found.into_iter().filter(|(m, _)| *m > want).min_by_key(|(m, _)| *m).map(|(_, p)| p);
    }
    None
}

async fn ensure_java(app: &AppHandle, http: &reqwest::Client, major: u32, log_id: &str) -> Result<PathBuf> {
    let want = wanted_java(major);
    if let Some(j) = tokio::task::spawn_blocking(move || find_java(want)).await.ok().flatten() {
        return Ok(j);
    }
    let os = if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "mac" } else { "linux" };
    let arch = if cfg!(target_arch = "aarch64") { "aarch64" } else { "x64" };
    push_log(app, log_id, &format!("Downloading Java {want} (Eclipse Temurin)…"));
    let url = format!("{ADOPTIUM_API}/{want}/ga/{os}/{arch}/jre/hotspot/normal/eclipse");
    let tmp = data_root().join("java").join(".download");
    let job = format!("java:{want}");
    emit(app, &job, &format!("Java {want}"), 0, None, "starting");
    let archive = download(app, http, &url, &tmp, &format!("java-{want}.archive"), &job).await?;
    let dest = data_root().join("java").join(format!("temurin-{want}"));
    let a2 = archive.clone();
    let d2 = dest.clone();
    tokio::task::spawn_blocking(move || -> Result<()> {
        let _ = std::fs::remove_dir_all(&d2);
        std::fs::create_dir_all(&d2)?;
        let f = std::fs::File::open(&a2)?;
        if a2.to_string_lossy().ends_with(".zip") {
            zip::ZipArchive::new(f)?.extract(&d2)?;
        } else {
            tar::Archive::new(flate2::read::GzDecoder::new(f)).unpack(&d2)?;
        }
        Ok(())
    })
    .await
    .map_err(|e| AppError::msg(e.to_string()))??;
    let _ = std::fs::remove_dir_all(&tmp);
    java_in(&dest, 2)
        .map(|(_, p)| p)
        .ok_or_else(|| AppError::msg(format!("Java {want} downloaded but couldn't be found inside the archive.")))
}

#[cfg(windows)]
fn no_window(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
}
#[cfg(not(windows))]
fn no_window(_: &mut Command) {}

// ---------------- versions ----------------

/// Minecraft versions a server type is available for, newest first. Loader-based types use the
/// normal Minecraft/loader version lists instead.
#[tauri::command]
pub async fn server_versions(state: State<'_, AppState>, kind: String) -> Result<Vec<String>> {
    if !matches!(kind.as_str(), "paper" | "purpur" | "folia" | "velocity" | "bungeecord") {
        return Err(AppError::msg("Use the Minecraft version list for this server type."));
    }
    let mut v = match pn_versions(&state.http, &kind).await {
        Ok(v) if !v.is_empty() => v,
        _ => official_versions(&state.http, &kind).await?,
    };
    v.sort_by(|a, b| cmp_version(b, a));
    v.dedup();
    Ok(v)
}

/// Every version Planet Nation's jar mirror has for a project (it pages at 100).
async fn pn_versions(http: &reqwest::Client, project: &str) -> Result<Vec<String>> {
    let mut out = vec![];
    let mut offset = 0;
    loop {
        let j = get_json(http, &format!("{PN_JARS}/{project}?limit=100&offset={offset}")).await?;
        let page = j["versions"].as_array().cloned().unwrap_or_default();
        // Servers hide -rc/-pre test builds; proxy versions are like 4.3.2-SNAPSHOT or build-2111.
        out.extend(page.iter().filter_map(|x| x["version"].as_str()).filter(|x| is_proxy(project) || !x.contains('-')).map(String::from));
        offset += page.len();
        if page.is_empty() || offset as u64 >= j["total"].as_u64().unwrap_or(0) || offset > 2000 {
            break;
        }
    }
    Ok(out)
}

async fn official_versions(http: &reqwest::Client, kind: &str) -> Result<Vec<String>> {
    Ok(match kind {
        "paper" | "folia" | "velocity" => {
            let j = get_json(http, &format!("{FILL_API}/{kind}")).await?;
            j["versions"]
                .as_object()
                .into_iter()
                .flat_map(|m| m.values())
                .flat_map(|a| a.as_array().into_iter().flatten())
                .filter_map(|x| x.as_str())
                .filter(|x| is_proxy(kind) || !x.contains('-'))
                .map(String::from)
                .collect()
        }
        "bungeecord" => vec!["latest".into()],
        "purpur" => {
            let j = get_json(http, PURPUR_API).await?;
            j["versions"].as_array().into_iter().flatten().filter_map(|x| x.as_str()).map(String::from).collect()
        }
        _ => vec![],
    })
}

/// A jar from Planet Nation's mirror for exactly this version: (download url, build, hash).
async fn pn_jar(http: &reqwest::Client, project: &str, mc: &str) -> Result<Option<(String, Option<String>, Option<String>)>> {
    let j = get_json(http, &format!("{PN_JARS}/{project}?version={}&limit=5", percent_encoding::utf8_percent_encode(mc, percent_encoding::NON_ALPHANUMERIC))).await?;
    Ok(j["versions"].as_array().into_iter().flatten().find(|v| v["version"] == mc).and_then(|v| {
        let url = v["download_url"].as_str()?.to_string();
        let build = v["build"].as_str().map(String::from).or_else(|| v["build"].as_u64().map(|n| n.to_string()));
        Some((url, build, v["sha1"].as_str().map(String::from)))
    }))
}

/// Checks a downloaded jar against the mirror's hash (40 hex = SHA-1, 64 hex = SHA-256).
fn verify_hash(path: &Path, hash: &str) -> Result<()> {
    use sha2::Digest;
    let data = std::fs::read(path)?;
    let got = match hash.len() {
        40 => hex::encode(sha1::Sha1::digest(&data)),
        64 => hex::encode(sha2::Sha256::digest(&data)),
        _ => return Ok(()),
    };
    if !got.eq_ignore_ascii_case(hash) {
        let _ = std::fs::remove_file(path);
        return Err(AppError::msg("The downloaded server jar is damaged (hash mismatch)."));
    }
    Ok(())
}

/// Vanilla/Paper/Purpur: Planet Nation's mirror first; `None` means use the official source.
async fn try_pn_jar(app: &AppHandle, http: &reqwest::Client, s: &mut LocalServer, dir: &Path, job: &str) -> bool {
    let id = s.id.clone();
    let res: Result<bool> = async {
        let Some((url, build, hash)) = pn_jar(http, &s.kind, &s.mc_version).await? else { return Ok(false) };
        push_log(app, &id, &format!("Downloading from Planet Nation: {url}"));
        fetch_to(app, http, &url, dir, "server.jar", job).await?;
        if let Some(h) = hash {
            verify_hash(&dir.join("server.jar"), &h)?;
        }
        if s.kind != "vanilla" {
            s.loader_version = build;
        }
        Ok(true)
    }
    .await;
    match res {
        Ok(true) => true,
        Ok(false) => {
            push_log(app, &id, &format!("Planet Nation doesn't mirror {} {} — using the official source.", s.kind, s.mc_version));
            false
        }
        Err(e) => {
            push_log(app, &id, &format!("Planet Nation download failed ({e}) — using the official source."));
            false
        }
    }
}

// ---------------- install ----------------

#[derive(Deserialize)]
pub struct NewServer {
    pub name: String,
    pub kind: String,
    pub mc_version: String,
    pub loader_version: Option<String>,
    pub memory_mb: u32,
    pub port: u16,
    pub eula: bool,
    pub motd: Option<String>,
    pub gamemode: Option<String>,
    pub difficulty: Option<String>,
    pub max_players: Option<u32>,
    pub online_mode: Option<bool>,
}

/// Runs an installer jar, streaming its output into the server console.
fn run_installer(app: &AppHandle, id: &str, java: &Path, dir: &Path, args: &[String]) -> Result<()> {
    let mut cmd = Command::new(java);
    cmd.current_dir(dir).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    no_window(&mut cmd);
    let mut child = cmd.spawn()?;
    let err = child.stderr.take();
    let (a2, id2) = (app.clone(), id.to_string());
    let t = std::thread::spawn(move || {
        if let Some(e) = err {
            for l in BufReader::new(e).lines().map_while(|l| l.ok()) {
                push_log(&a2, &id2, &l);
            }
        }
    });
    if let Some(o) = child.stdout.take() {
        for l in BufReader::new(o).lines().map_while(|l| l.ok()) {
            push_log(app, id, &l);
        }
    }
    let _ = t.join();
    let st = child.wait()?;
    if !st.success() {
        return Err(AppError::msg(format!("The installer failed (exit code {}). See the server console for details.", st.code().unwrap_or(-1))));
    }
    Ok(())
}

async fn fetch_to(app: &AppHandle, http: &reqwest::Client, url: &str, dir: &Path, file: &str, job: &str) -> Result<()> {
    let p = download(app, http, url, dir, file, job).await?;
    if p != dir.join(file) {
        tokio::fs::rename(&p, dir.join(file)).await?;
    }
    Ok(())
}

/// After a Forge/NeoForge install: new versions start with an argument file, old ones with a jar.
fn find_forge_launch(dir: &Path) -> Option<String> {
    let args = if cfg!(windows) { "win_args.txt" } else { "unix_args.txt" };
    for base in ["libraries/net/minecraftforge/forge", "libraries/net/neoforged/neoforge", "libraries/net/neoforged/forge"] {
        for e in std::fs::read_dir(dir.join(base)).into_iter().flatten().flatten() {
            if e.path().join(args).is_file() {
                let rel = Path::new(base).join(e.file_name()).join(args);
                return Some(format!("args:{}", rel.to_string_lossy().replace('\\', "/")));
            }
        }
    }
    std::fs::read_dir(dir).ok()?.flatten().find_map(|e| {
        let n = e.file_name().to_string_lossy().into_owned();
        (n.ends_with(".jar") && (n.starts_with("forge-") || n.starts_with("neoforge-")) && !n.contains("installer")).then(|| format!("jar:{n}"))
    })
}

async fn install(app: &AppHandle, http: &reqwest::Client, s: &mut LocalServer, dir: &Path) -> Result<()> {
    let id = s.id.clone();
    let job = format!("server:{id}");
    let mc = s.mc_version.clone();
    let lv = s.loader_version.clone().unwrap_or_default();
    push_log(app, &id, &format!("Setting up {} {}…", s.kind, mc));

    // Proxies run on any modern Java; servers need the Java their Minecraft version asks for.
    let version = if is_proxy(&s.kind) { Value::Null } else { mojang_version(http, &mc).await? };
    s.java_major = if is_proxy(&s.kind) { 21 } else { version["javaVersion"]["majorVersion"].as_u64().unwrap_or(8) as u32 };
    let java = ensure_java(app, http, s.java_major, &id).await?;
    push_log(app, &id, &format!("Using Java {} at {}", wanted_java(s.java_major), java.display()));

    let kind = s.kind.clone();
    let mirrored = mirrored(&kind) && try_pn_jar(app, http, s, dir, &job).await;
    match kind.as_str() {
        _ if mirrored => {
            s.launch = "jar:server.jar".into();
        }
        "vanilla" => {
            let url = version["downloads"]["server"]["url"]
                .as_str()
                .ok_or_else(|| AppError::msg(format!("Mojang doesn't offer a server for Minecraft {mc}.")))?;
            fetch_to(app, http, url, dir, "server.jar", &job).await?;
            s.launch = "jar:server.jar".into();
        }
        "paper" | "folia" | "velocity" => {
            let b = get_json(http, &format!("{FILL_API}/{kind}/versions/{mc}/builds/latest")).await?;
            let url = b["downloads"]["server:default"]["url"]
                .as_str()
                .ok_or_else(|| AppError::msg(format!("PaperMC has no {kind} build for {mc}.")))?;
            s.loader_version = b["id"].as_u64().map(|n| n.to_string());
            fetch_to(app, http, url, dir, "server.jar", &job).await?;
            s.launch = "jar:server.jar".into();
        }
        "bungeecord" => {
            fetch_to(app, http, BUNGEE_CI, dir, "server.jar", &job).await?;
            s.launch = "jar:server.jar".into();
        }
        "purpur" => {
            let b = get_json(http, &format!("{PURPUR_API}/{mc}/latest")).await?;
            s.loader_version = b["build"].as_str().map(String::from);
            fetch_to(app, http, &format!("{PURPUR_API}/{mc}/latest/download"), dir, "server.jar", &job).await?;
            s.launch = "jar:server.jar".into();
        }
        "fabric" => {
            let inst = get_json(http, &format!("{FABRIC_META}/versions/installer")).await?;
            let iv = inst
                .as_array()
                .and_then(|a| a.iter().find(|x| x["stable"] == true).or(a.first()))
                .and_then(|x| x["version"].as_str())
                .ok_or_else(|| AppError::msg("Couldn't read Fabric's installer list."))?
                .to_string();
            let url = format!("{FABRIC_META}/versions/loader/{mc}/{lv}/{iv}/server/jar");
            fetch_to(app, http, &url, dir, "fabric-server-launch.jar", &job).await?;
            s.launch = "jar:fabric-server-launch.jar".into();
        }
        "quilt" => {
            let inst = get_json(http, &format!("{QUILT_META}/versions/installer")).await?;
            let url = inst[0]["url"].as_str().ok_or_else(|| AppError::msg("Couldn't read Quilt's installer list."))?.to_string();
            fetch_to(app, http, &url, dir, "quilt-installer.jar", &job).await?;
            emit(app, &job, &s.name, 0, None, "installing");
            let args: Vec<String> = vec![
                "-jar".into(),
                "quilt-installer.jar".into(),
                "install".into(),
                "server".into(),
                mc.clone(),
                lv.clone(),
                "--download-server".into(),
                format!("--install-dir={}", dir.display()),
            ];
            let (a, i, j, d) = (app.clone(), id.clone(), java.clone(), dir.to_path_buf());
            tokio::task::spawn_blocking(move || run_installer(&a, &i, &j, &d, &args)).await.map_err(|e| AppError::msg(e.to_string()))??;
            let _ = std::fs::remove_file(dir.join("quilt-installer.jar"));
            s.launch = "jar:quilt-server-launch.jar".into();
        }
        "forge" | "neoforge" => {
            let url = if s.kind == "forge" {
                // Old Forge versions carry a suffix (1.7.10-10.13.4.1614-1.7.10): look it up in Forge's Maven.
                let meta = http.get(format!("{FORGE_MAVEN}/maven-metadata.xml")).send().await?.error_for_status()?.text().await?;
                let want = format!("{mc}-{lv}");
                let full = meta
                    .split("<version>")
                    .skip(1)
                    .filter_map(|x| x.split("</version>").next())
                    .find(|v| *v == want || v.starts_with(&format!("{want}-")))
                    .ok_or_else(|| AppError::msg(format!("Forge {lv} for {mc} isn't on Forge's Maven.")))?
                    .to_string();
                format!("{FORGE_MAVEN}/{full}/forge-{full}-installer.jar")
            } else if mc == "1.20.1" {
                format!("{NEOFORGE_MAVEN}/forge/1.20.1-{lv}/forge-1.20.1-{lv}-installer.jar")
            } else {
                format!("{NEOFORGE_MAVEN}/neoforge/{lv}/neoforge-{lv}-installer.jar")
            };
            fetch_to(app, http, &url, dir, "installer.jar", &job).await?;
            emit(app, &job, &s.name, 0, None, "installing");
            let args: Vec<String> = vec!["-jar".into(), "installer.jar".into(), "--installServer".into()];
            let (a, i, j, d) = (app.clone(), id.clone(), java.clone(), dir.to_path_buf());
            tokio::task::spawn_blocking(move || run_installer(&a, &i, &j, &d, &args)).await.map_err(|e| AppError::msg(e.to_string()))??;
            for f in ["installer.jar", "installer.jar.log", "run.sh", "run.bat"] {
                let _ = std::fs::remove_file(dir.join(f));
            }
            s.launch = find_forge_launch(dir).ok_or_else(|| AppError::msg("The installer finished but no server was found."))?;
        }
        k => return Err(AppError::msg(format!("Unknown server type {k}."))),
    }
    emit(app, &job, &s.name, 1, Some(1), "done");
    Ok(())
}

fn write_properties(dir: &Path, spec: &NewServer) -> Result<()> {
    let p = dir.join("server.properties");
    if p.exists() {
        return Ok(());
    }
    let clean = |s: &str| s.replace(['\n', '\r'], " ");
    let mut out = String::from("#Minecraft server properties (created by PN Launcher)\n");
    out += &format!("server-port={}\n", spec.port);
    out += &format!("motd={}\n", clean(spec.motd.as_deref().unwrap_or("A Minecraft server")));
    out += &format!("max-players={}\n", spec.max_players.unwrap_or(10));
    out += &format!("online-mode={}\n", spec.online_mode.unwrap_or(true));
    out += &format!("gamemode={}\n", clean(spec.gamemode.as_deref().unwrap_or("survival")));
    out += &format!("difficulty={}\n", clean(spec.difficulty.as_deref().unwrap_or("easy")));
    std::fs::write(p, out)?;
    Ok(())
}

#[tauri::command]
pub async fn create_local_server(app: AppHandle, state: State<'_, AppState>, spec: NewServer) -> Result<LocalServer> {
    if !spec.eula {
        return Err(AppError::msg("You need to accept the Minecraft EULA to run a server."));
    }
    if !KINDS.contains(&spec.kind.as_str()) {
        return Err(AppError::msg("Unknown server type."));
    }
    if matches!(spec.kind.as_str(), "fabric" | "quilt" | "forge" | "neoforge") && spec.loader_version.as_deref().unwrap_or("").is_empty() {
        return Err(AppError::msg("Choose a loader version."));
    }
    let name = spec.name.trim();
    if name.is_empty() {
        return Err(AppError::msg("Give the server a name."));
    }
    let base = slug(name);
    let root = servers_dir();
    std::fs::create_dir_all(&root)?;
    let mut id = base.clone();
    let mut n = 2;
    while root.join(&id).exists() {
        id = format!("{base}-{n}");
        n += 1;
    }
    let dir = root.join(&id);
    std::fs::create_dir_all(&dir)?;
    let s = LocalServer {
        id: id.clone(),
        name: name.chars().take(100).collect(),
        kind: spec.kind.clone(),
        mc_version: spec.mc_version.clone(),
        loader_version: spec.loader_version.clone().filter(|v| !v.is_empty()),
        memory_mb: spec.memory_mb.clamp(512, 65536),
        port: spec.port,
        java_major: 0,
        created: now_ms(),
        launch: String::new(),
        path: String::new(),
        state: "installing".into(),
    };
    std::fs::write(dir.join("eula.txt"), "# Accepted in PN Launcher (https://aka.ms/MinecraftEULA)\neula=true\n")?;
    if is_proxy(&spec.kind) {
        if spec.kind == "bungeecord" {
            set_bungee_port(&dir, spec.port)?;
        }
    } else {
        write_properties(&dir, &spec)?;
    }
    write_meta(&dir, &s)?;
    setup_in_background(app, state.http.clone(), id);
    read_meta(&dir)
}

/// Downloads and installs the server software in the background; progress goes to the server console.
fn setup_in_background(app: AppHandle, http: reqwest::Client, id: String) {
    LOGS.lock().unwrap().remove(&id);
    INSTALLING.lock().unwrap().insert(id.clone());
    let _ = app.emit("local-server-state", StateEvent { id: &id, state: "installing" });
    tauri::async_runtime::spawn(async move {
        let dir = servers_dir().join(&id);
        let res = async {
            let mut s = read_meta(&dir)?;
            s.launch.clear();
            write_meta(&dir, &s)?;
            install(&app, &http, &mut s, &dir).await?;
            write_meta(&dir, &s)
        }
        .await;
        INSTALLING.lock().unwrap().remove(&id);
        match res {
            Ok(()) => {
                push_log(&app, &id, "Server ready. Press Start to run it.");
                let _ = app.emit("local-server-state", StateEvent { id: &id, state: "stopped" });
            }
            Err(e) => {
                emit(&app, &format!("server:{id}"), &id, 0, None, "error");
                push_log(&app, &id, &format!("Setup failed: {e}"));
                let _ = app.emit("local-server-state", StateEvent { id: &id, state: "failed" });
            }
        }
    });
}

/// Downloads the server software again (after a failed setup, or to repair a server).
#[tauri::command]
pub async fn reinstall_local_server(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<()> {
    server_dir(&id)?;
    if PROCS.lock().unwrap().contains_key(&id) || INSTALLING.lock().unwrap().contains(&id) {
        return Err(AppError::msg("Stop the server first."));
    }
    setup_in_background(app, state.http.clone(), id);
    Ok(())
}

// ---------------- list / edit / delete ----------------

#[tauri::command]
pub async fn list_local_servers() -> Result<Vec<LocalServer>> {
    let mut out: Vec<LocalServer> = std::fs::read_dir(servers_dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| read_meta(&e.path()).ok())
        .collect();
    out.sort_by_key(|s| std::cmp::Reverse(s.created));
    Ok(out)
}

#[tauri::command]
pub async fn update_local_server(id: String, name: String, memory_mb: u32, port: Option<u16>) -> Result<LocalServer> {
    let dir = server_dir(&id)?;
    let mut s = read_meta(&dir)?;
    if !name.trim().is_empty() {
        s.name = name.trim().chars().take(100).collect();
    }
    s.memory_mb = memory_mb.clamp(512, 65536);
    if let Some(p) = port.filter(|p| *p > 0 && *p != s.port) {
        s.port = p;
        if s.kind == "bungeecord" {
            set_bungee_port(&dir, p)?;
        } else if !is_proxy(&s.kind) {
            let text = std::fs::read_to_string(dir.join("server.properties")).unwrap_or_default();
            std::fs::write(dir.join("server.properties"), set_property(&text, "server-port", &p.to_string()))?;
        }
    }
    write_meta(&dir, &s)?;
    read_meta(&dir)
}

/// BungeeCord reads its port from config.yml (`listeners: - host: 0.0.0.0:<port>`). It fills in
/// every setting that's missing, so a fresh file only needs the listener.
fn set_bungee_port(dir: &Path, port: u16) -> Result<()> {
    let p = dir.join("config.yml");
    match std::fs::read_to_string(&p) {
        Ok(text) => {
            let re = regex::Regex::new(r"(?m)^(\s*-?\s*host:\s*['\x22]?)([^:'\x22\s]*):\d+").unwrap();
            let text = re.replace_all(&text, |c: &regex::Captures| format!("{}{}:{port}", &c[1], &c[2])).into_owned();
            let qp = regex::Regex::new(r"(?m)^(\s*-?\s*query_port:\s*)\d+").unwrap();
            std::fs::write(&p, qp.replace_all(&text, |c: &regex::Captures| format!("{}{port}", &c[1])).as_ref())?;
        }
        Err(_) => std::fs::write(&p, format!("listeners:\n- host: 0.0.0.0:{port}\n  query_port: {port}\n"))?,
    }
    Ok(())
}

#[tauri::command]
pub async fn delete_local_server(id: String) -> Result<()> {
    let dir = server_dir(&id)?;
    if PROCS.lock().unwrap().contains_key(&id) || INSTALLING.lock().unwrap().contains(&id) {
        return Err(AppError::msg("Stop the server first."));
    }
    LOGS.lock().unwrap().remove(&id);
    std::fs::remove_dir_all(dir)?;
    let _ = std::fs::remove_dir_all(backups_dir(&id));
    Ok(())
}

#[tauri::command]
pub async fn open_local_server_folder(id: String, sub: String) -> Result<()> {
    let allowed = ["", "mods", "plugins", "world", "config", "logs", "datapacks", "backups"];
    if !allowed.contains(&sub.as_str()) {
        return Err(AppError::msg("Unknown folder."));
    }
    let dir = server_dir(&id)?;
    let p = match sub.as_str() {
        "datapacks" => dir.join("world").join("datapacks"),
        "backups" => backups_dir(&id),
        _ => dir.join(&sub),
    };
    std::fs::create_dir_all(&p)?;
    tauri_plugin_opener::open_path(p, None::<&str>).map_err(|e| AppError::msg(e.to_string()))
}

/// server.properties as raw text (`None` until it exists). Parsing and editing happen in the
/// UI so the same editor works for servers on this PC and on the panel.
#[tauri::command]
pub async fn get_server_properties(id: String) -> Result<Option<String>> {
    match std::fs::read_to_string(server_dir(&id)?.join("server.properties")) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Sets one key in properties text, keeping every other line as it is.
pub(crate) fn set_property(text: &str, key: &str, value: &str) -> String {
    let mut out = String::new();
    let mut found = false;
    for l in text.lines() {
        let is_key = !l.trim_start().starts_with('#') && l.split_once('=').is_some_and(|(k, _)| k.trim() == key);
        if is_key && !found {
            out += &format!("{key}={value}\n");
            found = true;
        } else if !is_key {
            out += l;
            out.push('\n');
        }
    }
    if !found {
        out += &format!("{key}={value}\n");
    }
    out
}

/// Writes server.properties and keeps the launcher's port in sync with `server-port`.
#[tauri::command]
pub async fn save_server_properties(id: String, text: String) -> Result<()> {
    if text.len() > 256 * 1024 {
        return Err(AppError::msg("server.properties is too big."));
    }
    let dir = server_dir(&id)?;
    std::fs::write(dir.join("server.properties"), &text)?;
    let port = text
        .lines()
        .filter_map(|l| l.split_once('='))
        .find(|(k, _)| k.trim() == "server-port")
        .and_then(|(_, v)| v.trim().parse::<u16>().ok());
    if let Some(port) = port {
        let mut s = read_meta(&dir)?;
        if s.port != port {
            s.port = port;
            write_meta(&dir, &s)?;
        }
    }
    Ok(())
}

/// Client-only mods crash a server: Fabric/Quilt `environment: client`, NeoForge `clientSideOnly`.
fn client_only(jar: &Path) -> bool {
    let Ok(f) = std::fs::File::open(jar) else { return false };
    let Ok(mut z) = zip::ZipArchive::new(f) else { return false };
    let mut read = |name: &str| -> Option<String> {
        let mut e = z.by_name(name).ok()?;
        let mut s = String::new();
        e.read_to_string(&mut s).ok()?;
        Some(s)
    };
    if let Some(j) = read("fabric.mod.json") {
        let j = j.replace(['\n', '\r'], " ");
        if let Ok(v) = serde_json::from_str::<Value>(&j) {
            return v["environment"] == "client";
        }
    }
    if let Some(j) = read("quilt.mod.json") {
        if let Ok(v) = serde_json::from_str::<Value>(&j) {
            return v["minecraft"]["environment"] == "client";
        }
    }
    for t in ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] {
        if let Some(s) = read(t) {
            return s.lines().any(|l| {
                let l = l.replace(' ', "");
                l.starts_with("clientSideOnly=true") || l.starts_with("displayTest=\"IGNORE_ALL_VERSION\"")
            });
        }
    }
    false
}

#[derive(Serialize)]
pub struct CopyResult {
    copied: Vec<String>,
    skipped: Vec<String>,
}

/// Copies an instance's enabled mods into the server, leaving out client-only mods.
#[tauri::command]
pub async fn copy_mods_to_server(id: String, instance: String) -> Result<CopyResult> {
    let dir = server_dir(&id)?;
    let src = crate::prism::game_dir(&crate::prism::instance_dir(&instance)?).join("mods");
    let dest = dir.join("mods");
    std::fs::create_dir_all(&dest)?;
    let mut res = CopyResult { copied: vec![], skipped: vec![] };
    for e in std::fs::read_dir(&src).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if !n.ends_with(".jar") || !e.path().is_file() {
            continue;
        }
        if client_only(&e.path()) {
            res.skipped.push(n);
        } else {
            std::fs::copy(e.path(), dest.join(&n))?;
            res.copied.push(n);
        }
    }
    Ok(res)
}

// ---------------- run ----------------

#[tauri::command]
pub async fn start_local_server(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<()> {
    let dir = server_dir(&id)?;
    let s = read_meta(&dir)?;
    if PROCS.lock().unwrap().contains_key(&id) {
        return Err(AppError::msg("The server is already running."));
    }
    if INSTALLING.lock().unwrap().contains(&id) {
        return Err(AppError::msg("The server is still being set up."));
    }
    if std::net::TcpListener::bind(("0.0.0.0", s.port)).is_err() {
        return Err(AppError::msg(format!("Port {} is already in use. Stop whatever uses it, or change the port in Settings.", s.port)));
    }
    LOGS.lock().unwrap().remove(&id);
    crate::serverplayers::clear(&app, &id);
    let java = ensure_java(&app, &state.http, s.java_major.max(8), &id).await?;
    let mem = s.memory_mb.max(512);
    let mut args = vec![format!("-Xms{}M", mem.min(1024)), format!("-Xmx{mem}M")];
    if let Some(f) = s.launch.strip_prefix("args:") {
        args.push(format!("@{f}"));
    } else if let Some(f) = s.launch.strip_prefix("jar:") {
        args.push("-jar".into());
        args.push(f.into());
    } else {
        return Err(AppError::msg("This server wasn't set up completely. Delete it and create it again."));
    }
    match s.kind.as_str() {
        // Velocity: the command-line port overrides velocity.toml, so it's right even on first start.
        "velocity" => args.extend(["--port".to_string(), s.port.to_string()]),
        "bungeecord" => set_bungee_port(&dir, s.port)?,
        _ => args.push("nogui".into()),
    }
    let stop_cmd = if is_proxy(&s.kind) { "end" } else { "stop" };
    let kind = s.kind.clone();

    let mut cmd = Command::new(&java);
    cmd.current_dir(&dir).args(&args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    no_window(&mut cmd);
    let mut child = cmd.spawn()?;
    let pid = child.id();
    let stdin = child.stdin.take().ok_or_else(|| AppError::msg("Couldn't attach to the server."))?;
    let (out, err) = (child.stdout.take(), child.stderr.take());
    PROCS.lock().unwrap().insert(id.clone(), Proc { pid, stdin, state: "starting".into(), started: Instant::now(), stop_cmd });
    set_state(&app, &id, "starting");
    push_log(&app, &id, &format!("Starting {} with {} MB of memory…", s.name, mem));

    let reader = |app: AppHandle, id: String, r: Box<dyn Read + Send>, watch: bool| {
        let kind = kind.clone();
        std::thread::spawn(move || {
            let mut r = BufReader::new(r);
            let mut buf = Vec::new();
            while r.read_until(b'\n', &mut buf).map(|n| n > 0).unwrap_or(false) {
                let line = String::from_utf8_lossy(&buf).trim_end_matches(['\r', '\n']).to_string();
                buf.clear();
                if watch && is_ready(&kind, &line) {
                    set_state(&app, &id, "running");
                }
                push_log(&app, &id, &line);
                if watch {
                    crate::serverplayers::track(&app, &id, &line);
                }
            }
        })
    };
    if let Some(o) = out {
        reader(app.clone(), id.clone(), Box::new(o), true);
    }
    if let Some(e) = err {
        reader(app.clone(), id.clone(), Box::new(e), false);
    }
    std::thread::spawn(move || {
        let code = child.wait().ok().and_then(|s| s.code());
        PROCS.lock().unwrap().remove(&id);
        crate::serverplayers::clear(&app, &id);
        push_log(&app, &id, &match code {
            Some(0) => "Server stopped.".to_string(),
            Some(c) => format!("Server stopped (exit code {c})."),
            None => "Server stopped.".to_string(),
        });
        let _ = app.emit("local-server-state", StateEvent { id: &id, state: "stopped" });
    });
    Ok(())
}

/// The console line that means the server accepts players.
fn is_ready(kind: &str, line: &str) -> bool {
    match kind {
        "velocity" => line.contains("Done ("),
        "bungeecord" => line.contains("Listening on /"),
        _ => line.contains("Done (") && line.contains("help"),
    }
}

fn stop_cmd(id: &str) -> &'static str {
    PROCS.lock().unwrap().get(id).map(|p| p.stop_cmd).unwrap_or("stop")
}

pub(crate) fn write_stdin(id: &str, command: &str) -> Result<()> {
    let mut procs = PROCS.lock().unwrap();
    let p = procs.get_mut(id).ok_or_else(|| AppError::msg("The server isn't running."))?;
    p.stdin.write_all(format!("{}\n", command.replace(['\n', '\r'], " ")).as_bytes())?;
    p.stdin.flush()?;
    Ok(())
}

#[tauri::command]
pub async fn local_server_command(app: AppHandle, id: String, command: String) -> Result<()> {
    let c = command.trim().trim_start_matches('/');
    if c.is_empty() {
        return Ok(());
    }
    push_log(&app, &id, &format!("> {c}"));
    write_stdin(&id, c)
}

fn force_kill(pid: u32) {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
    let pid = Pid::from_u32(pid);
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, ProcessRefreshKind::nothing());
    if let Some(p) = sys.process(pid) {
        p.kill();
    }
}

/// Stops the server cleanly (saves the world); kills it if it hasn't stopped within 45 seconds.
#[tauri::command]
pub async fn stop_local_server(app: AppHandle, id: String, force: bool) -> Result<()> {
    let pid = PROCS.lock().unwrap().get(&id).map(|p| p.pid).ok_or_else(|| AppError::msg("The server isn't running."))?;
    if force {
        force_kill(pid);
        return Ok(());
    }
    write_stdin(&id, stop_cmd(&id))?;
    set_state(&app, &id, "stopping");
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(45));
        if PROCS.lock().unwrap().get(&id).is_some_and(|p| p.pid == pid) {
            force_kill(pid);
        }
    });
    Ok(())
}

/// Recent console lines (the launcher keeps the last 1500 while it runs; otherwise logs/latest.log).
#[tauri::command]
pub async fn local_server_log(id: String) -> Result<Vec<String>> {
    if let Some(b) = LOGS.lock().unwrap().get(&id) {
        return Ok(b.iter().cloned().collect());
    }
    let dir = server_dir(&id)?;
    let text = std::fs::read(dir.join("logs/latest.log")).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let lines: Vec<String> = text.lines().map(String::from).collect();
    Ok(lines[lines.len().saturating_sub(500)..].to_vec())
}

#[derive(Serialize)]
pub struct ServerStats {
    state: String,
    memory: u64,
    cpu: f32,
    uptime: u64,
}

#[tauri::command]
pub async fn local_server_stats() -> Result<HashMap<String, ServerStats>> {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate};
    let procs: Vec<(String, u32, String, u64)> = PROCS
        .lock()
        .unwrap()
        .iter()
        .map(|(k, p)| (k.clone(), p.pid, p.state.clone(), p.started.elapsed().as_secs()))
        .collect();
    let pids: Vec<Pid> = procs.iter().map(|p| Pid::from_u32(p.1)).collect();
    let mut sys = SYS.lock().unwrap();
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&pids), true, ProcessRefreshKind::nothing().with_memory().with_cpu());
    let cpus = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f32;
    Ok(procs
        .into_iter()
        .map(|(id, pid, state, uptime)| {
            let p = sys.process(Pid::from_u32(pid));
            let stats = ServerStats {
                state,
                memory: p.map(|p| p.memory()).unwrap_or(0),
                cpu: p.map(|p| p.cpu_usage() / cpus).unwrap_or(0.0),
                uptime,
            };
            (id, stats)
        })
        .collect())
}

/// This computer's address on the local network, for friends on the same Wi-Fi/LAN.
/// (Connecting a UDP socket only picks a route; nothing is sent.)
#[tauri::command]
pub async fn lan_address() -> Result<Option<String>> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0")?;
    if s.connect("192.0.2.1:9").is_err() {
        return Ok(None);
    }
    Ok(s.local_addr().ok().map(|a| a.ip().to_string()).filter(|ip| ip != "0.0.0.0"))
}

/// When the launcher quits: ask every running server to save and stop, then kill stragglers.
/// A server is running, being set up or being backed up.
pub fn any_busy() -> bool {
    !PROCS.lock().unwrap().is_empty() || !INSTALLING.lock().unwrap().is_empty() || !BACKING_UP.lock().unwrap().is_empty()
}

pub fn stop_all_blocking() {
    let ids: Vec<String> = PROCS.lock().unwrap().keys().cloned().collect();
    if ids.is_empty() {
        return;
    }
    for id in &ids {
        let _ = write_stdin(id, stop_cmd(id));
    }
    let until = Instant::now() + Duration::from_secs(25);
    while Instant::now() < until && !PROCS.lock().unwrap().is_empty() {
        std::thread::sleep(Duration::from_millis(200));
    }
    for p in PROCS.lock().unwrap().values() {
        force_kill(p.pid);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_majors() {
        assert_eq!(parse_major("1.8.0_402"), Some(8));
        assert_eq!(parse_major("\"25.0.5.1\""), Some(25));
        assert_eq!(parse_major("17"), Some(17));
        assert_eq!(wanted_java(16), 17);
        assert_eq!(wanted_java(25), 25);
    }

    /// Live check of Planet Nation's jar mirror: `cargo test -- --ignored pn_jar_mirror`.
    #[tokio::test]
    #[ignore]
    async fn pn_jar_mirror() {
        let http = reqwest::Client::builder().user_agent("PNLauncher-test").build().unwrap();
        for p in ["paper", "purpur"] {
            let v = pn_versions(&http, p).await.unwrap();
            assert!(v.len() > 20 && v.iter().all(|x| !x.contains('-')), "{p}: {v:?}");
        }
        assert!(pn_jar(&http, "vanilla", "1.0").await.unwrap().is_none());
        let dir = std::env::temp_dir().join("pn-jar-test");
        let _ = std::fs::create_dir_all(&dir);
        for (p, mc) in [("vanilla", "1.21.4"), ("paper", "1.21.4")] {
            let (url, build, hash) = pn_jar(&http, p, mc).await.unwrap().expect("mirrored");
            let bytes = http.get(&url).send().await.unwrap().bytes().await.unwrap();
            let f = dir.join(format!("{p}.jar"));
            std::fs::write(&f, &bytes).unwrap();
            verify_hash(&f, &hash.clone().unwrap()).unwrap();
            println!("{p} {mc}: build {build:?}, {} bytes, hash ok ({} hex)", bytes.len(), hash.unwrap().len());
            std::fs::write(&f, b"tampered").unwrap();
            let h = pn_jar(&http, p, mc).await.unwrap().unwrap().2.unwrap();
            assert!(verify_hash(&f, &h).is_err());
        }
        for (p, want) in [("folia", "26.3"), ("velocity", "4.3.1"), ("bungeecord", "build-2111")] {
            let v = pn_versions(&http, p).await.unwrap();
            assert!(v.iter().any(|x| x == want), "{p}: {v:?}");
            let (url, build, hash) = pn_jar(&http, p, want).await.unwrap().expect("mirrored");
            let bytes = http.get(&url).send().await.unwrap().bytes().await.unwrap();
            assert!(bytes.starts_with(b"PK"), "{p} is not a jar");
            let f = dir.join(format!("{p}.jar"));
            std::fs::write(&f, &bytes).unwrap();
            // The mirror sometimes lists a newer build than the file it serves; install falls back then.
            if let Some(h) = hash.filter(|h| !h.is_empty()) {
                if verify_hash(&f, &h).is_err() {
                    println!("{p} {want}: mirror file doesn't match its hash (install would use the official source)");
                }
            }
            println!("{p} {want}: build {build:?}, {} bytes", bytes.len());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn property_set() {
        assert_eq!(set_property("#c\nmotd=a\nserver-port=1\n", "server-port", "2"), "#c\nmotd=a\nserver-port=2\n");
        assert_eq!(set_property("motd=a", "server-port", "2"), "motd=a\nserver-port=2\n");
    }

    #[test]
    fn bungee_port() {
        let dir = std::env::temp_dir().join(format!("pn-bungee-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        set_bungee_port(&dir, 25600).unwrap();
        assert!(std::fs::read_to_string(dir.join("config.yml")).unwrap().contains("host: 0.0.0.0:25600"));
        std::fs::write(dir.join("config.yml"), "servers:\n  lobby:\n    address: localhost:25565\nlisteners:\n- query_port: 25577\n  motd: '&1Hi'\n  host: 0.0.0.0:25577\n").unwrap();
        set_bungee_port(&dir, 25601).unwrap();
        let t = std::fs::read_to_string(dir.join("config.yml")).unwrap();
        assert!(t.contains("host: 0.0.0.0:25601") && t.contains("query_port: 25601") && t.contains("address: localhost:25565"), "{t}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ready_lines() {
        assert!(is_ready("paper", "[Server thread/INFO]: Done (4.2s)! For help, type \"help\""));
        assert!(is_ready("velocity", "[INFO]: Done (1.31s)!"));
        assert!(is_ready("bungeecord", "INFO: Listening on /0.0.0.0:25577"));
        assert!(!is_ready("paper", "[INFO]: Done (1.31s)!"));
    }

    #[test]
    fn versions_sort() {
        let mut p = vec!["4.3.1", "4.3.2-SNAPSHOT", "3.5.0"];
        p.sort_by(|a, b| cmp_version(b, a));
        assert_eq!(p, ["4.3.2-SNAPSHOT", "4.3.1", "3.5.0"]);
        let mut b = vec!["build-2109", "build-2111", "build-2110"];
        b.sort_by(|a, c| cmp_version(c, a));
        assert_eq!(b, ["build-2111", "build-2110", "build-2109"]);
        let mut v = vec!["1.21.9", "1.21.10", "26.1", "1.8.8", "1.21"];
        v.sort_by(|a, b| cmp_version(b, a));
        assert_eq!(v, ["26.1", "1.21.10", "1.21.9", "1.21", "1.8.8"]);
    }
}

// ---------------- proxy config (velocity.toml / config.yml) ----------------

fn proxy_config(dir: &Path) -> Result<PathBuf> {
    let s = read_meta(dir)?;
    match s.kind.as_str() {
        "velocity" => Ok(dir.join("velocity.toml")),
        "bungeecord" => Ok(dir.join("config.yml")),
        _ => Err(AppError::msg("Only proxies have this config file.")),
    }
}

/// The proxy's main config file as text (`None` until the proxy has started once).
#[tauri::command]
pub async fn get_proxy_config(id: String) -> Result<Option<String>> {
    let p = proxy_config(&server_dir(&id)?)?;
    Ok(std::fs::read_to_string(p).ok())
}

#[tauri::command]
pub async fn save_proxy_config(id: String, text: String) -> Result<()> {
    if text.len() > 512 * 1024 {
        return Err(AppError::msg("That config is too big."));
    }
    let p = proxy_config(&server_dir(&id)?)?;
    std::fs::write(p, text)?;
    Ok(())
}

// ---------------- plugins (Paper / Purpur) ----------------

#[derive(Serialize)]
pub struct PluginFile {
    file: String,
    size: u64,
    enabled: bool,
}

fn plugin_name(file: &str) -> Result<&str> {
    if file.is_empty() || file.contains(['/', '\\']) || file.starts_with('.') {
        return Err(AppError::msg("Invalid file."));
    }
    Ok(file)
}

/// Downloads a plugin jar into the server's `plugins/` folder.
#[tauri::command]
pub async fn install_server_plugin(app: AppHandle, state: State<'_, AppState>, id: String, url: String, filename: String) -> Result<String> {
    let dir = server_dir(&id)?.join("plugins");
    let mut name = crate::content::sanitize_filename(&filename);
    if !name.to_ascii_lowercase().ends_with(".jar") {
        name.push_str(".jar");
    }
    let job = format!("plugin:{id}:{name}");
    emit(&app, &job, &name, 0, None, "starting");
    let p = match download(&app, &state.http, &url, &dir, &name, &job).await {
        Ok(p) => p,
        Err(e) => {
            emit(&app, &job, &name, 0, None, "error");
            return Err(e);
        }
    };
    if p != dir.join(&name) {
        tokio::fs::rename(&p, dir.join(&name)).await?;
    }
    Ok(name)
}

#[tauri::command]
pub async fn list_server_plugins(id: String) -> Result<Vec<PluginFile>> {
    let dir = server_dir(&id)?.join("plugins");
    let mut out: Vec<PluginFile> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_file())
        .filter_map(|e| {
            let file = e.file_name().to_string_lossy().into_owned();
            let enabled = file.ends_with(".jar");
            (enabled || file.ends_with(".jar.disabled")).then(|| PluginFile { size: e.metadata().map(|m| m.len()).unwrap_or(0), file, enabled })
        })
        .collect();
    out.sort_by_key(|p| p.file.to_lowercase());
    Ok(out)
}

#[tauri::command]
pub async fn remove_server_plugin(id: String, file: String) -> Result<()> {
    let p = server_dir(&id)?.join("plugins").join(plugin_name(&file)?);
    std::fs::remove_file(p)?;
    Ok(())
}

/// Enables/disables a plugin by renaming `x.jar` ⇄ `x.jar.disabled` (takes effect on restart).
#[tauri::command]
pub async fn toggle_server_plugin(id: String, file: String, enabled: bool) -> Result<String> {
    let dir = server_dir(&id)?.join("plugins");
    let file = plugin_name(&file)?;
    let base = file.trim_end_matches(".disabled");
    let new = if enabled { base.to_string() } else { format!("{base}.disabled") };
    if new != file {
        std::fs::rename(dir.join(file), dir.join(&new))?;
    }
    Ok(new)
}

// ---------------- server icon ----------------

/// Checks that bytes are a 64×64 PNG, the only icon Minecraft shows in the server list.
pub(crate) fn check_server_icon(png: &[u8]) -> Result<()> {
    const SIG: &[u8] = b"\x89PNG\r\n\x1a\n";
    if png.len() > 512 * 1024 || png.len() < 24 || &png[..8] != SIG || &png[12..16] != b"IHDR" {
        return Err(AppError::msg("The server icon must be a PNG image."));
    }
    let w = u32::from_be_bytes(png[16..20].try_into().unwrap());
    let h = u32::from_be_bytes(png[20..24].try_into().unwrap());
    if (w, h) != (64, 64) {
        return Err(AppError::msg("The server icon must be 64×64 pixels."));
    }
    Ok(())
}

fn b64() -> base64::engine::GeneralPurpose {
    base64::engine::general_purpose::STANDARD
}

/// `server-icon.png` as base64, or `None` if the server has no icon.
#[tauri::command]
pub async fn get_server_icon(id: String) -> Result<Option<String>> {
    use base64::Engine;
    match std::fs::read(server_dir(&id)?.join("server-icon.png")) {
        Ok(b) => Ok(Some(b64().encode(b))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Saves a 64×64 PNG (base64, already resized by the UI) as `server-icon.png`, or removes it when `png` is null.
#[tauri::command]
pub async fn set_server_icon(id: String, png: Option<String>) -> Result<()> {
    use base64::Engine;
    let p = server_dir(&id)?.join("server-icon.png");
    match png {
        None => match std::fs::remove_file(p) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        },
        Some(b) => {
            let bytes = b64().decode(b.trim()).map_err(|_| AppError::msg("That isn't a valid image."))?;
            check_server_icon(&bytes)?;
            std::fs::write(p, bytes)?;
            Ok(())
        }
    }
}

// ---------------- backups ----------------

/// Backups live next to (not inside) the server folder so a backup never contains older backups.
fn backups_dir(id: &str) -> PathBuf {
    data_root().join("server-backups").join(id)
}

static BACKING_UP: LazyLock<Mutex<std::collections::HashSet<String>>> = LazyLock::new(Default::default);

#[derive(Serialize)]
pub struct ServerBackup {
    file: String,
    size: u64,
    created: u64,
}

fn backup_name(file: &str) -> Result<&str> {
    let ok = file.starts_with("backup-") && file.ends_with(".zip") && !file.contains(['/', '\\']) && !file.contains("..");
    if ok { Ok(file) } else { Err(AppError::msg("Invalid backup.")) }
}

/// Top-level files and folders a backup leaves out: the server software (downloaded again on
/// "Re-download server"), libraries, caches and logs. Worlds, configs, plugins and mods are kept.
fn skip_in_backup(top: &str, is_dir: bool) -> bool {
    const DIRS: &[&str] = &["libraries", "versions", "cache", "logs", "crash-reports", ".fabric", ".quilt", "bundler", "debug"];
    const FILES: &[&str] = &["server.json", "installer.log"];
    if is_dir { DIRS.contains(&top) } else { FILES.contains(&top) || top.ends_with(".jar") || top.ends_with(".log") }
}

fn zip_server(dir: &Path, out: &Path) -> Result<()> {
    use zip::write::SimpleFileOptions;
    let tmp = out.with_extension("zip.part");
    let mut z = zip::ZipWriter::new(std::fs::File::create(&tmp)?);
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(true);
    let mut stack = vec![(dir.to_path_buf(), String::new())];
    while let Some((path, rel)) = stack.pop() {
        for e in std::fs::read_dir(&path)? {
            let e = e?;
            let name = e.file_name().to_string_lossy().into_owned();
            let ft = e.file_type()?;
            if ft.is_symlink() || (rel.is_empty() && skip_in_backup(&name, ft.is_dir())) {
                continue;
            }
            // session.lock is held open by a running server and isn't needed to restore.
            if name == "session.lock" {
                continue;
            }
            let r = if rel.is_empty() { name } else { format!("{rel}/{name}") };
            if ft.is_dir() {
                z.add_directory(format!("{r}/"), opts)?;
                stack.push((e.path(), r));
            } else {
                z.start_file(&r, opts)?;
                std::io::copy(&mut std::fs::File::open(e.path())?, &mut z)?;
            }
        }
    }
    z.finish()?;
    std::fs::rename(tmp, out)?;
    Ok(())
}

#[tauri::command]
pub async fn list_server_backups(id: String) -> Result<Vec<ServerBackup>> {
    server_dir(&id)?;
    let mut out = vec![];
    if let Ok(rd) = std::fs::read_dir(backups_dir(&id)) {
        for e in rd.flatten() {
            let file = e.file_name().to_string_lossy().into_owned();
            if backup_name(&file).is_err() {
                continue;
            }
            let created = file.trim_start_matches("backup-").trim_end_matches(".zip").parse().unwrap_or(0);
            out.push(ServerBackup { size: e.metadata().map(|m| m.len()).unwrap_or(0), file, created });
        }
    }
    out.sort_by(|a, b| b.created.cmp(&a.created));
    Ok(out)
}

/// Zips the server. If it's running, saving is paused (`save-off` + `save-all flush`) while the
/// world is copied, so the backup isn't caught halfway through a save.
#[tauri::command]
pub async fn create_server_backup(app: AppHandle, id: String) -> Result<ServerBackup> {
    let dir = server_dir(&id)?;
    let s = read_meta(&dir)?;
    if s.state == "installing" {
        return Err(AppError::msg("Wait for the server to finish setting up."));
    }
    if !BACKING_UP.lock().unwrap().insert(id.clone()) {
        return Err(AppError::msg("A backup of this server is already being made."));
    }
    let running = s.state == "running" && !is_proxy(&s.kind);
    let r = async {
        if running {
            let saves = || LOGS.lock().unwrap().get(&id).map(|b| b.iter().filter(|l| l.contains("Saved the game")).count()).unwrap_or(0);
            let before = saves();
            write_stdin(&id, "save-off")?;
            write_stdin(&id, "save-all flush")?;
            let t = Instant::now();
            while saves() == before && t.elapsed() < Duration::from_secs(30) {
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        }
        let bdir = backups_dir(&id);
        std::fs::create_dir_all(&bdir)?;
        let created = now_ms();
        let file = format!("backup-{created}.zip");
        let out = bdir.join(&file);
        let d2 = dir.clone();
        let o2 = out.clone();
        let res = tokio::task::spawn_blocking(move || zip_server(&d2, &o2)).await.map_err(|e| AppError::msg(e.to_string()))?;
        if let Err(e) = res {
            let _ = std::fs::remove_file(out.with_extension("zip.part"));
            return Err(e);
        }
        let size = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
        Ok(ServerBackup { file, size, created })
    }
    .await;
    if running {
        let _ = write_stdin(&id, "save-on");
    }
    BACKING_UP.lock().unwrap().remove(&id);
    if let Ok(b) = &r {
        push_log(&app, &id, &format!("[Launcher] Backup saved ({} MB).", b.size / 1_048_576));
    }
    r
}

/// Puts a backup back. Every top-level file/folder in the backup replaces the current one;
/// anything the backup doesn't contain (the server software, newer extra files) is left alone.
#[tauri::command]
pub async fn restore_server_backup(id: String, file: String) -> Result<()> {
    let dir = server_dir(&id)?;
    let zip_path = backups_dir(&id).join(backup_name(&file)?);
    if PROCS.lock().unwrap().contains_key(&id) || INSTALLING.lock().unwrap().contains(&id) {
        return Err(AppError::msg("Stop the server before restoring a backup."));
    }
    if BACKING_UP.lock().unwrap().contains(&id) {
        return Err(AppError::msg("Wait for the backup to finish."));
    }
    tokio::task::spawn_blocking(move || -> Result<()> {
        let mut z = zip::ZipArchive::new(std::fs::File::open(&zip_path)?)?;
        let mut tops = std::collections::BTreeSet::new();
        for i in 0..z.len() {
            let f = z.by_index(i)?;
            let p = f.enclosed_name().ok_or_else(|| AppError::msg("That backup contains an unsafe path."))?;
            if let Some(std::path::Component::Normal(t)) = p.components().next() {
                tops.insert(t.to_os_string());
            }
        }
        for t in &tops {
            if t == "server.json" {
                continue;
            }
            let p = dir.join(t);
            if p.is_dir() {
                std::fs::remove_dir_all(&p)?;
            } else if p.exists() {
                std::fs::remove_file(&p)?;
            }
        }
        for i in 0..z.len() {
            let mut f = z.by_index(i)?;
            let Some(rel) = f.enclosed_name() else { continue };
            if rel == Path::new("server.json") {
                continue;
            }
            let out = dir.join(rel);
            if f.is_dir() {
                std::fs::create_dir_all(&out)?;
            } else {
                if let Some(parent) = out.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::io::copy(&mut f, &mut std::fs::File::create(&out)?)?;
            }
        }
        Ok(())
    })
    .await
    .map_err(|e| AppError::msg(e.to_string()))??;
    // The restored server.properties may use another port.
    if let Some(text) = get_server_properties(id.clone()).await? {
        save_server_properties(id, text).await?;
    }
    Ok(())
}

#[tauri::command]
pub async fn delete_server_backup(id: String, file: String) -> Result<()> {
    server_dir(&id)?;
    std::fs::remove_file(backups_dir(&id).join(backup_name(&file)?))?;
    Ok(())
}

#[cfg(test)]
mod backup_tests {
    use super::*;

    #[test]
    fn icon_check() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        png.extend(64u32.to_be_bytes());
        png.extend(64u32.to_be_bytes());
        assert!(check_server_icon(&png).is_ok());
        png[19] = 32;
        assert!(check_server_icon(&png).is_err());
        assert!(check_server_icon(b"GIF89a.................").is_err());
    }

    #[test]
    fn backup_roundtrip() {
        let root = std::env::temp_dir().join(format!("pn-backup-test-{}", now_ms()));
        let src = root.join("srv");
        std::fs::create_dir_all(src.join("world/region")).unwrap();
        std::fs::create_dir_all(src.join("libraries/x")).unwrap();
        std::fs::write(src.join("world/region/r.0.0.mca"), b"region").unwrap();
        std::fs::write(src.join("world/session.lock"), b"lock").unwrap();
        std::fs::write(src.join("server.properties"), b"motd=hi\n").unwrap();
        std::fs::write(src.join("paper.jar"), b"jar").unwrap();
        std::fs::write(src.join("server.json"), b"{}").unwrap();
        std::fs::write(src.join("libraries/x/a.jar"), b"lib").unwrap();
        let out = root.join("backup-1.zip");
        zip_server(&src, &out).unwrap();
        let mut z = zip::ZipArchive::new(std::fs::File::open(&out).unwrap()).unwrap();
        let mut names: Vec<String> = (0..z.len()).map(|i| z.by_index(i).unwrap().name().to_string()).collect();
        names.sort();
        assert_eq!(names, ["server.properties", "world/", "world/region/", "world/region/r.0.0.mca"]);
        assert!(backup_name("backup-1.zip").is_ok());
        assert!(backup_name("../backup-1.zip").is_err());
        let _ = std::fs::remove_dir_all(root);
    }
}

//! Minimal reader/writer for Prism's Qt-style INI files (`prismlauncher.cfg`, `instance.cfg`).
//! Changes only the keys asked for and keeps every other line as it was.

use std::collections::HashMap;
use std::path::Path;

fn unquote(v: &str) -> String {
    let v = v.trim();
    if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') {
        v[1..v.len() - 1].replace("\\\"", "\"").replace("\\\\", "\\")
    } else {
        v.to_string()
    }
}

fn quote(v: &str) -> String {
    // Qt treats unquoted commas as lists; quote anything that could be misread.
    if v.contains([',', '"', '\\', ';']) || v.starts_with(' ') || v.ends_with(' ') {
        format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        v.to_string()
    }
}

pub fn read(path: &Path) -> HashMap<String, String> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim_start().starts_with('['))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), unquote(v)))
        .collect()
}

/// Set (Some) or remove (None) keys in the [General] section, creating the file if needed.
pub fn set(path: &Path, changes: &[(&str, Option<String>)]) -> std::io::Result<()> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|_| "[General]\n".into());
    let mut done: Vec<&str> = Vec::new();
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let key = line.split_once('=').map(|(k, _)| k.trim());
        if let Some((k, v)) = key.and_then(|k| changes.iter().find(|(c, _)| *c == k)) {
            done.push(k);
            if let Some(v) = v {
                out.push(format!("{k}={}", quote(v)));
            }
            continue;
        }
        out.push(line.to_string());
    }
    if !out.iter().any(|l| l.trim() == "[General]") {
        out.insert(0, "[General]".into());
    }
    // New keys go right after [General].
    let at = out.iter().position(|l| l.trim() == "[General]").unwrap_or(0) + 1;
    for (k, v) in changes {
        if !done.contains(k) {
            if let Some(v) = v {
                out.insert(at, format!("{k}={}", quote(v)));
            }
        }
    }
    std::fs::write(path, out.join("\n") + "\n")
}

#[cfg(test)]
mod tests {
    #[test]
    fn keeps_other_lines_and_quotes() {
        let p = std::env::temp_dir().join(format!("pn-ini-{}.cfg", std::process::id()));
        std::fs::write(&p, "[General]\nname=Test\nShowConsole=true\n[Other]\nx=1\n").unwrap();
        super::set(&p, &[("ShowConsole", Some("false".into())), ("JvmArgs", Some("-Da=1, -Db=2".into())), ("name", None)]).unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(t.contains("ShowConsole=false") && !t.contains("name=Test") && t.contains("[Other]\nx=1"), "{t}");
        assert_eq!(super::read(&p).get("JvmArgs").map(String::as_str), Some("-Da=1, -Db=2"));
        let _ = std::fs::remove_file(p);
    }
}

#![forbid(unsafe_code)]
//! SigmaOS-desktop-startup — XDG autostart manager.
//!
//! Scans /etc/xdg/autostart + ~/.config/autostart for .desktop files,
//! evaluates OnlyShowIn/NotShowIn/Hidden against the current
//! desktop, and produces the effective startup set with precedence
//! (user dir overrides system dir by desktop-file id).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct AutostartEntry {
    pub id: String, // desktop file stem
    pub name: String,
    pub exec: String,
    pub only_show_in: Vec<String>,
    pub not_show_in: Vec<String>,
    pub hidden: bool,
    pub path: PathBuf,
    pub source: String, // "user" | "system"
}

fn split_list(v: &str) -> Vec<String> {
    v.split(';')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Parse an autostart .desktop file.
pub fn parse_desktop(text: &str, path: &Path, source: &str) -> Option<AutostartEntry> {
    let id = path.file_stem()?.to_string_lossy().to_string();
    let mut e = AutostartEntry {
        id,
        name: String::new(),
        exec: String::new(),
        only_show_in: Vec::new(),
        not_show_in: Vec::new(),
        hidden: false,
        path: path.to_path_buf(),
        source: source.to_string(),
    };
    let mut in_entry = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        match k.trim() {
            "Name" => {
                if e.name.is_empty() {
                    e.name = v.trim().to_string()
                }
            }
            "Exec" => {
                if e.exec.is_empty() {
                    e.exec = v.trim().to_string()
                }
            }
            "OnlyShowIn" => e.only_show_in = split_list(v),
            "NotShowIn" => e.not_show_in = split_list(v),
            "Hidden" => e.hidden = v.trim().eq_ignore_ascii_case("true"),
            _ => {}
        }
    }
    if e.exec.is_empty() && e.name.is_empty() {
        return None;
    }
    Some(e)
}

/// Should this entry run on `desktop`?
pub fn should_run(e: &AutostartEntry, desktop: &str) -> bool {
    if e.hidden {
        return false;
    }
    if !e.only_show_in.is_empty()
        && !e
            .only_show_in
            .iter()
            .any(|d| d.eq_ignore_ascii_case(desktop))
    {
        return false;
    }
    if e.not_show_in
        .iter()
        .any(|d| d.eq_ignore_ascii_case(desktop))
    {
        return false;
    }
    true
}

/// Scan an autostart dir.
pub fn scan_dir(dir: &Path, source: &str) -> Vec<AutostartEntry> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return out;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.extension().and_then(|s| s.to_str()) != Some("desktop") {
            continue;
        }
        if let Ok(t) = std::fs::read_to_string(&p) {
            if let Some(en) = parse_desktop(&t, &p, source) {
                out.push(en);
            }
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

/// Merge system + user dirs; user entries shadow system by id.
pub fn merge(system: Vec<AutostartEntry>, user: Vec<AutostartEntry>) -> Vec<AutostartEntry> {
    let mut map: BTreeMap<String, AutostartEntry> = BTreeMap::new();
    for e in system {
        map.insert(e.id.clone(), e);
    }
    for e in user {
        map.insert(e.id.clone(), e); // user overrides
    }
    map.into_values().collect()
}

/// Effective startup set for a desktop.
pub fn effective(
    system: Vec<AutostartEntry>,
    user: Vec<AutostartEntry>,
    desktop: &str,
) -> Vec<AutostartEntry> {
    merge(system, user)
        .into_iter()
        .filter(|e| should_run(e, desktop))
        .collect()
}

/// Current desktop from XDG_CURRENT_DESKTOP (first entry).
pub fn current_desktop() -> String {
    std::env::var("XDG_CURRENT_DESKTOP")
        .ok()
        .and_then(|v| v.split(':').next().map(str::to_string))
        .unwrap_or_else(|| "unknown".into())
}

/// Standard autostart dirs.
pub fn autostart_dirs(config_home: &Path, xdg_config_dirs: &[PathBuf]) -> (PathBuf, Vec<PathBuf>) {
    let user = config_home.join("autostart");
    let system: Vec<PathBuf> = xdg_config_dirs
        .iter()
        .map(|d| d.join("autostart"))
        .collect();
    (user, system)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(only: &[&str], not: &[&str], hidden: bool) -> AutostartEntry {
        AutostartEntry {
            id: "x".into(),
            name: "X".into(),
            exec: "/bin/x".into(),
            only_show_in: only.iter().map(|s| s.to_string()).collect(),
            not_show_in: not.iter().map(|s| s.to_string()).collect(),
            hidden,
            path: PathBuf::new(),
            source: "test".into(),
        }
    }

    #[test]
    fn parse_desktop_fields() {
        let t = "[Desktop Entry]\nType=Application\nName=Test App\nExec=/usr/bin/test --flag\n\
                 OnlyShowIn=GNOME;KDE;\nNotShowIn=LXQt;\nHidden=false\n";
        let p = Path::new("/tmp/x.desktop");
        let e = parse_desktop(t, p, "system").unwrap();
        assert_eq!(e.name, "Test App");
        assert_eq!(e.exec, "/usr/bin/test --flag");
        assert_eq!(e.only_show_in, vec!["GNOME", "KDE"]);
        assert_eq!(e.not_show_in, vec!["LXQt"]);
        assert!(!e.hidden);
    }

    #[test]
    fn should_run_logic() {
        assert!(should_run(&entry(&[], &[], false), "GNOME"));
        assert!(should_run(&entry(&["GNOME"], &[], false), "GNOME"));
        assert!(!should_run(&entry(&["KDE"], &[], false), "GNOME"));
        assert!(!should_run(&entry(&[], &["GNOME"], false), "GNOME"));
        assert!(!should_run(&entry(&[], &[], true), "GNOME"));
    }

    #[test]
    fn merge_user_shadows_system() {
        let sys = vec![AutostartEntry {
            id: "a".into(),
            name: "sys".into(),
            exec: "s".into(),
            only_show_in: vec![],
            not_show_in: vec![],
            hidden: false,
            path: PathBuf::new(),
            source: "system".into(),
        }];
        let usr = vec![AutostartEntry {
            id: "a".into(),
            name: "usr".into(),
            exec: "u".into(),
            only_show_in: vec![],
            not_show_in: vec![],
            hidden: false,
            path: PathBuf::new(),
            source: "user".into(),
        }];
        let m = merge(sys, usr);
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].name, "usr");
    }

    #[test]
    fn scan_dir_finds_desktops() {
        let d = std::env::temp_dir().join(format!("sigmaos-ds-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("a.desktop"),
            "[Desktop Entry]\nName=A\nExec=/bin/a\n",
        )
        .unwrap();
        std::fs::write(d.join("b.txt"), "x").unwrap();
        let v = scan_dir(&d, "system");
        assert_eq!(v.len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }
}

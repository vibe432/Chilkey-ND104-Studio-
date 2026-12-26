//! Small saved state: key/value state, notes, and automatic backups with auto-restore.
use crate::paths;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------- state.json
pub fn state_get(key: &str) -> Option<Value> {
    let s: Value = serde_json::from_str(&std::fs::read_to_string(paths::state_file()).ok()?).ok()?;
    s.get(key).cloned()
}

pub fn state_set(key: &str, v: Value) -> std::io::Result<()> {
    let mut s: serde_json::Map<String, Value> = std::fs::read_to_string(paths::state_file())
        .ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    s.insert(key.to_string(), v);
    paths::write_atomic(&paths::state_file(), serde_json::to_string(&s)?.as_bytes())
}

// ---------------------------------------------------------------- notes
pub const NOTE_LEN: usize = 38;
pub const NOTES_MAX: usize = 60;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Note { pub text: String, #[serde(default)] pub done: bool }

pub fn notes_load() -> Vec<Note> {
    let raw: Vec<Value> = std::fs::read_to_string(paths::notes_file()).ok()
        .and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    raw.into_iter().take(NOTES_MAX).map(|v| match v {
        Value::String(s) => Note { text: s.chars().take(NOTE_LEN).collect(), done: false },
        other => serde_json::from_value(other).unwrap_or_default(),
    }).collect()
}

pub fn notes_save(n: &[Note]) -> std::io::Result<()> {
    paths::write_atomic(&paths::notes_file(), serde_json::to_string_pretty(n)?.as_bytes())
}

pub fn mtime(p: &Path) -> Option<std::time::SystemTime> { std::fs::metadata(p).and_then(|m| m.modified()).ok() }

// ---------------------------------------------------------------- backups
pub const BACKED_UP: [&str; 7] = ["notes.json", "pet.json", "tank.json", "pet_games.json", "wifi_state.json", "state.json", "config.toml"];

fn valid(p: &Path) -> bool {
    match std::fs::read_to_string(p) {
        Ok(t) if !t.is_empty() => p.extension().map(|e| e != "json").unwrap_or(true) || serde_json::from_str::<Value>(&t).is_ok(),
        _ => false,
    }
}

pub fn snapshots() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(paths::backups_dir()).map(|r| r.flatten()
        .map(|e| e.path()).filter(|p| p.is_dir() && p.file_name().map(|n| n.to_string_lossy().starts_with('2')).unwrap_or(false))
        .collect()).unwrap_or_default();
    v.sort();
    v
}

/// Snapshot every save file into backups/<time>/ (keeps the newest `keep`).
pub fn backup_now(keep: usize) -> std::io::Result<Option<PathBuf>> {
    let dest = paths::backups_dir().join(chrono::Local::now().format("%Y%m%d-%H%M%S").to_string());
    let mut copied = 0;
    for name in BACKED_UP {
        let src = paths::config_dir().join(name);
        if src.exists() && valid(&src) {
            std::fs::create_dir_all(&dest)?;
            std::fs::copy(&src, dest.join(name))?;
            copied += 1;
        }
    }
    let snaps = snapshots();
    if snaps.len() > keep {
        for old in &snaps[..snaps.len() - keep] {
            let _ = std::fs::remove_dir_all(old);
        }
    }
    Ok(if copied > 0 { Some(dest) } else { None })
}

/// At start-up: any save file that is missing or damaged comes back from the newest good snapshot.
pub fn restore_missing() -> Vec<String> {
    let mut out = Vec::new();
    let snaps = snapshots();
    for name in BACKED_UP {
        let live = paths::config_dir().join(name);
        if live.exists() && valid(&live) { continue; }
        for snap in snaps.iter().rev() {
            let f = snap.join(name);
            if f.exists() && valid(&f) && std::fs::copy(&f, &live).is_ok() {
                out.push(format!("{name} from {}", snap.file_name().unwrap().to_string_lossy()));
                break;
            }
        }
    }
    out
}

pub fn restore_snapshot(snap: &Path) -> std::io::Result<()> {
    for e in std::fs::read_dir(snap)?.flatten() {
        std::fs::copy(e.path(), paths::config_dir().join(e.file_name()))?;
    }
    Ok(())
}

pub fn json_valid(p: &Path) -> bool { valid(p) }

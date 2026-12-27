//! Where ND104 keeps its files on each OS (same names the Python version used on Linux).
use std::path::PathBuf;

/// Config / state directory: Linux ~/.config/nd104, Windows %APPDATA%\nd104, macOS ~/Library/Application Support/nd104
pub fn config_dir() -> PathBuf {
    // test hook: a folder of its own on every system (the XDG variable below only works on Linux)
    if let Ok(x) = std::env::var("ND104_CONFIG_DIR") { return PathBuf::from(x); }
    if let Ok(x) = std::env::var("XDG_CONFIG_HOME") {
        if cfg!(target_os = "linux") {
            return PathBuf::from(x).join("nd104");
        }
    }
    directories::BaseDirs::new()
        .map(|b| b.config_dir().join("nd104"))
        .unwrap_or_else(|| PathBuf::from(".nd104"))
}

pub fn config_file() -> PathBuf { config_dir().join("config.toml") }
pub fn notes_file() -> PathBuf { config_dir().join("notes.json") }
pub fn pet_file() -> PathBuf { config_dir().join("pet.json") }
pub fn tank_file() -> PathBuf { config_dir().join("tank.json") }
pub fn games_file() -> PathBuf { config_dir().join("pet_games.json") }
pub fn state_file() -> PathBuf { config_dir().join("state.json") }
pub fn wifi_state_file() -> PathBuf { config_dir().join("wifi_state.json") }
pub fn backups_dir() -> PathBuf { config_dir().join("backups") }
pub fn reports_dir() -> PathBuf { config_dir().join("reports") }
pub fn spotify_token_file() -> PathBuf { config_dir().join("spotify_token.json") }
pub fn installed_firmware_file() -> PathBuf { config_dir().join("installed_firmware.json") }
pub fn heartbeat_file() -> PathBuf { config_dir().join("engine_heartbeat") }
/// The running engine's version and program path (two lines), written when it starts. Engines before 1.0.14 don't write it.
pub fn engine_info_file() -> PathBuf { config_dir().join("engine_info") }

/// Write a file atomically (temp + rename) so a crash never leaves half a file.
pub fn write_atomic(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, path)
}

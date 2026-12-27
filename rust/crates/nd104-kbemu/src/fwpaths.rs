//! Where the keyboard firmware files live (stock images in official/, patched ones in mods/).
use std::path::PathBuf;

/// The keyboard-firmware folder: $ND104_KB_DIR, else ~/nd104/keyboard-firmware.
pub fn kb_dir() -> PathBuf {
    if let Ok(d) = std::env::var("ND104_KB_DIR") {
        return PathBuf::from(d);
    }
    let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap_or_default();
    PathBuf::from(home).join("nd104").join("keyboard-firmware")
}

/// Path of a file inside the keyboard-firmware folder, e.g. p("official/x.bin").
pub fn p(rel: &str) -> String {
    kb_dir().join(rel).display().to_string()
}

/// Chilkey's original V3.0.14 keyboard firmware.
pub fn stock() -> String {
    p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")
}

//! Keyboard (main chip, WCH CH585) firmware included with the program, and installing it through the keyboard's
//! own update mode (LShift + RShift + B, DFU 5542:0104). Two files, pinned by SHA-256:
//! - the screen-keys firmware: the official V3.0.14 + kbpatch `screen-keys` (the screen's Settings can change lighting and
//!   keyboard settings and press any Fn combination - Bluetooth 1-3, 2.4G, USB, pairing, Win/Mac... - with no computer);
//! - the original V3.0.14, the fallback.
//! The update never writes the bootloader (below 0x6000) or the saved settings (0x70000+).
use crate::firmware::{find_dfu_util, KB_DFU_PID, run_dfu_id, FlashError};
use crate::paths;
use sha2::Digest;
use std::time::{Duration, Instant};

pub const OFFICIAL: &[u8] = include_bytes!("../../../../keyboard-firmware/official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin");
pub const BRIDGE: &[u8] = include_bytes!("../../../../keyboard-firmware/mods/VN001_V3.0.14_screen-keys-knob-bt.bin");
const OFFICIAL_SHA: &str = "634834e269ac83d883021cc718b0cb5e054b7944e717d4c757d02c10e46dfb57";
const BRIDGE_SHA: &str = "a2108135c480ba29e36e2dc5a719a1b29c9da004d80fd0a4be19da2081d7bbe2";
pub const KB_DFU_ID: &str = "5542:0104";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which { Bridge, Official }

impl Which {
    pub fn bytes(self) -> &'static [u8] { match self { Which::Bridge => BRIDGE, Which::Official => OFFICIAL } }
    pub fn key(self) -> &'static str { match self { Which::Bridge => "bridge", Which::Official => "official" } }
    pub fn name(self) -> &'static str { match self { Which::Bridge => "ND104 screen firmware link (V3.0.14 + screen-keys + Calc/knob switch)", Which::Official => "the original firmware V3.0.14" } }
    /// Program space on the keyboard chip: (bytes used, room). The program starts at 0x6000 and must end before the
    /// saved settings at 0x70000; the last 16 bytes of the file are the update tool's label, not program.
    pub fn space(self) -> (usize, usize) { (self.bytes().len().saturating_sub(16), 0x70000 - 0x6000) }
    /// The included file is exactly the one that was checked.
    pub fn intact(self) -> bool {
        let h: String = sha2::Sha256::digest(self.bytes()).iter().map(|b| format!("{b:02x}")).collect();
        h == match self { Which::Bridge => BRIDGE_SHA, Which::Official => OFFICIAL_SHA }
    }
}

/// Is the keyboard in its update mode right now?
pub fn in_update_mode() -> bool {
    let Some(dfu) = find_dfu_util() else { return false };
    crate::proc::command(dfu).args(["-l", "-d", KB_DFU_ID]).output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("Found DFU: [5542:0104]")).unwrap_or(false)
}

/// Ask the keyboard to go into update mode the way the official toolbox "Enter DFU" does: U-BEST group 0x13, command 2
/// (handler 0x1340C: bootloader magic 0xA5A5A5A5 at 0x5F00, restart after 100 ms), CRC16 in bytes 6-7. Over the USB
/// cable only; works on the original firmware and every mod (they don't touch it). Returns whether it was sent.
pub fn request_update_mode() -> bool {
    let Ok(kb) = crate::device::Device::keyboard() else { return false };
    let mut p = [0u8; 32];
    p[0] = 0x13;
    p[1] = 0x02;
    let c = crate::frames::crc16_ccitt(&p);
    p[6] = c as u8;
    p[7] = (c >> 8) as u8;
    kb.write(&p).is_ok()
}

fn record_file() -> std::path::PathBuf { paths::config_dir().join("keyboard_firmware.json") }

/// What this program last installed on the keyboard: (which, unix time).
pub fn installed() -> Option<(String, i64)> {
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(record_file()).ok()?).ok()?;
    Some((v["which"].as_str()?.to_string(), v["time"].as_i64().unwrap_or(0)))
}

/// Install one of the included keyboard firmwares. The user presses LShift + RShift + B when asked; nothing is written
/// before the keyboard is in update mode. ~15 s.
pub fn flash(w: Which, progress: &mut dyn FnMut(u8), status: &mut dyn FnMut(&str), cancelled: &dyn Fn() -> bool) -> Result<(), FlashError> {
    if !w.intact() { return Err(FlashError::NotStarted("the included firmware file doesn't match its checksum; not installing it".into())); }
    flash_image(w.bytes(), w.key(), progress, status, cancelled)
}

/// The file last installed by this program, when it was a built one (custom lighting effects), else the included one.
pub fn installed_bytes() -> Vec<u8> {
    match installed() {
        Some((k, _)) if k == "bridge" => BRIDGE.to_vec(),
        Some((k, _)) if k == CUSTOM_KEY => std::fs::read(custom_file()).unwrap_or_else(|_| BRIDGE.to_vec()),
        _ => OFFICIAL.to_vec(),
    }
}

/// Key of a firmware built by Studio's Effects page (screen-link + your lighting effects).
pub const CUSTOM_KEY: &str = "custom-fx";
pub fn custom_file() -> std::path::PathBuf { paths::config_dir().join("firmware").join(format!("keyboard-{CUSTOM_KEY}.bin")) }

/// Install a keyboard firmware file (already checked with the emulator's safety check by the caller). `key` is what
/// installed() reports afterwards. Same steps as `flash`: update mode by the toolbox command or LShift + RShift + B.
pub fn flash_image(bytes: &[u8], key: &str, progress: &mut dyn FnMut(u8), status: &mut dyn FnMut(&str), cancelled: &dyn Fn() -> bool) -> Result<(), FlashError> {
    find_dfu_util().ok_or(FlashError::NoDfuUtil)?;
    let file = paths::config_dir().join("firmware").join(format!("keyboard-{key}.bin"));
    let _ = std::fs::create_dir_all(file.parent().unwrap());
    paths::write_atomic(&file, bytes).map_err(|e| FlashError::NotStarted(e.to_string()))?;
    let was_cable = crate::device::keyboard_link() == "cable";
    if !in_update_mode() && !was_cable && cfg!(windows) {
        // over 2.4G/Bluetooth the keyboard can't be updated: its USB port must be the active connection
        status("The keyboard isn't on its USB cable connection (it's on 2.4G or Bluetooth). Plug the USB cable in and switch the keyboard to wired/USB mode; the install carries on by itself once it's on the cable.");
        let end = Instant::now() + Duration::from_secs(300);
        while crate::device::keyboard_link() != "cable" && !in_update_mode() {
            if cancelled() { return Err(FlashError::Cancelled); }
            if Instant::now() > end { return Err(FlashError::KbNoUpdateMode); }
            std::thread::sleep(Duration::from_millis(700));
        }
    }
    if !in_update_mode() && request_update_mode() {        // the maker's toolbox way first: no keys to press
        status("Putting the keyboard into update mode...");
        let end = Instant::now() + Duration::from_secs(8);
        while !in_update_mode() && Instant::now() < end { std::thread::sleep(Duration::from_millis(400)); }
    }
    if !in_update_mode() {
        // it left its normal USB connection (so it IS in update mode) but dfu-util can't see it: on Windows, no driver yet
        let mut invisible = crate::device::keyboard_link() != "cable";
        let wait = if invisible && cfg!(windows) {
            status(if crate::firmware::update_mode_driver(KB_DFU_PID).is_some() { "The keyboard is in update mode. Waiting for its Windows driver..." }
                else { "Windows doesn't see the keyboard's update mode yet. If this stays, unplug the USB cable, plug it back in and press Left Shift + Right Shift + B together." });
            Duration::from_secs(600)
        } else {
            status("Keyboard on the USB cable: press Left Shift + Right Shift + B together (it stops typing: that's update mode).");
            Duration::from_secs(180)
        };
        let mut end = Instant::now() + wait;
        let mut watch = crate::firmware::DriverWatch::default();
        let mut back_since: Option<Instant> = None;
        while !in_update_mode() {
            if cancelled() { return Err(FlashError::Cancelled); }
            // in update mode, however it got there (asked, or by its keys), but without a driver
            if watch.check(KB_DFU_PID, "the keyboard", status) { invisible = true; end = Instant::now() + Duration::from_secs(600); }
            // waiting for the driver and the keyboard's update mode timed out (~3 min; it's typing again): put it back by itself
            if invisible && cfg!(windows) {
                if crate::device::keyboard_link() == "cable" {
                    let t = *back_since.get_or_insert_with(Instant::now);
                    if t.elapsed() > Duration::from_secs(3) && request_update_mode() {
                        back_since = None;
                        status(&format!("The keyboard's update mode timed out, so it was put back into update mode. {}", crate::firmware::driver_help("5542 0104", "the keyboard")));
                    }
                } else { back_since = None; }
            }
            if Instant::now() > end { return Err(FlashError::KbNoUpdateMode); }
            std::thread::sleep(Duration::from_millis(700));
        }
    }
    status("Installing... keep the keyboard plugged in.");
    let (lines, ok) = run_dfu_id(KB_DFU_ID, "0x6000", &file, progress, status)?;
    crate::log::studio(&format!("dfu-util (keyboard, exit ok: {ok}):\n  {}", lines.join("\n  ")));
    if !crate::firmware::dfu_wrote_ok(&lines, ok, false) {
        return Err(FlashError::Failed(format!("{}\n\nRecovery: press Left Shift + Right Shift + B again and restore the original firmware (Firmware page).",
            lines.iter().rev().take(6).rev().cloned().collect::<Vec<_>>().join("\n"))));
    }
    progress(100);
    let v = serde_json::json!({"which": key, "time": chrono::Utc::now().timestamp()});
    let _ = paths::write_atomic(&record_file(), v.to_string().as_bytes());
    status("Installed. Waiting for the keyboard to start again...");
    let end = Instant::now() + Duration::from_secs(20);
    while Instant::now() < end {
        if crate::device::keyboard_present() { status("Done: the keyboard is back."); return Ok(()); }
        std::thread::sleep(Duration::from_millis(500));
    }
    status("Installed, but the keyboard hasn't shown up again yet: unplug and replug the cable.");
    Ok(())
}

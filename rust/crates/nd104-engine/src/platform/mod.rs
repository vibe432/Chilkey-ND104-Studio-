//! Everything that differs between Linux, Windows and macOS: the media player and keyboard capture.
//! Key codes are Linux evdev codes everywhere (Windows/macOS backends translate to them).

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Art { #[default] None, Url(String), Bytes(Vec<u8>) }

#[derive(Clone, Debug, Default)]
pub struct Track { pub title: String, pub artist: String, pub playing: bool, pub pos_s: u32, pub dur_s: u32, pub art: Art }

pub trait Media: Send {
    fn now(&mut self) -> Option<Track>;
    /// "next" | "previous" | "playpause"
    fn command(&mut self, cmd: &str);
    #[allow(dead_code)]   // (each OS has it; not used yet)
    fn shuffle(&mut self) -> Option<bool> { None }
    fn set_shuffle(&mut self, _on: bool) {}
    /// 0.0..1.0 of the player's own volume (not the system volume)
    #[allow(dead_code)]
    fn volume(&mut self) -> Option<f64> { None }
    fn set_volume(&mut self, _v: f64) {}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source { Knob, Typing }

#[derive(Clone, Copy, Debug)]
pub struct KeyEvent { pub source: Source, pub code: u16, pub value: i32 }   // value 1 press, 2 repeat, 0 release

/// Original keyboard firmware in regular mode: the knob isn't held, but Calc + knob press must still be noticed to switch
/// back (Windows: the hook watches without taking anything but that knob press). Elsewhere nothing to do.
#[cfg(windows)]
pub use windows::watch_combo;
#[cfg(not(windows))]
pub fn watch_combo(_on: bool) {}

pub trait Input: Send {
    /// Hold the knob's media keys (volume, mute, calculator/press) so they never reach the computer.
    fn grab_knob(&mut self, on: bool) -> bool;
    /// Hold every typing key (Notes typing mode, keyboard games). Returns false without permission.
    fn grab_typing(&mut self, on: bool) -> bool;
    fn knob_held(&self) -> bool;
    fn typing_held(&self) -> bool;
    /// Events since the last call (waits up to `timeout`).
    fn poll(&mut self, timeout: std::time::Duration) -> Vec<KeyEvent>;
    /// Human explanation when capture is impossible (permission etc.).
    fn problem(&self) -> Option<String> { None }
    /// Send a key on to the computer as if the keyboard had (the knob's volume while the engine holds the knob).
    /// False where that isn't possible: then the engine leaves the knob alone on pages that need it to pass.
    #[allow(dead_code)]
    fn pass_key(&mut self, _code: u16, _value: i32) -> bool { false }
    /// Whether pass_key works here (opens what it needs, sends nothing).
    #[allow(dead_code)]
    fn can_pass(&mut self) -> bool { false }
}

// evdev key codes used by the engine
pub const KEY_ESC: u16 = 1;
pub const KEY_BACKSPACE: u16 = 14;
pub const KEY_TAB: u16 = 15;
pub const KEY_ENTER: u16 = 28;
pub const KEY_LCTRL: u16 = 29;
pub const KEY_LSHIFT: u16 = 42;
pub const KEY_RSHIFT: u16 = 54;
#[allow(dead_code)]
pub const KEY_SPACE: u16 = 57;
pub const KEY_CAPS: u16 = 58;
pub const KEY_KPENTER: u16 = 96;
pub const KEY_RCTRL: u16 = 97;
pub const KEY_UP: u16 = 103;
pub const KEY_LEFT: u16 = 105;
pub const KEY_RIGHT: u16 = 106;
pub const KEY_DOWN: u16 = 108;
pub const KEY_DELETE: u16 = 111;
pub const KEY_MUTE: u16 = 113;
pub const KEY_VOLUMEDOWN: u16 = 114;
pub const KEY_VOLUMEUP: u16 = 115;
pub const KEY_CALC: u16 = 140;
pub const KEY_NEXTSONG: u16 = 163;
pub const KEY_PLAYPAUSE: u16 = 164;
pub const KEY_PREVIOUSSONG: u16 = 165;
pub const KNOB_PRESS: [u16; 3] = [KEY_CALC, KEY_MUTE, KEY_PLAYPAUSE];

/// US layout: evdev code -> (normal, shifted)
pub fn keymap(code: u16) -> Option<(char, char)> {
    const ROWS: [(u16, &str, &str); 4] = [(16, "qwertyuiop", "QWERTYUIOP"), (30, "asdfghjkl", "ASDFGHJKL"),
                                           (44, "zxcvbnm", "ZXCVBNM"), (2, "1234567890", "!@#$%^&*()")];
    for (start, lo, up) in ROWS {
        if code >= start && ((code - start) as usize) < lo.len() {
            let i = (code - start) as usize;
            return Some((lo.chars().nth(i)?, up.chars().nth(i)?));
        }
    }
    Some(match code {
        12 => ('-', '_'), 13 => ('=', '+'), 26 => ('[', '{'), 27 => (']', '}'), 39 => (';', ':'), 40 => ('\'', '"'),
        41 => ('`', '~'), 43 => ('\\', '|'), 51 => (',', '<'), 52 => ('.', '>'), 53 => ('/', '?'), 57 => (' ', ' '),
        _ => return None,
    })
}

pub fn letter(code: u16) -> Option<char> { keymap(code).map(|k| k.1).filter(|c| c.is_ascii_uppercase()) }

#[cfg(target_os = "linux")] mod linux;
#[cfg(target_os = "windows")] mod windows;
#[cfg(target_os = "macos")] mod macos;

pub fn media() -> Box<dyn Media> {
    #[cfg(target_os = "linux")] { Box::new(linux::Mpris::default()) }
    #[cfg(target_os = "windows")] { Box::new(windows::Gsmtc::default()) }
    #[cfg(target_os = "macos")] { Box::new(macos::SpotifyScript) }
}

pub fn input() -> Box<dyn Input> {
    #[cfg(target_os = "linux")] { Box::new(linux::Evdev::default()) }
    #[cfg(target_os = "windows")] { Box::new(windows::Hook::start()) }
    #[cfg(target_os = "macos")] { Box::new(macos::Tap::start()) }
}

/// Typing stats: count keystrokes system-wide (counts only).
pub fn count_keys(counter: &'static std::sync::atomic::AtomicU64) {
    #[cfg(target_os = "linux")] { linux::count_keys(counter) }
    #[cfg(target_os = "windows")] { let _ = counter; }            // the screen counts typing itself now: no system-wide counting on Windows
    #[cfg(target_os = "macos")] { macos::COUNTER.set(counter).ok(); }
}

/// Start the engine when the user logs in (per OS). Returns a description of what was set up.
pub fn set_autostart(exe: &std::path::Path, on: bool) -> std::io::Result<String> {
    #[cfg(target_os = "linux")] { linux::autostart(exe, on) }
    #[cfg(target_os = "windows")] { windows::autostart(exe, on) }
    #[cfg(target_os = "macos")] { macos::autostart(exe, on) }
}

/// Windows: capture what the computer plays, for the visualizer (see windows::loopback).
#[cfg(target_os = "windows")]
pub fn loopback(got: &mut dyn FnMut(&[f32], u32)) -> Result<(), String> { windows::loopback(got) }

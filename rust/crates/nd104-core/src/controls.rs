//! The keys that control the screens (Studio's Controls page). The keyboard only tells the screen which key code came
//! out, never "the knob was turned", so a knob remapped to other keys has to be named here. Built into the screen
//! firmware (NW_CTL); the knob's own volume codes and Calc always work as well.
use crate::config::Config;
use crate::device::Device;
use crate::protocol::{kb_req, keymap_get};

/// Config key ([controls]), label, what it does. The order is the firmware's (NW_CTL in nowplaying_patch.c).
pub const ACTIONS: [(&str, &str, &str); 6] = [
    ("left", "Turn left", "Up in a menu, or a lower value"),
    ("right", "Turn right", "Down in a menu, or a higher value"),
    ("select", "Select", "Choose or change what's marked"),
    ("back", "Back", "Finish, reset or go back"),
    ("next", "Next screen", "Go to the next screen"),
    ("prev", "Previous screen", "Go to the previous screen"),
];

/// Keys that can be used: keyboard (QMK) key code and name.
pub const KEYS: &[(u8, &str)] = &[
    (0x68, "F13"), (0x69, "F14"), (0x6A, "F15"), (0x6B, "F16"), (0x6C, "F17"), (0x6D, "F18"), (0x6E, "F19"), (0x6F, "F20"),
    (0x70, "F21"), (0x71, "F22"), (0x72, "F23"), (0x73, "F24"),
    (0xA9, "Volume up"), (0xAA, "Volume down"), (0xA8, "Mute"), (0xB2, "Calculator"),
    (0xAB, "Next track"), (0xAC, "Previous track"), (0xAE, "Play / pause"), (0xAD, "Stop"),
    (0xBB, "Fast forward"), (0xBC, "Rewind"), (0xBD, "Brightness up"), (0xBE, "Brightness down"),
    (0x4F, "Right arrow"), (0x50, "Left arrow"), (0x51, "Down arrow"), (0x52, "Up arrow"),
    (0x4B, "Page Up"), (0x4E, "Page Down"), (0x4A, "Home"), (0x4D, "End"), (0x49, "Insert"), (0x4C, "Delete"),
    (0x46, "Print Screen"), (0x47, "Scroll Lock"), (0x48, "Pause"), (0x65, "Menu"),
    (0x28, "Enter"), (0x29, "Esc"), (0x2A, "Backspace"), (0x2B, "Tab"), (0x2C, "Space"),
    (0x3A, "F1"), (0x3B, "F2"), (0x3C, "F3"), (0x3D, "F4"), (0x3E, "F5"), (0x3F, "F6"), (0x40, "F7"), (0x41, "F8"),
    (0x42, "F9"), (0x43, "F10"), (0x44, "F11"), (0x45, "F12"),
    (0x54, "Numpad /"), (0x55, "Numpad *"), (0x56, "Numpad -"), (0x57, "Numpad +"), (0x58, "Numpad Enter"),
    (0x59, "Numpad 1"), (0x5A, "Numpad 2"), (0x5B, "Numpad 3"), (0x5C, "Numpad 4"), (0x5D, "Numpad 5"), (0x5E, "Numpad 6"),
    (0x5F, "Numpad 7"), (0x60, "Numpad 8"), (0x61, "Numpad 9"), (0x62, "Numpad 0"), (0x63, "Numpad ."), (0x53, "Num Lock"), (0x39, "Caps Lock"),
    (0x2D, "-"), (0x2E, "="), (0x2F, "["), (0x30, "]"), (0x31, "\\"), (0x33, ";"), (0x34, "'"), (0x35, "`"), (0x36, ","), (0x37, "."), (0x38, "/"),
    (0x04, "A"), (0x05, "B"), (0x06, "C"), (0x07, "D"), (0x08, "E"), (0x09, "F"), (0x0A, "G"), (0x0B, "H"), (0x0C, "I"),
    (0x0D, "J"), (0x0E, "K"), (0x0F, "L"), (0x10, "M"), (0x11, "N"), (0x12, "O"), (0x13, "P"), (0x14, "Q"), (0x15, "R"),
    (0x16, "S"), (0x17, "T"), (0x18, "U"), (0x19, "V"), (0x1A, "W"), (0x1B, "X"), (0x1C, "Y"), (0x1D, "Z"),
    (0x1E, "1"), (0x1F, "2"), (0x20, "3"), (0x21, "4"), (0x22, "5"), (0x23, "6"), (0x24, "7"), (0x25, "8"), (0x26, "9"), (0x27, "0"),
];

pub fn key_name(k: u8) -> Option<&'static str> { KEYS.iter().find(|x| x.0 == k).map(|x| x.1) }

/// Is this a key people type with? (As a control it can't be typed on the Notes and Dice screens any more.)
pub fn is_typing_key(k: u8) -> bool { matches!(k, 0x04..=0x38) }

/// What the keyboard reports to the screen for this key (command 0x3A: type byte << 8 | code); 0 = no key.
/// Checked for every key above in the emulator. Same as ctl_code in build_patch.py.
pub fn frame_code(k: u8) -> u32 {
    let usage: u32 = match k {
        0xA8 => 0xE2, 0xA9 => 0xE9, 0xAA => 0xEA, 0xAB => 0xB5, 0xAC => 0xB6, 0xAD => 0xB7, 0xAE => 0xCD, 0xB2 => 0x192,
        0xBB => 0xB3, 0xBC => 0xB4, 0xBD => 0x6F, 0xBE => 0x70,
        0xA5..=0xFF => return 0,
        _ => return k as u32,
    };
    (usage << 2 & 0xC00) | 0x100 | (usage & 0xFF)
}

/// The keys from the settings, in ACTIONS order (0 = only the knob).
pub fn from_config(c: &Config) -> [u8; 6] {
    ACTIONS.map(|(k, _, _)| u8::try_from(c.int("controls", k, 0)).ok().filter(|v| key_name(*v).is_some()).unwrap_or(0))
}

/// The key for what the keyboard reported to the screen (the other way round from frame_code).
pub fn from_frame(code: u16) -> Option<u8> { KEYS.iter().find(|k| frame_code(k.0) == code as u32).map(|k| k.0) }

/// The key for a name as the window toolkit (egui) gives it.
pub fn from_name(name: &str) -> Option<u8> {
    let name = match name {
        "Up" => "Up arrow", "Down" => "Down arrow", "Left" => "Left arrow", "Right" => "Right arrow",
        "PageUp" => "Page Up", "PageDown" => "Page Down", "Escape" => "Esc",
        "Minus" => "-", "Equals" => "=", "Plus" => "Numpad +", "OpenBracket" => "[", "CloseBracket" => "]", "Backslash" => "\\",
        "Semicolon" => ";", "Quote" => "'", "Backtick" => "`", "Comma" => ",", "Period" => ".", "Slash" => "/",
        n => n,
    };
    KEYS.iter().find(|k| k.1 == name).map(|k| k.0)
}

/// What the knob (left, right, press) and Calculator come with.
const OWN: [u8; 4] = [0xAA, 0xA9, 0xA8, 0xB2];

/// `key` for control `i`, or 0 if it's the one the keyboard comes with (that always works).
pub fn unless_default(i: usize, key: u8) -> u8 { if OWN.get(i) == Some(&key) { 0 } else { key } }

/// A key pressed on this computer since the last call, for the ones a window isn't told about (media keys) or can't
/// tell apart (the number pad). Windows only; elsewhere the screen hears them.
#[cfg(windows)]
pub fn computer_key() -> Option<u8> {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    const VKS: [(i32, u8); 40] = [
        (0x7C, 0x68), (0x7D, 0x69), (0x7E, 0x6A), (0x7F, 0x6B), (0x80, 0x6C), (0x81, 0x6D), (0x82, 0x6E), (0x83, 0x6F), (0x84, 0x70), (0x85, 0x71), (0x86, 0x72), (0x87, 0x73),
        (0xAE, 0xAA), (0xAF, 0xA9), (0xAD, 0xA8), (0xB7, 0xB2), (0xB0, 0xAB), (0xB1, 0xAC), (0xB2, 0xAD), (0xB3, 0xAE),
        (0x60, 0x62), (0x61, 0x59), (0x62, 0x5A), (0x63, 0x5B), (0x64, 0x5C), (0x65, 0x5D), (0x66, 0x5E), (0x67, 0x5F), (0x68, 0x60), (0x69, 0x61),
        (0x6A, 0x55), (0x6B, 0x57), (0x6D, 0x56), (0x6E, 0x63), (0x6F, 0x54),
        (0x2C, 0x46), (0x91, 0x47), (0x13, 0x48), (0x5D, 0x65), (0x14, 0x39),
    ];
    let mut got = None;
    for (vk, k) in VKS {                               // all of them every time: reading one also clears it
        if unsafe { GetAsyncKeyState(vk) } != 0 && got.is_none() { got = Some(k); }
    }
    got
}
#[cfg(not(windows))]
pub fn computer_key() -> Option<u8> { None }

/// What the keyboard's own key map has on the knob and the Calculator button.
#[derive(Debug, PartialEq)]
pub struct Found { pub keys: [u8; 6], /// controls that send something the screen can't use (a macro, a shortcut, a layer...)
                   pub unusable: Vec<&'static str> }

/// Sort out the raw key codes for left, right, press and Calculator: one that already is the control's own code needs no
/// key (0). `now`: the choices to keep for what can't be read (next / previous screen).
pub fn sort_out(raw: [u16; 4], now: [u8; 6]) -> Found {
    let mut f = Found { keys: now, unusable: vec![] };
    for i in 0..4 {
        f.keys[i] = 0;
        match u8::try_from(raw[i]).ok().filter(|k| key_name(*k).is_some()) {
            Some(k) => f.keys[i] = unless_default(i, k),
            None => f.unusable.push(ACTIONS[i].1),
        }
    }
    f
}

/// Read them from the connected keyboard (its main layer). None = no answer.
pub fn read_keyboard(kb: &Device, now: [u8; 6]) -> crate::device::Result<Option<Found>> {
    let mut raw = [0u16; 4];
    // the knob is encoder 0 (direction 0 = left, 1 = right); its press is row 6 column 9, Calculator row 7 column 12
    for (i, req) in [[0x14, 0, 0, 0], [0x14, 0, 0, 1], [0x04, 0, 6, 9], [0x04, 0, 7, 12]].iter().enumerate() {
        let Some(k) = keymap_get(kb, req)? else { return Ok(None) };
        raw[i] = k;
    }
    Ok(Some(sort_out(raw, now)))
}

/// Where the screen-link keyboard firmware keeps who gets the knob's own keys (volume, mute) and Calculator: a key map
/// slot with no key on it. 0 = the screen, anything else = only the computer. Calculator + knob press flips it.
const KNOB_MODE: [u8; 3] = [5, 7, 0];

/// Do volume, mute and Calculator go only to the computer? None = no answer. (Always false with the original firmware.)
pub fn computer_mode(kb: &Device) -> crate::device::Result<Option<bool>> {
    let [l, r, c] = KNOB_MODE;
    Ok(keymap_get(kb, &[0x04, l, r, c])?.map(|k| k != 0))
}

/// Give them to the screen. True = the keyboard says it's done.
pub fn use_screen_mode(kb: &Device) -> crate::device::Result<bool> {
    let [l, r, c] = KNOB_MODE;
    kb.via(&kb_req(&[0x05, l, r, c, 0, 0]), 4)?;
    Ok(computer_mode(kb)? == Some(false))
}

/// Do these choices need any of the keys that computer mode keeps from the screen?
pub fn needs_screen_mode(keys: &[u8; 6]) -> bool {
    keys[..4].iter().enumerate().any(|(i, &k)| OWN.contains(&if k == 0 { OWN[i] } else { k }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_codes() {
        assert_eq!(frame_code(0), 0);
        assert_eq!(frame_code(0x6F), 0x6F);
        assert_eq!(frame_code(0xA9), 0x1E9);
        assert_eq!(frame_code(0xB2), 0x592);
        assert!(KEYS.iter().all(|k| from_frame(frame_code(k.0) as u16) == Some(k.0)));       // and back, each its own
    }

    #[test]
    fn heard_keys() {
        assert_eq!(from_name("F20"), Some(0x6F));
        assert_eq!(from_name("Left"), Some(0x50));
        assert_eq!(from_name("7"), Some(0x24));
        assert_eq!(from_name("Copy"), None);
        assert_eq!(unless_default(1, 0xA9), 0);
        assert_eq!(unless_default(0, 0xA9), 0xA9);
        assert_eq!(unless_default(4, 0xA9), 0xA9);
    }

    #[test]
    fn needs_the_knobs_own_keys() {
        assert!(needs_screen_mode(&[0; 6]));
        assert!(needs_screen_mode(&[0x6F, 0x70, 0, 0x71, 0, 0]));       // the press is still Mute
        assert!(!needs_screen_mode(&[0x6F, 0x70, 0x71, 0x72, 0, 0]));
    }

    #[test]
    fn reads_the_key_map() {
        let now = [1, 1, 1, 1, 0x72, 0x73];
        assert_eq!(sort_out([0xAA, 0xA9, 0xA8, 0xB2], now), Found { keys: [0, 0, 0, 0, 0x72, 0x73], unusable: vec![] });
        assert_eq!(sort_out([0x6F, 0x70, 0xA8, 0x7700], now), Found { keys: [0x6F, 0x70, 0, 0, 0x72, 0x73], unusable: vec!["Back"] });
        assert_eq!(sort_out([0xA9, 0xAA, 0, 0xB2], now).keys[..3], [0xA9, 0xAA, 0]);   // the other way round
    }
}

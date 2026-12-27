//! Names for QMK 0.19 keycodes (as used by the ND104 firmware's VIA keymap).

pub fn hid_name(k: u8) -> Option<&'static str> {
    const N: [&str; 0x68] = [
        "", "", "", "", "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T",
        "U", "V", "W", "X", "Y", "Z", "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "Enter", "Esc", "Bksp", "Tab",
        "Space", "-", "=", "[", "]", "\\", "#~", ";", "'", "`", ",", ".", "/", "Caps", "F1", "F2", "F3", "F4", "F5", "F6",
        "F7", "F8", "F9", "F10", "F11", "F12", "PrtSc", "ScrLk", "Pause", "Ins", "Home", "PgUp", "Del", "End", "PgDn",
        "Right", "Left", "Down", "Up", "NumLk", "KP/", "KP*", "KP-", "KP+", "KPEnt", "KP1", "KP2", "KP3", "KP4", "KP5",
        "KP6", "KP7", "KP8", "KP9", "KP0", "KP.", "ISO\\", "Menu", "Power", "KP=",
    ];
    if (k as usize) < N.len() {
        return Some(N[k as usize]);
    }
    Some(match k {
        0xa5 => "SysPwr",
        0xa6 => "Sleep",
        0xa7 => "Wake",
        0xa8 => "Mute",
        0xa9 => "VolUp",
        0xaa => "VolDn",
        0xab => "Next",
        0xac => "Prev",
        0xad => "Stop",
        0xae => "Play",
        0xaf => "MSel",
        0xb0 => "Eject",
        0xb1 => "Mail",
        0xb2 => "Calc",
        0xb3 => "MyPC",
        0xe0 => "LCtrl",
        0xe1 => "LShift",
        0xe2 => "LAlt",
        0xe3 => "LGui",
        0xe4 => "RCtrl",
        0xe5 => "RShift",
        0xe6 => "RAlt",
        0xe7 => "RGui",
        _ => return None,
    })
}

pub fn name(kc: u16) -> String {
    match kc {
        0x0000 => String::new(),
        0x0001 => "▽".into(), // transparent
        0x0002..=0x00ff => hid_name(kc as u8).map(String::from).unwrap_or(format!("0x{kc:02X}")),
        0x5220..=0x523f => format!("MO({})", kc & 0x1f),
        0x5200..=0x521f => format!("TO({})", kc & 0x1f),
        0x5240..=0x525f => format!("DF({})", kc & 0x1f),
        0x5260..=0x527f => format!("TG({})", kc & 0x1f),
        0x7820 => "Light on/off".into(),
        0x7821 => "Effect".into(),
        0x7822 => "RGB RMod".into(),
        0x7823 => "Hue+".into(),
        0x7824 => "Hue-".into(),
        0x7825 => "Sat+".into(),
        0x7826 => "Sat-".into(),
        0x7827 => "Bri+".into(),
        0x7828 => "Bri-".into(),
        0x7829 => "Spd+".into(),
        0x782a => "Spd-".into(),
        0x7013 => "NKRO".into(),
        0x7e35 => "F13".into(),
        0x7e23 => "DynLight".into(),
        0x7e00..=0x7e22 => [
            "MissionCtl", "LaunchPad", "TaskView", "Explorer", "Win mode", "Mac mode", "LampTest", "Sleep", "USB",
            "BT1", "BT2", "BT3", "WinLock", "2.4G", "LCD on/off", "Page+", "Page-", "Siri", "ScrShot", "Cortana",
            "ChgLED", "BattHi", "LCD back", "LCD enter", "KeyDisp", "SOCD U", "SOCD L", "SOCD D", "SOCD R", "SOCD W",
            "SOCD A", "SOCD S", "SOCD D", "Calc mode", "LCD reset",
        ][(kc & 0xff) as usize]
            .into(),
        0x7e00..=0x7eff => format!("KB{:02X}", kc & 0xff),
        _ => format!("0x{kc:04X}"),
    }
}

/// Decode a USB HID consumer usage (e.g. from report id 4).
pub fn consumer_name(u: u16) -> String {
    match u {
        0x00e9 => "Volume Up".into(),
        0x00ea => "Volume Down".into(),
        0x00e2 => "Mute".into(),
        0x00cd => "Play/Pause".into(),
        0x00b5 => "Next Track".into(),
        0x00b6 => "Previous Track".into(),
        0x0192 => "Calculator".into(),
        0x0194 => "My Computer".into(),
        0x018a => "Mail".into(),
        _ => format!("usage 0x{u:04X}"),
    }
}

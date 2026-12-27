//! Decode HID reports from the ND104 into readable text.
use crate::keycodes::{consumer_name, hid_name};

pub fn decode(ep: u8, d: &[u8]) -> String {
    match ep {
        1 if d.len() >= 8 => {
            let mut parts = vec![];
            for (i, m) in ["LCtrl", "LShift", "LAlt", "LGui", "RCtrl", "RShift", "RAlt", "RGui"].iter().enumerate() {
                if d[0] >> i & 1 != 0 {
                    parts.push(m.to_string());
                }
            }
            for &k in &d[2..8] {
                if k != 0 {
                    parts.push(hid_name(k).map(String::from).unwrap_or(format!("0x{k:02X}")));
                }
            }
            format!("keyboard [{}]", parts.join(" + "))
        }
        3 if !d.is_empty() => match d[0] {
            4 if d.len() >= 3 => {
                let u = u16::from_le_bytes([d[1], d[2]]);
                if u == 0 { "consumer [released]".into() } else { format!("consumer [{}]", consumer_name(u)) }
            }
            3 if d.len() >= 3 => format!("system [0x{:04X}]", u16::from_le_bytes([d[1], d[2]])),
            6 => {
                let mut keys = vec![];
                if d.len() > 1 {
                    for (i, m) in ["LCtrl", "LShift", "LAlt", "LGui", "RCtrl", "RShift", "RAlt", "RGui"].iter().enumerate() {
                        if d[1] >> i & 1 != 0 { keys.push(m.to_string()); }
                    }
                }
                for (byte, v) in d.iter().enumerate().skip(2) {
                    for b in 0..8 {
                        if v >> b & 1 != 0 {
                            let k = ((byte - 2) * 8 + b) as u8;
                            keys.push(hid_name(k).map(String::from).unwrap_or(format!("0x{k:02X}")));
                        }
                    }
                }
                format!("nkro [{}]", keys.join(" + "))
            }
            id => format!("ep3 id{id} {}", crate::usb::hex(d)),
        },
        _ => format!("ep{ep} {}", crate::usb::hex(&d[..d.len().min(32)])),
    }
}

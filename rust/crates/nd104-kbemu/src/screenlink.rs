//! Decode the keyboard -> screen UART1 link (frames: A5 cmd 00 len payload checksum).
//! Command meanings from ~/nd104/docs/screen-firmware-notes.md.

#[derive(Default)]
pub struct ScreenLink {
    buf: Vec<u8>,
    pub frames: Vec<(u8, Vec<u8>)>,
    pub battery: Option<u8>,
    pub caps_lock: Option<bool>,
}

impl ScreenLink {
    pub fn feed(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
        loop {
            let Some(start) = self.buf.iter().position(|&b| b == 0xa5) else {
                self.buf.clear();
                return;
            };
            self.buf.drain(..start);
            if self.buf.len() < 4 {
                return;
            }
            let len = u16::from_be_bytes([self.buf[2], self.buf[3]]) as usize;
            if len > 300 {
                self.buf.remove(0);
                continue;
            }
            if self.buf.len() < 5 + len {
                return;
            }
            let cmd = self.buf[1];
            let payload = self.buf[4..4 + len].to_vec();
            self.buf.drain(..5 + len);
            if cmd == 0x35 && payload.len() > 0x17 {
                self.battery = Some(payload[0x0e]);
                self.caps_lock = Some(payload[0x17] & 1 != 0);
            }
            self.frames.push((cmd, payload));
        }
    }
}

pub fn describe(cmd: u8, p: &[u8]) -> String {
    let hex = crate::usb::hex(p);
    match cmd {
        0x35 if p.len() > 0x17 => format!("status: battery {}%, link/charge {:#04x}, caps {}", p[0x0e], p[0x0f], p[0x17] & 1),
        0x3a if p.len() >= 3 => {
            let code = p[2];
            match p[1] {
                0 => format!("key event: {}", crate::keycodes::hid_name(code).unwrap_or("?")),
                1 => format!("consumer event: {}", crate::keycodes::consumer_name(code as u16)),
                t => format!("event type {t}: {hex}"),
            }
        }
        0x38 => format!("time: {hex}"),
        0x39 => format!("menu buttons: {hex}"),
        0xfe => format!("weather: {hex}"),
        0x32 => format!("cmd 32 (power/state?): {hex}"),
        _ => format!("cmd {cmd:#04x}: {hex}"),
    }
}

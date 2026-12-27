//! Linux: MPRIS over D-Bus (busctl) and evdev grabs (needs the ND104 udev rules).
use super::*;
use std::process::Command;

fn busctl(args: &[&str]) -> Option<serde_json::Value> {
    let out = Command::new("busctl").arg("--user").arg("--json=short").args(args).output().ok()?;
    if !out.status.success() { return None; }
    serde_json::from_slice::<serde_json::Value>(&out.stdout).ok().map(|v| v["data"].clone())
}

#[derive(Default)]
pub struct Mpris;

impl Mpris {
    fn players() -> Vec<String> {
        let names = busctl(&["call", "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "ListNames"]);
        let mut v: Vec<String> = names.and_then(|n| n[0].as_array().cloned()).unwrap_or_default().iter()
            .filter_map(|x| x.as_str()).filter(|n| n.starts_with("org.mpris.MediaPlayer2.")).map(String::from).collect();
        v.sort_by_key(|n| !n.to_lowercase().contains("spotify"));
        v
    }
    fn get(p: &str, prop: &str) -> Option<serde_json::Value> {
        busctl(&["get-property", p, "/org/mpris/MediaPlayer2", "org.mpris.MediaPlayer2.Player", prop])
    }
    fn first() -> Option<String> { Self::players().into_iter().next() }
}

impl Media for Mpris {
    fn now(&mut self) -> Option<Track> {
        let mut fallback = None;
        for p in Self::players() {
            let status = Self::get(&p, "PlaybackStatus")?.as_str().unwrap_or("").to_string();
            if status != "Playing" && status != "Paused" { continue; }
            let meta = Self::get(&p, "Metadata").unwrap_or_default();
            let m = |k: &str| meta[k]["data"].clone();
            let artist = match m("xesam:artist") { serde_json::Value::Array(a) => a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", "),
                                                   v => v.as_str().unwrap_or("").to_string() };
            let t = Track {
                title: m("xesam:title").as_str().unwrap_or("").to_string(), artist, playing: status == "Playing",
                pos_s: (Self::get(&p, "Position").and_then(|v| v.as_i64()).unwrap_or(0) / 1_000_000) as u32,
                dur_s: (m("mpris:length").as_i64().unwrap_or(0) / 1_000_000) as u32,
                art: m("mpris:artUrl").as_str().map(|u| Art::Url(u.to_string())).unwrap_or_default(),
            };
            if t.title.is_empty() { continue; }
            if p.to_lowercase().contains("spotify") || t.playing { return Some(t); }
            fallback = fallback.or(Some(t));
        }
        fallback
    }
    fn command(&mut self, cmd: &str) {
        let m = match cmd { "next" => "Next", "previous" => "Previous", _ => "PlayPause" };
        if let Some(p) = Self::first() {
            let _ = Command::new("busctl").args(["--user", "call", &p, "/org/mpris/MediaPlayer2", "org.mpris.MediaPlayer2.Player", m]).output();
        }
    }
    fn shuffle(&mut self) -> Option<bool> { Self::get(&Self::first()?, "Shuffle")?.as_bool() }
    fn set_shuffle(&mut self, on: bool) { self.set("Shuffle", "b", if on { "true" } else { "false" }); }
    fn volume(&mut self) -> Option<f64> { Self::get(&Self::first()?, "Volume")?.as_f64() }
    fn set_volume(&mut self, v: f64) { self.set("Volume", "d", &format!("{v:.3}")); }
}

impl Mpris {
    fn set(&self, prop: &str, sig: &str, val: &str) {
        if let Some(p) = Self::first() {
            let _ = Command::new("busctl").args(["--user", "set-property", &p, "/org/mpris/MediaPlayer2", "org.mpris.MediaPlayer2.Player", prop, sig, val]).output();
        }
    }
}

// ---------------------------------------------------------------- evdev
const EVIOCGRAB: libc::c_ulong = 0x40044590;
const KNOB_NAMES: [&str; 2] = ["UBEST ND104 Consumer Control", "UBEST Keyboard 2.4G dongle Consumer Control"];
const TYPING_NAMES: [&str; 4] = ["UBEST ND104", "UBEST ND104 Keyboard", "UBEST Keyboard 2.4G dongle", "UBEST Keyboard 2.4G dongle Keyboard"];

fn devices(names: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir("/sys/class/input").map(|r| r.flatten().filter_map(|e| {
        let n = e.file_name().to_string_lossy().to_string();
        if !n.starts_with("event") { return None; }
        let name = std::fs::read_to_string(e.path().join("device/name")).ok()?;
        let name = name.trim();
        // over Bluetooth the keyboard is "ND104 BT1" (BT2, BT3: the pairing slot), with the same parts
        let bt = name.strip_prefix("ND104 BT").and_then(|r| r.get(1..)).map(|rest| {
            let usb = format!("UBEST ND104{rest}");
            names.contains(&usb.as_str())
        }).unwrap_or(false);
        (names.contains(&name) || bt).then(|| format!("/dev/input/{n}"))
    }).collect()).unwrap_or_default();
    v.sort();
    v
}

fn open_grab(path: &str) -> Option<i32> {
    let c = std::ffi::CString::new(path).ok()?;
    let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDONLY | libc::O_NONBLOCK) };
    if fd < 0 { return None; }
    if unsafe { libc::ioctl(fd, EVIOCGRAB as _, 1) } != 0 { unsafe { libc::close(fd) }; return None; }
    Some(fd)
}

fn release(fds: &mut Vec<i32>) {
    for fd in fds.drain(..) {
        unsafe { libc::ioctl(fd, EVIOCGRAB as _, 0); libc::close(fd); }
    }
}

#[derive(Default)]
pub struct Evdev { knob: Vec<i32>, typing: Vec<i32>, problem: Option<String>, bt: Option<BtPass>, bt_typing: bool, pass: Option<i32> }

/// Bluetooth: the knob's keys come on the same input as the typing keys ("ND104 BT1 Keyboard"), so it can't simply
/// be grabbed (typing would stop). We grab it and pass every other key straight on through a virtual keyboard.
struct BtPass { input: i32, out: i32 }

const KNOB_CODES: [u16; 7] = [113, 114, 115, 140, 163, 164, 165];   // mute, vol-, vol+, calc (knob press), next, play, prev

fn bt_keyboard() -> Option<String> {
    std::fs::read_dir("/sys/class/input").ok()?.flatten().find_map(|e| {
        let n = e.file_name().to_string_lossy().to_string();
        if !n.starts_with("event") { return None; }
        let name = std::fs::read_to_string(e.path().join("device/name")).ok()?;
        let name = name.trim();
        (name.starts_with("ND104 BT") && name.ends_with(" Keyboard")).then(|| format!("/dev/input/{n}"))
    })
}

fn uinput_keyboard() -> Option<i32> {
    const UI_SET_EVBIT: libc::c_ulong = 0x40045564;
    const UI_SET_KEYBIT: libc::c_ulong = 0x40045565;
    const UI_SET_MSCBIT: libc::c_ulong = 0x40045568;
    const UI_DEV_SETUP: libc::c_ulong = 0x405c5503;
    const UI_DEV_CREATE: libc::c_ulong = 0x5501;
    let path = std::ffi::CString::new("/dev/uinput").ok()?;
    let fd = unsafe { libc::open(path.as_ptr(), libc::O_WRONLY | libc::O_NONBLOCK) };
    if fd < 0 { return None; }
    unsafe {
        for ev in [0u32, 1, 4, 0x14] { libc::ioctl(fd, UI_SET_EVBIT as _, ev as libc::c_ulong); }   // SYN, KEY, MSC, REP
        for k in 1u32..0x2ff { libc::ioctl(fd, UI_SET_KEYBIT as _, k as libc::c_ulong); }
        libc::ioctl(fd, UI_SET_MSCBIT as _, 4 as libc::c_ulong);                                   // MSC_SCAN
        let mut setup = [0u8; 92];
        setup[0..2].copy_from_slice(&5u16.to_ne_bytes());                                          // BUS_BLUETOOTH
        let name = b"Chilkey ND104 passthrough";
        setup[8..8 + name.len()].copy_from_slice(name);
        if libc::ioctl(fd, UI_DEV_SETUP as _, setup.as_ptr()) != 0 || libc::ioctl(fd, UI_DEV_CREATE as _) != 0 { libc::close(fd); return None; }
    }
    Some(fd)
}

impl BtPass {
    fn open() -> Option<BtPass> {
        let input = open_grab(&bt_keyboard()?)?;
        match uinput_keyboard() {
            Some(out) => Some(BtPass { input, out }),
            None => { unsafe { libc::ioctl(input, EVIOCGRAB as _, 0); libc::close(input); } None }   // can't pass keys on: don't take them
        }
    }
}
impl Drop for BtPass {
    fn drop(&mut self) {
        unsafe {
            libc::ioctl(self.input, EVIOCGRAB as _, 0); libc::close(self.input);
            libc::ioctl(self.out, 0x5502 as _); libc::close(self.out);                              // UI_DEV_DESTROY
        }
    }
}

impl Input for Evdev {
    fn grab_knob(&mut self, on: bool) -> bool {
        if !on { release(&mut self.knob); self.bt = None; return true; }
        if std::env::var_os("ND104_NO_GRAB").is_some() { return true; }   // recordings/tests: the knob comes from `remote turn`, the real one stays the user's
        if !self.knob.is_empty() || self.bt.is_some() { return true; }
        self.knob = devices(&KNOB_NAMES).iter().filter_map(|d| open_grab(d)).collect();
        // the knob talks over Bluetooth when the keyboard is in Bluetooth mode, even with the cable in (the cable
        // then only carries the screen): hold that one too whenever it's there
        if bt_keyboard().is_some() { self.bt = BtPass::open(); }
        if self.knob.is_empty() && self.bt.is_none() { self.problem = Some("knob not reachable (Setup → permissions)".into()); }
        !self.knob.is_empty() || self.bt.is_some()
    }
    fn grab_typing(&mut self, on: bool) -> bool {
        if !on { release(&mut self.typing); self.bt_typing = false; return true; }
        if std::env::var_os("ND104_NO_GRAB").is_some() { self.bt_typing = on; return true; }   // recordings/tests: keys come from `remote key`, the real keyboard stays free
        if self.bt.is_some() { self.bt_typing = true; return true; }                               // Bluetooth: same input as the knob
        if !self.typing.is_empty() { return true; }
        self.typing = devices(&TYPING_NAMES).iter().filter_map(|d| open_grab(d)).collect();   // dongle inputs may be skipped
        if self.typing.is_empty() { self.problem = Some("typing keys not reachable (Setup → permissions)".into()); }
        !self.typing.is_empty()
    }
    fn knob_held(&self) -> bool { !self.knob.is_empty() || self.bt.is_some() }
    fn typing_held(&self) -> bool { !self.typing.is_empty() || self.bt_typing }
    fn poll(&mut self, timeout: std::time::Duration) -> Vec<KeyEvent> {
        let mut all: Vec<(i32, Source)> = self.knob.iter().map(|f| (*f, Source::Knob)).chain(self.typing.iter().map(|f| (*f, Source::Typing))).collect();
        let bt_fd = self.bt.as_ref().map(|b| b.input);
        if let Some(fd) = bt_fd { all.push((fd, Source::Knob)); }
        if all.is_empty() { std::thread::sleep(timeout); return vec![]; }
        let mut pfds: Vec<libc::pollfd> = all.iter().map(|(fd, _)| libc::pollfd { fd: *fd, events: libc::POLLIN, revents: 0 }).collect();
        let n = unsafe { libc::poll(pfds.as_mut_ptr(), pfds.len() as _, timeout.as_millis() as i32) };
        let mut out = Vec::new();
        if n <= 0 { return out; }
        let mut dead = false;
        for (i, p) in pfds.iter().enumerate() {
            if p.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 { dead = true; continue; }
            if p.revents & libc::POLLIN == 0 { continue; }
            let mut buf = [0u8; 24 * 32];
            let r = unsafe { libc::read(p.fd, buf.as_mut_ptr() as *mut _, buf.len()) };
            if r <= 0 { continue; }
            let from_bt = Some(p.fd) == bt_fd;
            for ev in buf[..r as usize].chunks_exact(24) {
                let typ = u16::from_ne_bytes([ev[16], ev[17]]);
                let code = u16::from_ne_bytes([ev[18], ev[19]]);
                let value = i32::from_ne_bytes([ev[20], ev[21], ev[22], ev[23]]);
                if from_bt {
                    // the knob's keys (and, in typing mode, every key) are ours; everything else goes straight on
                    if typ == 1 && KNOB_CODES.contains(&code) { out.push(KeyEvent { source: Source::Knob, code, value }); continue; }
                    if typ == 1 && self.bt_typing { out.push(KeyEvent { source: Source::Typing, code, value }); continue; }
                    if let Some(b) = &self.bt { unsafe { libc::write(b.out, ev.as_ptr() as *const _, 24); } }
                    continue;
                }
                if typ == 1 { out.push(KeyEvent { source: all[i].1, code, value }); }
            }
        }
        if dead { release(&mut self.knob); release(&mut self.typing); self.bt = None; self.bt_typing = false; }   // gone: grab again later
        out
    }
    fn problem(&self) -> Option<String> { self.problem.clone() }
    fn can_pass(&mut self) -> bool {
        if self.bt.is_some() { return true; }
        if self.pass.is_none() { self.pass = uinput_keyboard(); }
        self.pass.is_some()
    }
    fn pass_key(&mut self, code: u16, value: i32) -> bool {
        let fd = match &self.bt {
            Some(b) => b.out,                                                       // Bluetooth already has one
            None => { if self.pass.is_none() { self.pass = uinput_keyboard(); } match self.pass { Some(f) => f, None => return false } }
        };
        let ev = |typ: u16, code: u16, value: i32| { let mut e = [0u8; 24]; e[16..18].copy_from_slice(&typ.to_ne_bytes()); e[18..20].copy_from_slice(&code.to_ne_bytes()); e[20..24].copy_from_slice(&value.to_ne_bytes()); e };
        for e in [ev(1, code, value), ev(0, 0, 0)] { unsafe { libc::write(fd, e.as_ptr() as *const _, 24); } }   // the key, then SYN_REPORT
        true
    }
}

impl Drop for Evdev { fn drop(&mut self) { release(&mut self.knob); release(&mut self.typing); if let Some(f) = self.pass.take() { unsafe { libc::ioctl(f, 0x5502 as _); libc::close(f); } } } }

/// Count keystrokes for typing stats (read-only, never grabs, never records which key).
pub fn count_keys(counter: &'static std::sync::atomic::AtomicU64) {
    std::thread::spawn(move || loop {
        let fds: Vec<i32> = devices(&TYPING_NAMES).iter().filter_map(|d| {
            let c = std::ffi::CString::new(d.as_str()).ok()?;
            let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDONLY) };
            (fd >= 0).then_some(fd)
        }).collect();
        if fds.is_empty() { std::thread::sleep(std::time::Duration::from_secs(30)); continue; }
        let mut pfds: Vec<libc::pollfd> = fds.iter().map(|fd| libc::pollfd { fd: *fd, events: libc::POLLIN, revents: 0 }).collect();
        'read: loop {
            if unsafe { libc::poll(pfds.as_mut_ptr(), pfds.len() as _, 60_000) } < 0 { break; }
            for p in &pfds {
                if p.revents & (libc::POLLERR | libc::POLLHUP) != 0 { break 'read; }
                if p.revents & libc::POLLIN == 0 { continue; }
                let mut buf = [0u8; 24 * 16];
                let r = unsafe { libc::read(p.fd, buf.as_mut_ptr() as *mut _, buf.len()) };
                if r <= 0 { break 'read; }
                for ev in buf[..r as usize].chunks_exact(24) {
                    if u16::from_ne_bytes([ev[16], ev[17]]) == 1 && i32::from_ne_bytes([ev[20], ev[21], ev[22], ev[23]]) == 1 {
                        counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                }
            }
        }
        for fd in fds { unsafe { libc::close(fd); } }
    });
}

pub fn autostart(exe: &std::path::Path, on: bool) -> std::io::Result<String> {
    let dir = nd104_core::paths::config_dir().parent().unwrap().join("systemd/user");
    std::fs::create_dir_all(&dir)?;
    let unit = dir.join("nd104.service");
    if on {
        std::fs::write(&unit, format!("[Unit]\nDescription=Chilkey ND104 screen sync (time, weather, widgets)\nAfter=graphical-session.target\n\n\
            [Service]\nExecStart={} daemon\nRestart=on-failure\nRestartSec=5\n\n[Install]\nWantedBy=default.target\n", exe.display()))?;
        Command::new("systemctl").args(["--user", "daemon-reload"]).status()?;
        Command::new("systemctl").args(["--user", "enable", "--now", "nd104"]).status()?;
    } else {
        Command::new("systemctl").args(["--user", "disable", "--now", "nd104"]).status()?;
    }
    Ok(unit.display().to_string())
}

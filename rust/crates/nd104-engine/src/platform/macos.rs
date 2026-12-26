//! macOS: Spotify through its AppleScript dictionary; knob/typing capture with a Quartz event tap
//! (needs System Settings → Privacy & Security → Accessibility for ND104); autostart via a LaunchAgent.
use super::*;
use std::ffi::{c_void, CString};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

fn osa(script: &str) -> String {
    Command::new("osascript").args(["-e", script]).output().ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

pub struct SpotifyScript;

impl Media for SpotifyScript {
    fn now(&mut self) -> Option<Track> {
        let r = osa(r#"if application "Spotify" is running then
            tell application "Spotify"
              if player state is stopped then return ""
              set t to current track
              return (name of t) & "\n" & (artist of t) & "\n" & (player state as string) & "\n" & (player position as integer) & "\n" & ((duration of t) div 1000) & "\n" & (artwork url of t)
            end tell
          end if"#);
        let p: Vec<&str> = r.lines().collect();
        if p.len() < 5 || p[0].is_empty() { return None; }
        Some(Track { title: p[0].into(), artist: p[1].into(), playing: p[2] == "playing", pos_s: p[3].parse().unwrap_or(0),
                     dur_s: p[4].parse().unwrap_or(0), art: p.get(5).filter(|u| u.starts_with("http")).map(|u| Art::Url(u.to_string())).unwrap_or_default() })
    }
    fn command(&mut self, cmd: &str) {
        let c = match cmd { "next" => "next track", "previous" => "previous track", _ => "playpause" };
        osa(&format!("tell application \"Spotify\" to {c}"));
    }
    fn shuffle(&mut self) -> Option<bool> {
        match osa("tell application \"Spotify\" to shuffling").as_str() { "true" => Some(true), "false" => Some(false), _ => None }
    }
    fn set_shuffle(&mut self, on: bool) { osa(&format!("tell application \"Spotify\" to set shuffling to {on}")); }
    fn volume(&mut self) -> Option<f64> { osa("tell application \"Spotify\" to sound volume").parse::<f64>().ok().map(|v| v / 100.0) }
    fn set_volume(&mut self, v: f64) { osa(&format!("tell application \"Spotify\" to set sound volume to {}", (v * 100.0).round() as i32)); }
}

// ---------------------------------------------------------------- event tap (raw Quartz / AppKit FFI)
type Ref = *mut c_void;
#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn CGEventTapCreate(tap: u32, place: u32, options: u32, mask: u64,
                        cb: extern "C" fn(Ref, u32, Ref, *mut c_void) -> Ref, user: *mut c_void) -> Ref;
    fn CGEventTapEnable(tap: Ref, enable: bool);
    fn CGEventGetIntegerValueField(e: Ref, field: u32) -> i64;
    fn AXIsProcessTrusted() -> bool;
}
#[link(name = "AppKit", kind = "framework")]
extern "C" {}
extern "C" {
    fn objc_getClass(name: *const i8) -> Ref;
    fn sel_registerName(name: *const i8) -> Ref;
    fn objc_msgSend();
}
use core_foundation_sys::runloop::{CFRunLoopAddSource, CFRunLoopGetCurrent, CFRunLoopRun, kCFRunLoopCommonModes};
use core_foundation_sys::mach_port::CFMachPortCreateRunLoopSource;

static KNOB: AtomicBool = AtomicBool::new(false);
static TYPING: AtomicBool = AtomicBool::new(false);
static TX: OnceLock<crossbeam_channel::Sender<KeyEvent>> = OnceLock::new();
static TAP: OnceLock<usize> = OnceLock::new();
pub static COUNTER: OnceLock<&'static std::sync::atomic::AtomicU64> = OnceLock::new();

/// Media key type from an NSSystemDefined event (NSEvent.data1 >> 16), plus down/up.
unsafe fn media_key(e: Ref) -> Option<(i64, bool)> {
    let cls = objc_getClass(CString::new("NSEvent").unwrap().as_ptr());
    let with: extern "C" fn(Ref, Ref, Ref) -> Ref = std::mem::transmute(objc_msgSend as *const ());
    let ns = with(cls, sel_registerName(CString::new("eventWithCGEvent:").unwrap().as_ptr()), e);
    if ns.is_null() { return None; }
    let get: extern "C" fn(Ref, Ref) -> i64 = std::mem::transmute(objc_msgSend as *const ());
    if get(ns, sel_registerName(CString::new("subtype").unwrap().as_ptr())) != 8 { return None; }
    let d = get(ns, sel_registerName(CString::new("data1").unwrap().as_ptr()));
    Some(((d >> 16) & 0xFF, ((d >> 8) & 0xFF) == 0x0A))
}

/// macOS virtual key code -> evdev code
fn mac_to_evdev(k: i64) -> Option<u16> {
    const T: [(i64, u16); 52] = [(0, 30), (1, 31), (2, 32), (3, 33), (4, 35), (5, 34), (6, 44), (7, 45), (8, 46), (9, 47), (11, 48),
        (12, 16), (13, 17), (14, 18), (15, 19), (16, 21), (17, 20), (18, 2), (19, 3), (20, 4), (21, 5), (22, 7), (23, 6), (24, 13),
        (25, 10), (26, 8), (27, 12), (28, 9), (29, 11), (30, 27), (31, 24), (32, 22), (33, 26), (34, 23), (35, 25), (36, 28),
        (37, 38), (38, 36), (39, 40), (40, 37), (41, 39), (42, 43), (43, 51), (44, 53), (45, 49), (46, 50), (47, 52), (48, 15),
        (49, 57), (50, 41), (51, 14), (53, 1)];
    T.iter().find(|x| x.0 == k).map(|x| x.1).or(match k { 56 => Some(KEY_LSHIFT), 60 => Some(KEY_RSHIFT), 59 => Some(KEY_LCTRL),
        117 => Some(KEY_DELETE), 126 => Some(KEY_UP), 125 => Some(KEY_DOWN), 123 => Some(KEY_LEFT), 124 => Some(KEY_RIGHT), _ => None })
}

extern "C" fn callback(_p: Ref, typ: u32, e: Ref, _u: *mut c_void) -> Ref {
    unsafe {
        if typ == 0xFFFFFFFE || typ == 0xFFFFFFFF {                  // tap disabled by timeout: re-enable
            if let Some(t) = TAP.get() { CGEventTapEnable(*t as Ref, true); }
            return e;
        }
        let send = |source, code, down: bool| { if let Some(tx) = TX.get() { let _ = tx.send(KeyEvent { source, code, value: down as i32 }); } };
        if typ == 14 && KNOB.load(Ordering::Relaxed) {
            if let Some((key, down)) = media_key(e) {
                let code = match key { 0 => KEY_VOLUMEUP, 1 => KEY_VOLUMEDOWN, 7 => KEY_MUTE, 16 => KEY_PLAYPAUSE, 17 => KEY_NEXTSONG, 18 => KEY_PREVIOUSSONG, _ => 0 };
                if code != 0 { send(Source::Knob, code, down); return std::ptr::null_mut(); }
            }
        }
        if typ == 10 { if let Some(c) = COUNTER.get() { c.fetch_add(1, Ordering::Relaxed); } }
        if (typ == 10 || typ == 11) && TYPING.load(Ordering::Relaxed) {
            if let Some(c) = mac_to_evdev(CGEventGetIntegerValueField(e, 9)) { send(Source::Typing, c, typ == 10); }
            return std::ptr::null_mut();
        }
    }
    e
}

pub struct Tap { rx: crossbeam_channel::Receiver<KeyEvent>, ok: bool }

impl Tap {
    pub fn start() -> Tap {
        let (tx, rx) = crossbeam_channel::unbounded();
        let _ = TX.set(tx);
        let ok = unsafe { AXIsProcessTrusted() };
        std::thread::spawn(|| unsafe {
            let mask = (1u64 << 10) | (1u64 << 11) | (1u64 << 14);  // keyDown, keyUp, system-defined (media keys)
            let tap = CGEventTapCreate(1, 0, 0, mask, callback, std::ptr::null_mut());
            if tap.is_null() { return; }
            let _ = TAP.set(tap as usize);
            let src = CFMachPortCreateRunLoopSource(std::ptr::null(), tap as _, 0);
            CFRunLoopAddSource(CFRunLoopGetCurrent(), src, kCFRunLoopCommonModes);
            CGEventTapEnable(tap, true);
            CFRunLoopRun();
        });
        Tap { rx, ok }
    }
}

impl Input for Tap {
    fn grab_knob(&mut self, on: bool) -> bool { KNOB.store(on, Ordering::Relaxed); self.ok }
    fn grab_typing(&mut self, on: bool) -> bool { TYPING.store(on, Ordering::Relaxed); self.ok }
    fn knob_held(&self) -> bool { KNOB.load(Ordering::Relaxed) }
    fn typing_held(&self) -> bool { TYPING.load(Ordering::Relaxed) }
    fn poll(&mut self, timeout: std::time::Duration) -> Vec<KeyEvent> {
        let mut v: Vec<KeyEvent> = self.rx.recv_timeout(timeout).into_iter().collect();
        v.extend(self.rx.try_iter());
        v
    }
    fn problem(&self) -> Option<String> {
        (!self.ok).then(|| "allow ND104 in System Settings → Privacy & Security → Accessibility (knob and typing)".into())
    }
}

pub fn autostart(exe: &std::path::Path, on: bool) -> std::io::Result<String> {
    let dir = directories::BaseDirs::new().map(|b| b.home_dir().join("Library/LaunchAgents")).unwrap_or_default();
    std::fs::create_dir_all(&dir)?;
    let plist = dir.join("com.nd104.engine.plist");
    if on {
        std::fs::write(&plist, format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict><key>Label</key><string>com.nd104.engine</string>
<key>ProgramArguments</key><array><string>{}</string><string>daemon</string></array>
<key>RunAtLoad</key><true/><key>KeepAlive</key><true/></dict></plist>"#, exe.display()))?;
        Command::new("launchctl").args(["load", "-w"]).arg(&plist).status()?;
    } else {
        Command::new("launchctl").args(["unload", "-w"]).arg(&plist).status()?;
        let _ = std::fs::remove_file(&plist);
    }
    Ok(plist.display().to_string())
}

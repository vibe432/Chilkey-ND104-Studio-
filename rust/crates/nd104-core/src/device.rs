//! USB HID access to the keyboard and the screen, the same on Linux, Windows and macOS (hidapi).
use crate::frames::{self, KB_REPORT, NP_CMD, SCREEN_REPORT};
use hidapi::{HidApi, HidDevice};
use parking_lot::ReentrantMutex;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

pub const KEYBOARD_ID: (u16, u16) = (0x6D67, 0x016C);
pub const DONGLE_ID: (u16, u16) = (0x6D66, 0x8572);
pub const SCREEN_ID: (u16, u16) = (0x5542, 0x0001);
pub const SCREEN_DFU_ID: (u16, u16) = (0x5542, 0x1000);
const VENDOR_USAGE_PAGE: u16 = 0xFF60;
const VENDOR_USAGE: u16 = 0x61;

#[derive(Debug, thiserror::Error)]
pub enum DeviceError {
    #[error("{0} not found (is it plugged in by USB?)")]
    NotFound(&'static str),
    #[error("cannot open the {0}: {1} (permissions: Chilkey ND104 Studio → Setup)")]
    Open(&'static str, String),
    #[error("USB error: {0}")]
    Hid(#[from] hidapi::HidError),
    #[error(transparent)]
    Frame(#[from] frames::A5InFrame),
    #[error("the {0} disconnected (cable pulled or wireless link lost)")]
    Gone(&'static str),
    #[error("{0} bytes is too long for the keyboard's link (19 at most)")]
    TooLong(usize),
}

pub type Result<T> = std::result::Result<T, DeviceError>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// Keyboard vendor interface (32-byte reports, 0x1C frames). Also carries screen commands.
    Keyboard,
    /// The screen's own USB interface (64-byte reports, bare A5 frames). Big transfers (pictures).
    Screen,
}

/// One request/reply exchange at a time: across the threads of this program, and (through a lock file that
/// Studio takes too) across programs, so a screenshot never reads the engine's replies or the other way round.
pub struct LinkLock { m: ReentrantMutex<std::cell::Cell<u32>>, file: Option<std::fs::File> }
pub struct LinkGuard<'a> { g: parking_lot::ReentrantMutexGuard<'a, std::cell::Cell<u32>>, file: Option<&'a std::fs::File> }

impl LinkLock {
    pub fn lock(&self) -> LinkGuard<'_> {
        let g = self.m.lock();
        let depth = g.get();
        if depth == 0 { if let Some(f) = &self.file { let _ = f.lock(); } }   // outermost: take the shared file lock
        g.set(depth + 1);
        LinkGuard { g, file: self.file.as_ref() }
    }
}
impl Drop for LinkGuard<'_> {
    fn drop(&mut self) {
        let depth = self.g.get() - 1;
        self.g.set(depth);
        if depth == 0 { if let Some(f) = self.file { let _ = f.unlock(); } }
    }
}
// The guard is only ever used on the thread that took it.
unsafe impl Sync for LinkLock {}

pub fn link_lock() -> &'static LinkLock {
    static L: OnceLock<LinkLock> = OnceLock::new();
    L.get_or_init(|| {
        let dir = crate::paths::config_dir();
        let _ = std::fs::create_dir_all(&dir);
        let file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join("link.lock")).ok();
        LinkLock { m: ReentrantMutex::new(std::cell::Cell::new(0)), file }
    })
}

fn api() -> &'static parking_lot::Mutex<HidApi> {
    static A: OnceLock<parking_lot::Mutex<HidApi>> = OnceLock::new();
    A.get_or_init(|| parking_lot::Mutex::new(HidApi::new().expect("HID subsystem unavailable")))
}

/// When the HID device list was last read. Reading it walks every HID device on the computer (~35-60 ms here), and
/// every open did that: a screen command sent the usual way cost ~170 ms instead of ~7 ms. Now the list is read
/// again only when it's older than 2 s, or at once when opening a listed device fails (unplugged, link changed).
static SCANNED: parking_lot::Mutex<Option<Instant>> = parking_lot::Mutex::new(None);

fn refresh(a: &mut HidApi) {
    let mut t = SCANNED.lock();
    if t.is_none_or(|t| t.elapsed() >= Duration::from_secs(2)) {
        let _ = a.refresh_devices();
        *t = Some(Instant::now());
    }
}

/// Forget the device list: the next lookup reads it again (after an open failed).
fn rescan_soon() { *SCANNED.lock() = None; }

/// The keyboard paired over Bluetooth ("ND104 BT1"...): its vendor channel (usage page 0xFF60).
fn find_bluetooth() -> Option<std::ffi::CString> {
    let mut a = api().lock();
    refresh(&mut a);
    let found = a.device_list()
        .find(|d| d.usage_page() == VENDOR_USAGE_PAGE && matches!(d.bus_type(), hidapi::BusType::Bluetooth)   // (the USB keyboard is "ND104" too)
            && d.product_string().is_some_and(|p| p.starts_with("ND104")) && d.vendor_id() != SCREEN_ID.0)
        .map(|d| d.path().to_owned());
    found
}

impl Device {
    /// Connected over Bluetooth (no screen link, small and slow pieces).
    pub fn is_bluetooth(&self) -> bool { self.rid != 0 }
    /// The emulated keyboard (Studio's emulator or showcase), not a real one.
    pub fn is_emulated(&self) -> bool { matches!(self.dev, Backend::Emu(_)) }
    /// How long to wait for a reply: Bluetooth answers in 50-500 ms (measured), the cable in a few ms.
    // (the emulator, like Bluetooth, can take longer than a cable: a reply that comes after the wait is over would be
    // taken as the NEXT command's answer)
    fn reply_wait(&self) -> Duration { if self.is_bluetooth() || matches!(self.dev, Backend::Emu(_)) { Duration::from_millis(1500) } else { Duration::from_millis(500) } }
    /// The biggest screen command that fits one report on this link.
    pub fn max_payload(&self) -> usize { match self.link { Link::Keyboard => frames::KB_MAX_PAYLOAD, Link::Screen => frames::SCREEN_MAX_PAYLOAD } }
    /// The screen's own USB link if it's there, otherwise the keyboard (USB, dongle or Bluetooth), which forwards.
    pub fn screen_or_keyboard() -> Result<Device> { Device::screen().or_else(|_| Device::keyboard()) }
}

fn find(id: (u16, u16)) -> Option<std::ffi::CString> {
    let mut a = api().lock();
    refresh(&mut a);
    let found = a
        .device_list()
        .find(|d| {
            d.vendor_id() == id.0
                && d.product_id() == id.1
                && !matches!(d.bus_type(), hidapi::BusType::Bluetooth)   // over Bluetooth the keyboard has its USB id too
                && d.usage_page() == VENDOR_USAGE_PAGE
                && d.usage() == VENDOR_USAGE
        })
        .map(|d| d.path().to_owned());
    found
}

pub fn keyboard_present() -> bool {
    if emu::target_is_emulator() {
        return emu::status().is_some_and(|(plugged, configured)| plugged && configured);
    }
    find(KEYBOARD_ID).is_some() || find_bluetooth().is_some() || find(DONGLE_ID).is_some()
}

/// Which way the keyboard is reached right now: "cable", "bluetooth", "2.4G", "emulator" or "" (not there).
/// Same order as `Device::open`.
pub fn keyboard_link() -> &'static str {
    if emu::target_is_emulator() { return if keyboard_present() { "emulator" } else { "" }; }
    if std::env::var("ND104_LINK").is_ok_and(|v| v == "bluetooth") { return if find_bluetooth().is_some() { "bluetooth" } else { "" }; }
    if find(KEYBOARD_ID).is_some() { "cable" } else if find_bluetooth().is_some() { "bluetooth" } else if find(DONGLE_ID).is_some() { "2.4G" } else { "" }
}

pub fn screen_present() -> bool {
    if std::env::var("ND104_LINK").is_ok_and(|v| v == "bluetooth") { return false; }
    if emu::target_is_emulator() {
        return false;
    }
    find(SCREEN_ID).is_some()
}

/// Talking to the emulator instead of a real keyboard.
pub mod emu {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::sync::mpsc::{channel, Receiver};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    pub const DEFAULT_PORT: u16 = 47104;

    /// The showcase emulator's link (Studio's Showcase page).
    pub const SHOWCASE_PORT: u16 = 47105;

    fn port() -> u16 {
        std::env::var("ND104_EMU_PORT").ok().and_then(|p| p.parse().ok())
            .unwrap_or(if target_is_showcase() { SHOWCASE_PORT } else { DEFAULT_PORT })
    }

    fn target_file() -> std::path::PathBuf {
        crate::paths::config_dir().join("target")
    }

    /// Target = emulator? $ND104_TARGET=emulator|keyboard wins, else the `target` file Studio writes.
    /// Read at most once a second (the engine asks on every device open).
    pub fn target_is_emulator() -> bool {
        if let Ok(t) = std::env::var("ND104_TARGET") {
            return t.eq_ignore_ascii_case("emulator");
        }
        static CACHE: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
        let mut c = CACHE.lock().unwrap();
        if let Some((t, v)) = *c {
            if t.elapsed() < Duration::from_secs(1) {
                return v;
            }
        }
        let v = std::fs::read_to_string(target_file()).map(|s| matches!(s.trim(), "emulator" | "showcase")).unwrap_or(false);
        *c = Some((Instant::now(), v));
        v
    }

    /// Target = the showcase emulator (Studio's Showcase page, its own link port)?
    pub fn target_is_showcase() -> bool {
        if std::env::var("ND104_TARGET").is_ok() { return false; }
        static CACHE: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
        let mut c = CACHE.lock().unwrap();
        if let Some((t, v)) = *c { if t.elapsed() < Duration::from_secs(1) { return v; } }
        let v = std::fs::read_to_string(target_file()).map(|s| s.trim() == "showcase").unwrap_or(false);
        *c = Some((Instant::now(), v));
        v
    }

    /// Point every program at the showcase emulator (true) or back at the real keyboard (false).
    pub fn set_target_showcase(on: bool) -> std::io::Result<()> {
        let f = target_file();
        if let Some(d) = f.parent() { std::fs::create_dir_all(d)?; }
        std::fs::write(&f, if on { "showcase\n" } else { "keyboard\n" })
    }

    /// Switch every program (Studio, the engine) between the real keyboard and the emulator.
    pub fn set_target(emulator: bool) -> std::io::Result<()> {
        let f = target_file();
        if let Some(d) = f.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(&f, if emulator { "emulator\n" } else { "keyboard\n" })
    }

    fn frame(kind: u8, data: &[u8]) -> Vec<u8> {
        let mut b = vec![kind];
        b.extend_from_slice(&(data.len() as u16).to_le_bytes());
        b.extend_from_slice(data);
        b
    }

    fn read_frame(s: &mut impl Read) -> std::io::Result<(u8, Vec<u8>)> {
        let mut h = [0u8; 3];
        s.read_exact(&mut h)?;
        let mut d = vec![0u8; u16::from_le_bytes([h[1], h[2]]) as usize];
        s.read_exact(&mut d)?;
        Ok((h[0], d))
    }

    /// Is an emulator running, and is its virtual cable plugged in / USB configured?
    pub fn status() -> Option<(bool, bool)> {
        let mut s = TcpStream::connect_timeout(&([127, 0, 0, 1], port()).into(), Duration::from_millis(200)).ok()?;
        s.set_read_timeout(Some(Duration::from_millis(500))).ok()?;
        s.write_all(&frame(2, &[])).ok()?;
        loop {
            let (k, d) = read_frame(&mut s).ok()?;
            if k == 2 && d.len() >= 2 {
                return Some((d[0] != 0, d[1] != 0));
            }
        }
    }

    /// One open "device": a connection to the emulator; IN reports arrive on a channel.
    pub struct Conn {
        w: Mutex<TcpStream>,
        rx: Mutex<Receiver<Vec<u8>>>,
        /// The emulator closed this connection (virtual cable pulled, keyboard reset or closed): like a real
        /// unplugged device, every write fails from then on.
        gone: std::sync::Arc<std::sync::atomic::AtomicBool>,
    }

    impl Conn {
        pub fn connect() -> Option<Conn> {
            match status() {
                Some((true, true)) => {}
                _ => return None, // no emulator, or its cable is unplugged / keyboard not up
            }
            let s = TcpStream::connect_timeout(&([127, 0, 0, 1], port()).into(), Duration::from_millis(200)).ok()?;
            let _ = s.set_nodelay(true);
            let mut r = s.try_clone().ok()?;
            let (tx, rx) = channel();
            let gone = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let g = gone.clone();
            std::thread::spawn(move || {
                while let Ok((k, d)) = read_frame(&mut r) {
                    if k == 1 && tx.send(d).is_err() {
                        break;
                    }
                }
                g.store(true, std::sync::atomic::Ordering::Relaxed);
            });
            Some(Conn { w: Mutex::new(s), rx: Mutex::new(rx), gone })
        }

        pub fn write(&self, report: &[u8]) -> std::io::Result<()> {
            if self.gone.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(std::io::Error::new(std::io::ErrorKind::NotConnected, "unplugged"));
            }
            self.w.lock().unwrap().write_all(&frame(1, report))
        }

        pub fn read(&self, timeout: Duration) -> Option<Vec<u8>> {
            let rx = self.rx.lock().unwrap();
            if timeout.is_zero() {
                rx.try_recv().ok()
            } else {
                rx.recv_timeout(timeout).ok()
            }
        }
    }

    impl Drop for Conn {
        fn drop(&mut self) {
            let _ = self.w.lock().map(|s| s.shutdown(std::net::Shutdown::Both));
        }
    }
}

/// Is the screen waiting in update (DFU) mode? Uses the plain USB device list, not HID.
#[deprecated(note = "use flash::screen_in_dfu")]
pub fn screen_in_dfu_hid() -> bool {
    let a = api().lock();
    let found = a.device_list().any(|d| (d.vendor_id(), d.product_id()) == SCREEN_DFU_ID);
    found
}

/// Where Device goes: the real keyboard over USB (hidapi), or the emulated one inside Chilkey ND104
/// Studio's Emulator page / kbemu-gui (local TCP link, same 32-byte vendor reports).
enum Backend {
    Hid(HidDevice),
    Emu(emu::Conn),
}

pub struct Device {
    dev: Backend,
    pub link: Link,
    /// HID report ID on the wire: 0 over USB, 2 over Bluetooth (the keyboard's vendor channel is report 2 there)
    rid: u8,
}

impl Device {
    pub fn open(link: Link) -> Result<Device> { Self::open_inner(link, false) }

    fn open_inner(link: Link, rescanned: bool) -> Result<Device> {
        if emu::target_is_emulator() {
            // the emulated screen has no USB port of its own: everything goes through the keyboard link
            return match link {
                Link::Keyboard => {
                    let c = emu::Conn::connect().ok_or(DeviceError::NotFound("emulated keyboard (Studio → Emulator page, or kbemu-gui)"))?;
                    let d = Device { dev: Backend::Emu(c), link, rid: 0 };
                    d.drain();
                    Ok(d)
                }
                Link::Screen => Err(DeviceError::NotFound("screen (the emulated screen is reached through the keyboard)")),
            };
        }
        // ND104_LINK=bluetooth (tests): only the Bluetooth link, as if no cable were plugged in (no screen USB either)
        if std::env::var("ND104_LINK").is_ok_and(|v| v == "bluetooth") {
            return match link {
                Link::Keyboard => {
                    let p = find_bluetooth().ok_or(DeviceError::NotFound("keyboard over Bluetooth"))?;
                    let dev = api().lock().open_path(&p).map_err(|e| DeviceError::Open("keyboard", e.to_string()))?;
                    let d = Device { dev: Backend::Hid(dev), link, rid: 2 };
                    d.drain();
                    Ok(d)
                }
                Link::Screen => Err(DeviceError::NotFound("screen (testing Bluetooth only)")),
            };
        }
        let (path, what, rid) = match link {
            // USB cable, then Bluetooth, then the 2.4G dongle. The dongle stays plugged in (and listed) while the
            // keyboard is on Bluetooth, with nothing behind it; a Bluetooth device only exists while connected.
            Link::Keyboard => match find(KEYBOARD_ID) {
                Some(p) => (Some(p), "keyboard", 0),
                None => match find_bluetooth() {
                    Some(p) => (Some(p), "keyboard", 2),
                    None => (find(DONGLE_ID), "keyboard", 0),
                },
            },
            Link::Screen => (find(SCREEN_ID), "screen", 0),
        };
        // not in the list (at most 2 s old: something plugged in since is found on the next read)
        let path = path.ok_or(DeviceError::NotFound(what))?;
        // (the HID lock must be released before a retry: a guard in the match head lives through its arms, and the retry
        // takes the same lock again, which hung the engine after a cable replug)
        let opened = api().lock().open_path(&path);
        let dev = match opened {
            Ok(d) => d,
            // listed but gone (unplugged, or the keyboard moved to another link): read the list again, once
            Err(_) if !rescanned => { rescan_soon(); return Self::open_inner(link, true); }
            Err(e) => return Err(DeviceError::Open(what, e.to_string())),
        };
        let d = Device { dev: Backend::Hid(dev), link, rid };
        d.drain();
        Ok(d)
    }

    pub fn keyboard() -> Result<Device> { Self::open(Link::Keyboard) }
    pub fn screen() -> Result<Device> { Self::open(Link::Screen) }

    fn report_size(&self) -> usize {
        match self.link { Link::Keyboard => KB_REPORT, Link::Screen => SCREEN_REPORT }
    }

    /// Write one report (report ID 0 over USB, 2 over Bluetooth).
    pub fn write(&self, data: &[u8]) -> Result<()> {
        let mut buf = vec![0u8; self.report_size() + 1];
        buf[0] = self.rid;
        buf[1..1 + data.len()].copy_from_slice(data);
        match &self.dev {
            Backend::Hid(d) => { d.write(&buf)?; }
            Backend::Emu(c) => c.write(&buf[1..]).map_err(|_| DeviceError::Gone("emulated keyboard"))?,
        }
        Ok(())
    }

    pub fn read(&self, timeout: Duration) -> Option<Vec<u8>> {
        let dev = match &self.dev {
            Backend::Hid(d) => d,
            Backend::Emu(c) => return c.read(timeout),
        };
        let mut buf = [0u8; 256];
        match dev.read_timeout(&mut buf, timeout.as_millis() as i32) {
            // numbered reports (Bluetooth) arrive with their ID first: drop it so the layout matches USB
            Ok(n) if n > 0 && self.rid != 0 => if buf[0] == self.rid { Some(buf[1..n].to_vec()) } else { None },
            Ok(n) if n > 0 => Some(buf[..n].to_vec()),
            _ => None,
        }
    }

    pub fn drain(&self) {
        while self.read(Duration::ZERO).is_some() {}
    }

    /// Read until `pred` matches a report or `timeout` passes.
    pub fn read_until(&self, timeout: Duration, pred: impl Fn(&[u8]) -> bool) -> Option<Vec<u8>> {
        let end = Instant::now() + timeout;
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            if let Some(r) = self.read(left) {
                if pred(&r) {
                    return Some(r);
                }
            } else {
                break;
            }
        }
        None
    }

    /// Stock keyboard-link command without waiting for a reply (time, weather, theme, buttons).
    pub fn send_cmd(&self, cmd: u8, payload: &[u8], kind: u8) -> Result<()> {
        let _g = link_lock().lock();
        self.write(&frames::build_cmd(cmd, payload, kind))
    }

    /// Patched-firmware command (0x3B) on whichever link this is. Returns the screen's status byte
    /// (0xFE ok, 0xFD bad, 0xFC unknown command = firmware without the ND104 patch) or None.
    /// One send, no retry: for commands that must not arrive twice (a scene's pieces). None = no reply.
    pub fn np_once(&self, payload: &[u8]) -> Result<Option<u8>> {
        let _g = link_lock().lock();
        if !matches!(self.link, Link::Screen) { return self.np(payload); }
        let frame = frames::screen_frame(payload)?;
        self.drain();
        self.write(&frame)?;
        Ok(self.read_until(Duration::from_millis(300), |r| r.len() >= 5 && r[0] == 0xA5 && r[1] == NP_CMD).map(|r| r[4]))
    }

    pub fn np(&self, payload: &[u8]) -> Result<Option<u8>> {
        let _g = link_lock().lock();
        if std::env::var_os("ND104_TRACE_NP").is_some() {
            let t = Instant::now();
            let r = self.np_inner(payload);
            crate::say!("np op {} sub {} slot {} {}B {} ms -> {:?}", payload.first().copied().unwrap_or(0), payload.get(1).copied().unwrap_or(0), payload.get(2).copied().unwrap_or(0), payload.len(), t.elapsed().as_millis(), r.as_ref().ok());
            return r;
        }
        self.np_inner(payload)
    }

    fn np_inner(&self, payload: &[u8]) -> Result<Option<u8>> {
        match self.link {
            Link::Keyboard => {
                // The screen must only ever hear from one path at a time: commands that reach it through the
                // keyboard (forwarded over the keyboard's own link) while others arrive on its USB link crashed it.
                // So when the screen's own link is there, every screen command goes that way.
                // (not while the target is an emulator: then everything goes to it, never to the real screen's USB)
                static SCR: parking_lot::Mutex<Option<Device>> = parking_lot::Mutex::new(None);
                if emu::target_is_emulator() { *SCR.lock() = None; }
                else if frames::screen_frame(payload).is_ok() {
                    // one screen handle, kept open: opening one costs ~35 ms before it answers (a command ~4 ms)
                    let mut c = SCR.lock();
                    if let Some(scr) = c.as_ref() {
                        // no answer counts as gone too: after the screen restarts (an install) its USB link comes back
                        // as a new device, and writes to the old handle can still "work" with nothing ever answering
                        match scr.np(payload) { Ok(Some(r)) => return Ok(Some(r)), _ => { *c = None; rescan_soon(); } }
                    }
                    if let Ok(scr) = Device::screen() {
                        let r = scr.np(payload);
                        if matches!(r, Ok(Some(_))) { *c = Some(scr); }
                        return r;
                    }
                }
                // too long for the keyboard's link (19 bytes): an error the caller can handle, not a panic in build_cmd
                if payload.len() > frames::KB_MAX_PAYLOAD { return Err(DeviceError::TooLong(payload.len())); }
                // A reply says only its value, not which command it answers: one that came after we stopped waiting
                // would be taken as the answer to the next command, and every answer after it shifted by one (wrong
                // accent colours, bogus timer values on a slow link). So a missed reply is owed, and collected first.
                static OWED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
                use std::sync::atomic::Ordering::Relaxed;
                let is_np = |r: &[u8]| r.len() >= 13 && r[8] == 0xA5 && r[9] == NP_CMD;
                while OWED.load(Relaxed) > 0 {
                    if self.read_until(self.reply_wait(), is_np).is_some() { OWED.fetch_sub(1, Relaxed); } else { OWED.store(0, Relaxed); }
                }
                self.drain();
                self.write(&frames::build_cmd(NP_CMD, payload, 2))?;
                let r = self.read_until(self.reply_wait(), is_np).map(|r| r[12]);
                if r.is_none() { OWED.fetch_add(1, Relaxed); }
                Ok(r)
            }
            Link::Screen => {
                let frame = frames::screen_frame(payload)?;
                for _ in 0..3 {
                    self.drain();
                    self.write(&frame)?;
                    if let Some(r) = self.read_until(Duration::from_millis(300), |r| {
                        r.len() >= 5 && r[0] == 0xA5 && r[1] == NP_CMD
                    }) {
                        return Ok(Some(r[4]));
                    }
                }
                Ok(None)
            }
        }
    }

    /// Commands that may safely arrive twice (picture pieces: each says where it goes), sent `window` at a time on the
    /// screen's own USB link before their answers are collected (one at a time elsewhere). Each answer, in order;
    /// None = no answer (send that one again). One piece at a time waited ~6 ms for each answer.
    pub fn np_window(&self, payloads: &[Vec<u8>], window: usize) -> Result<Vec<Option<u8>>> {
        let _g = link_lock().lock();
        if !matches!(self.link, Link::Screen) || window <= 1 {
            return payloads.iter().map(|p| self.np(p)).collect();
        }
        let mut out = Vec::with_capacity(payloads.len());
        for chunk in payloads.chunks(window) {
            self.drain();
            for p in chunk { self.write(&frames::screen_frame(p)?)?; }
            let mut got = Vec::with_capacity(chunk.len());
            while got.len() < chunk.len() {
                match self.read_until(Duration::from_millis(300), |r| r.len() >= 5 && r[0] == 0xA5 && r[1] == NP_CMD) {
                    Some(r) => got.push(Some(r[4])),
                    None => break,
                }
            }
            got.resize(chunk.len(), None);
            out.extend(got);
        }
        Ok(out)
    }

    /// Several patched-firmware commands whose answers are needed only all together (a scene's pieces).
    /// Over Bluetooth they're sent in batches and the answers counted (measured on the real keyboard: 20 in
    /// ~640 ms, none lost, vs ~120 ms each one by one); elsewhere one at a time. Returns each status, in order
    /// (None = missing); stops after the first batch with a bad or missing answer.
    pub fn np_batch(&self, payloads: &[Vec<u8>]) -> Result<Vec<Option<u8>>> {
        let _g = link_lock().lock();
        // (batched only over Bluetooth: the emulated keyboard keeps just ~3 waiting and drops the rest, measured)
        if !(matches!(self.link, Link::Keyboard) && self.is_bluetooth()) {
            let mut out = Vec::with_capacity(payloads.len());
            for p in payloads { let st = self.np_once(p)?; out.push(st); if st != Some(0xFE) { break; } }
            return Ok(out);
        }
        const BATCH: usize = 16;
        let mut out = Vec::with_capacity(payloads.len());
        for chunk in payloads.chunks(BATCH) {
            self.drain();
            for p in chunk { self.write(&frames::build_cmd(NP_CMD, p, 2))?; }
            let mut got = Vec::with_capacity(chunk.len());
            let end = Instant::now() + self.reply_wait() + Duration::from_millis(60 * chunk.len() as u64);
            while got.len() < chunk.len() {
                let Some(left) = end.checked_duration_since(Instant::now()) else { break };
                let Some(r) = self.read(left) else { break };
                if r.len() < 9 || r[0] != 0x1C { continue; }
                let n = (r[5] as usize).min(r.len() - 8);
                let d = &r[8..8 + n];
                let mut i = 0;
                while i + 4 < d.len() {                    // every A5 3B 00 len status.. frame in this report
                    if d[i] == 0xA5 && d[i + 1] == NP_CMD { got.push(Some(d[i + 4])); i += 4 + d[i + 3] as usize + 1; } else { i += 1; }
                }
            }
            let ok = got.len() == chunk.len() && got.iter().all(|s| *s == Some(0xFE));
            got.resize(chunk.len(), None);
            out.extend(got);
            if !ok { break; }
        }
        Ok(out)
    }

    /// Raw VIA/Vial request on the keyboard link: reply is the first report starting with the same id
    /// (and, if given, the same next bytes).
    pub fn via(&self, req: &[u8], match_len: usize) -> Result<Option<Vec<u8>>> {
        let _g = link_lock().lock();
        self.drain();
        self.write(req)?;
        let want: Vec<u8> = req[..match_len.min(req.len())].to_vec();
        Ok(self.read_until(self.reply_wait(), |r| r.len() >= want.len() && r[..want.len()] == want[..]))
    }
}

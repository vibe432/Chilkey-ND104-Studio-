//! The emulator window as an embeddable egui panel (used by kbemu-gui and Chilkey ND104 Studio).
//! Click a key to tap it; press and hold it (0.5 s, or right-click) and it stays held, for combos. Knob: scroll or drag to turn, click to press, right-click to hold.
//! Typing on your own keyboard while the window is focused presses the matching ND104 key.
use eframe::egui;
use crate::nd104::{legend, LAYER0, LAYER1, LAYER2, LED_INDEX, LED_POS, LIGHT_BAR, EDGE_GLOW};
use crate::report::decode;
use crate::screenlink::{describe, ScreenLink};
use crate::session::Session;
use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

enum Ev {
    Key(usize, usize, bool),
    Knob(i32),
    KnobPress(bool),
    KnobClickRelease,
    Dfu,
    /// Press keys in order, hold, release in reverse.
    Combo(Vec<(usize, usize)>, f64),
    /// Keyboard in DFU: download this image (like dfu-util) and start it.
    DfuDownload(String, Vec<u8>),
    /// Leave DFU without updating (bootloader timeout / replug): start the installed firmware.
    DfuLeave,
    /// Recovery: force the bootloader into DFU (e.g. after a firmware that does not boot).
    DfuForce,
    /// Plug (true) / unplug (false) the USB cable.
    Cable(bool),
    /// The emulated PC: Bluetooth on/off, 2.4G receiver in/out, in/out of range, pair now, forget a pairing.
    AirHostBt(bool),
    AirDongle(bool),
    AirRange(bool),
    AirPair,
    AirForget(u8),
    /// Battery charge in percent.
    Battery(u8),
    Flash(String, Vec<u8>),
    /// A configurator (VIA) command, as the computer would send it (e.g. choose a lighting effect).
    Via(Vec<u8>),
}

#[derive(Default)]
struct Snap {
    leds: Option<Vec<[u8; 3]>>,
    ms: f64,
    speed: f64,
    configured: bool,
    halted: Option<String>,
    dfu: bool,
    reboots: u32,
    reports: VecDeque<String>,
    fwlog: String,
    screen: VecDeque<String>,
    battery: Option<u8>,
    caps: Option<bool>,
    flash_log: Vec<String>,
    flashing: bool,
    kb_state: String,
    cable: bool,
    /// Bluetooth / 2.4G: status line, PC Bluetooth on, receiver in, in range, pairings this PC remembers.
    air: String,
    air_bt: bool,
    air_dongle: bool,
    air_range: bool,
    air_paired: [bool; 4],
    /// Set after a DFU download: watch whether the new firmware comes up on USB.
    dfu_watch: Option<Instant>,
    /// Notable things the firmware just did (from its log), shown as a banner.
    events: VecDeque<(Instant, String)>,
    /// Keyboard MCU is switched off (deep sleep / shutdown).
    off: bool,
}

/// Turn firmware log lines into plain-language events for the banner.
fn log_events(text: &str) -> Vec<String> {
    let mut ev = vec![];
    for line in text.lines() {
        let l = line.trim();
        let e = if l.starts_with("factory all default start") {
            "Factory reset done (Space + Backspace held 5 s): settings and keymap back to default. The Fn key flashed purple."
        } else if l.starts_with("Clearing EEPROM") {
            "LShift + RShift + Backspace (QMK 'Command'): saved settings and your keymap were wiped."
        } else if l.contains("Jumping to bootloader") {
            "Firmware update mode (DFU) entered."
        } else if l.starts_with("deep sleep enter") {
            "Deep sleep requested: the keyboard switches off when you let go of the keys."
        } else if l.starts_with("LowPower_Shutdown") {
            "Keyboard is switched off (deep sleep). Press any key or turn the knob to wake it."
        } else if l.len() == 2 && l.starts_with('L') && l.as_bytes()[1].is_ascii_digit() {
            "LShift + RShift + number (QMK 'Command'): default layer changed. Plain keys may now do Fn functions; LShift + RShift + 0 undoes it."
        } else if l == "NKRO: on" || l == "NKRO: off" {
            "LShift + RShift + N (QMK 'Command'): N-key rollover toggled."
        } else {
            continue;
        };
        ev.push(e.to_string());
    }
    ev
}

// ---- saved settings (keyboard EEPROM + screen settings flash) ----
const KB_EEPROM: std::ops::Range<usize> = 0x70000..0x78000;

/// Pairings the emulated PC remembers (Bluetooth 1-3, the 2.4G receiver), kept between runs.
fn load_air_pairs() -> [bool; 4] {
    let t = std::fs::read_to_string(settings_dir().join("wireless_pairings.txt")).unwrap_or_default();
    let mut p = [false; 4];
    for (i, w) in ["bt1", "bt2", "bt3", "rf"].iter().enumerate() { p[i] = t.lines().any(|l| l.trim() == *w); }
    p
}
fn save_air_pairs(p: &[bool; 4]) {
    let t: Vec<&str> = ["bt1", "bt2", "bt3", "rf"].iter().zip(p).filter(|(_, on)| **on).map(|(w, _)| *w).collect();
    let _ = std::fs::write(settings_dir().join("wireless_pairings.txt"), t.join("\n") + "\n");
}

thread_local! {
    /// This thread's emulator keeps its saved settings here (a second emulator, e.g. Studio's showcase, has its own).
    static PROFILE_DIR: std::cell::RefCell<Option<std::path::PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Where an emulator keeps its saved settings: ~/.config/nd104-emu, or a subfolder for a named profile.
pub fn profile_dir(profile: Option<&str>) -> std::path::PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    let mut d = std::path::PathBuf::from(home).join(".config/nd104-emu");
    if let Some(p) = profile { d = d.join(p); }
    let _ = std::fs::create_dir_all(&d);
    d
}

fn settings_dir() -> std::path::PathBuf {
    PROFILE_DIR.with(|p| p.borrow().clone()).unwrap_or_else(|| profile_dir(None))
}

/// A desktop folder (xdg name VIDEOS / PICTURES; else ~/Videos, ~/Pictures), made if missing.
fn user_dir(xdg: &str, fallback: &str) -> std::path::PathBuf {
    let home = std::path::PathBuf::from(std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap_or(".".into()));
    let dir = std::process::Command::new("xdg-user-dir").arg(xdg).output().ok()
        .and_then(|o| String::from_utf8(o.stdout).ok()).map(|s| std::path::PathBuf::from(s.trim())).filter(|p| p.is_dir() && *p != home)
        .unwrap_or_else(|| home.join(fallback));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn stamp() -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    format!("{}-{:03}", t / 1000, t % 1000)
}

/// A new recording's file: ~/Videos/ND104-<time>.mp4 (the Videos folder of the desktop, else home).
pub fn recording_path() -> std::path::PathBuf { user_dir("VIDEOS", "Videos").join(format!("ND104-{}.mp4", stamp())) }

/// A new GIF's file: ~/Videos/ND104-<time>.gif.
pub fn gif_path() -> std::path::PathBuf { user_dir("VIDEOS", "Videos").join(format!("ND104-{}.gif", stamp())) }

/// A new screenshot's file: ~/Pictures/ND104-<time>.png.
pub fn screenshot_path() -> std::path::PathBuf { user_dir("PICTURES", "Pictures").join(format!("ND104-{}.png", stamp())) }

/// Frames per second of a GIF (GIF delays are whole 1/100 s: 25 a second = 4/100 s each, plays right everywhere).
pub const GIF_FPS: u32 = 25;

/// The screen picture (320 x 172 RGB) made `k` times bigger with sharp pixels.
pub fn upscale(rgb: &[u8], k: usize) -> (usize, usize, Vec<u8>) {
    let (w, h) = (320 * k, 172 * k);
    let mut out = vec![0u8; w * h * 3];
    for y in 0..h { for x in 0..w { let s = ((y / k) * 320 + x / k) * 3; let d = (y * w + x) * 3; out[d..d + 3].copy_from_slice(&rgb[s..s + 3]); } }
    (w, h, out)
}

/// The battery slider's value (starts at 80 like the slider): every new emulated keyboard, at start and after a
/// flash, measures this charge. (It used to start at 0 % until the slider was moved.)
static BATTERY: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(80);

fn new_keyboard(img: &[u8]) -> Session {
    let pct = BATTERY.load(std::sync::atomic::Ordering::Relaxed);
    let saved = std::fs::read(settings_dir().join("keyboard_eeprom.bin")).ok().filter(|d| d.len() == KB_EEPROM.len());
    // a keyboard with no saved settings yet (a new profile): its firmware sets them up on the first boot and would
    // start the battery at 1 %; Session::used does that first boot, then puts the slider's level in
    let Some(d) = saved else { return Session::used(img, pct) };
    let mut s = Session::new(img);
    s.set_battery(pct);
    s.m.board.flash[KB_EEPROM].copy_from_slice(&d);
    s
}

fn save_keyboard(s: &mut Session) {
    if s.m.board.flashctl.dirty {
        s.m.board.flashctl.dirty = false;
        let _ = std::fs::write(settings_dir().join("keyboard_eeprom.bin"), &s.m.board.flash[KB_EEPROM]);
    }
}

fn new_screen(m: &[u8], u: &[u8]) -> crate::screen::Screen {
    let mut sc = crate::screen::Screen::new(m, u);
    if let Ok(d) = std::fs::read(settings_dir().join("screen_settings.bin")) {
        sc.load_settings(&d);
    }
    sc
}

/// How many bytes of `b` form whole link frames (A5 cmd len_hi len_lo payload sum); bytes before the
/// first A5 are passed through. A real UART delivers a frame's bytes back to back, so frames are
/// never handed over half-written (the screen firmware drops frames that stall mid-way).
fn whole_frames(b: &[u8]) -> usize {
    let mut i = 0;
    let mut done = 0;
    while i < b.len() {
        if b[i] != 0xa5 {
            i += 1;
            done = i;
            continue;
        }
        if i + 4 > b.len() {
            break;
        }
        let len = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
        if len > 300 {
            i += 1;
            done = i;
            continue;
        }
        if i + 5 + len > b.len() {
            break;
        }
        i += 5 + len;
        done = i;
    }
    done
}

/// Serial link between the keyboard (UART1) and the screen MCU (UART1).
#[derive(Default)]
struct Link {
    to_screen: VecDeque<u8>,
    to_keyboard: VecDeque<u8>,
}

#[derive(Default)]
struct ScreenState {
    /// a read of the screen's memory asked for (address, bytes) and its answer (recordings/bots)
    peek: Option<(u32, u32)>,
    peeked: Option<Vec<u8>>,
    frame: Vec<u8>,
    frame_no: u64,
    ms: f64,
    speed: f64,
    /// Effective CPU clock the host manages (120 = the real chip).
    mhz: f64,
    log: Vec<String>,
    halted: Option<String>,
    restart: Option<(Vec<u8>, Vec<u8>)>,
    files: (String, String),
    /// Recording the screen: Some(path) = start, None in `rec_stop` = stop (see EmuPanel::record_start).
    rec_start: Option<std::path::PathBuf>,
    rec_stop: bool,
    /// While recording: (file, seconds recorded, frames). After it: what came of it.
    rec_now: Option<(std::path::PathBuf, f64, u64)>,
    rec_done: Option<Result<String, String>>,
    /// Paused: the screen does nothing and takes no CPU.
    paused: bool,
}

/// Frames per second of a recording (by the emulated screen's own clock, so it plays at real speed).
pub const REC_FPS: u32 = 30;

/// Where a recording's frames go: ffmpeg making an MP4 (4x bigger, sharp pixels), or PNG pictures in a folder when
/// ffmpeg isn't there. Returns the frame sender and the thread that finishes the file.
fn rec_writer(path: std::path::PathBuf) -> (std::sync::mpsc::Sender<Vec<u8>>, std::thread::JoinHandle<Result<String, String>>) {
    let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
    let h = std::thread::spawn(move || {
        use std::io::Write;
        let gif = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("gif"));
        let mut cmd = std::process::Command::new("ffmpeg");
        cmd.args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", "320x172", "-r", &REC_FPS.to_string(), "-i", "-"]);
        if gif {
            // 640 x 344, sharp pixels, one palette made for this clip, only the changed part of each frame stored
            cmd.args(["-vf", &format!("fps={GIF_FPS},scale=640:344:flags=neighbor,split[a][b];[a]palettegen=max_colors=256:stats_mode=full[p];[b][p]paletteuse=dither=none:diff_mode=rectangle"),
                      "-loop", "0"]);
        } else {
            cmd.args(["-vf", "scale=1280:688:flags=neighbor", "-c:v", "libx264", "-preset", "medium", "-crf", "14", "-pix_fmt", "yuv420p",
                      "-movflags", "+faststart"]);
        }
        let ff = cmd.arg(&path)
            .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped())
            .spawn();
        match ff {
            Ok(mut child) => {
                let mut stdin = child.stdin.take().unwrap();
                let mut n = 0u64;
                for f in rx { if stdin.write_all(&f).is_err() { break; } n += 1; }
                drop(stdin);
                let out = child.wait_with_output().map_err(|e| e.to_string())?;
                if !out.status.success() { return Err(format!("ffmpeg: {}", String::from_utf8_lossy(&out.stderr).trim())); }
                Ok(format!("Saved {} ({:.1} s): ready to upload.", path.display(), n as f64 / REC_FPS as f64))
            }
            Err(_) => {
                // no ffmpeg: numbered pictures, which any video tool (or ezgif.com) turns into a video or GIF
                let dir = path.with_extension("");
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let mut n = 0u64;
                for f in rx { let _ = std::fs::write(dir.join(format!("frame_{n:05}.png")), crate::panel::png(320, 172, &f)); n += 1; }
                Ok(format!("ffmpeg isn't installed, so the {n} frames ({REC_FPS} a second) are pictures in {}.", dir.display()))
            }
        }
    });
    (tx, h)
}

fn screen_worker(st: Arc<Mutex<ScreenState>>, link: Arc<Mutex<Link>>, mcu: Vec<u8>, ui: Vec<u8>) {
    let mut sc = new_screen(&mcu, &ui);
    let mut pace = (Instant::now(), 0.0f64);
    let mut adapt = Instant::now();
    let mut last_save = Instant::now();
    let mut tx_pos = 0usize;
    let mut log_pos = 0usize;
    let mut last = (Instant::now(), 0.0f64);
    let mut last_pub = Instant::now();
    let mut last_px = 0u64;
    let mut last_bl = 1.0f32;
    // (frame sender, finishing thread, next frame due at emulated ms, frames, emulated ms it started at, file)
    let mut rec: Option<(std::sync::mpsc::Sender<Vec<u8>>, std::thread::JoinHandle<Result<String, String>>, f64, u64, f64, std::path::PathBuf)> = None;
    loop {
        { let mut g = st.lock().unwrap(); if let Some((a, n)) = g.peek.take() { g.peeked = Some(sc.peek(a, n.min(4096))); } }
        if st.lock().unwrap().paused && rec.is_none() {
            std::thread::sleep(Duration::from_millis(100));
            pace = (Instant::now(), sc.board.cycles as f64 / 120_000.0);   // carry on from here when it resumes
            continue;
        }
        {
            let mut g = st.lock().unwrap();
            if let Some(p) = g.rec_start.take() {
                let (tx, h) = rec_writer(p.clone());
                let now = sc.board.cycles as f64 / 120_000.0;
                rec = Some((tx, h, now, 0, now, p.clone()));
                g.rec_now = Some((p, 0.0, 0));
                g.rec_done = None;
            }
            if std::mem::take(&mut g.rec_stop) {
                if let Some((tx, h, ..)) = rec.take() {
                    drop(tx);
                    g.rec_now = None;
                    let st2 = st.clone();
                    drop(g);
                    std::thread::spawn(move || { let r = h.join().unwrap_or_else(|_| Err("the recorder stopped".into())); st2.lock().unwrap().rec_done = Some(r); });
                }
            }
        }
        if let Some((tx, _, next, n, t0, p)) = rec.as_mut() {
            // a frame every 1/30 s of the screen's own time (repeated if the screen took longer between steps)
            let now = sc.board.cycles as f64 / 120_000.0;
            if now >= *next {
                let mut f = sc.board.panel.visible_rgb(320, 172);
                let bl = sc.board.backlight();
                if bl < 0.999 { for v in f.iter_mut() { *v = (*v as f32 * bl) as u8; } }
                let mut k = 0;
                while now >= *next && k < 15 { let _ = tx.send(f.clone()); *next += 1000.0 / REC_FPS as f64; *n += 1; k += 1; }
                if now >= *next { *next = now; }                      // (a long stall: don't fill it with copies)
                if *n % 15 == 0 { st.lock().unwrap().rec_now = Some((p.clone(), (now - *t0) / 1000.0, *n)); }
            }
        }
        if let Some((m, u)) = st.lock().unwrap().restart.take() {
            sc = new_screen(&m, &u);
            pace = (Instant::now(), 0.0);
            tx_pos = 0;
            log_pos = 0;
            last_px = 0;
        }
        {
            let mut l = link.lock().unwrap();
            sc.board.uart_rx[1].extend(l.to_screen.drain(..));
        }
        if sc.halted.is_none() {
            // keep emulated time in step with the wall clock: never run ahead, and when the host
            // cannot execute 120 M instructions/s charge more cycles per instruction (a slower
            // clocked chip) so timers, the clock and animations still run in real time
            let emu_ms = sc.board.cycles as f64 / 120_000.0;
            let wall_ms = pace.0.elapsed().as_secs_f64() * 1000.0 + pace.1;
            if emu_ms > wall_ms + 5.0 {
                std::thread::sleep(Duration::from_millis(((emu_ms - wall_ms) as u64).min(20)));
                if sc.cycle_scale > 16 && adapt.elapsed() > Duration::from_millis(100) {
                    adapt = Instant::now();
                    sc.adapt_clock(false);
                }
            } else {
                sc.run(240_000);
                if emu_ms < wall_ms - 20.0 && adapt.elapsed() > Duration::from_millis(100) {
                    adapt = Instant::now();
                    sc.adapt_clock(true);
                }
                if emu_ms < wall_ms - 500.0 {
                    pace.1 -= wall_ms - emu_ms - 100.0; // never try to catch up a long stall
                }
            }
        } else {
            std::thread::sleep(Duration::from_millis(30));
        }
        let tx = &sc.board.uart_tx[1];
        if tx.len() < tx_pos { tx_pos = 0; }
        if tx.len() > tx_pos {
            let n = whole_frames(&tx[tx_pos..]);
            if n > 0 {
                link.lock().unwrap().to_keyboard.extend(tx[tx_pos..tx_pos + n].iter());
                tx_pos += n;
            }
        }
        if sc.board.flash_dirty && last_save.elapsed() > Duration::from_secs(1) {
            sc.board.flash_dirty = false;
            last_save = Instant::now();
            let _ = std::fs::write(settings_dir().join("screen_settings.bin"), sc.settings());
        }
        if last_pub.elapsed() > Duration::from_millis(40) {
            last_pub = Instant::now();
            let mut g = st.lock().unwrap();
            let ms = sc.board.cycles as f64 / 120_000.0;
            if last.0.elapsed() > Duration::from_millis(500) {
                g.speed = (ms - last.1) / last.0.elapsed().as_secs_f64() / 1000.0;
                last = (Instant::now(), ms);
            }
            g.ms = ms;
            g.mhz = sc.effective_mhz();
            g.halted = sc.halted.clone();
            // what the eye sees = panel picture x backlight (screen off / brightness)
            let bl = sc.board.backlight();
            if sc.board.panel.pixels_written != last_px || (bl - last_bl).abs() > 0.001 {
                last_px = sc.board.panel.pixels_written;
                last_bl = bl;
                let mut f = sc.board.panel.visible_rgb(320, 172);
                if bl < 0.999 {
                    for v in f.iter_mut() { *v = (*v as f32 * bl) as u8; }
                }
                g.frame = f;
                g.frame_no += 1;
            }
            if sc.log_lines.len() > log_pos {
                let new: Vec<String> = sc.log_lines[log_pos..].iter().filter(|l| !l.contains("eeprom") && !l.contains("FLASH_")).cloned().collect();
                g.log.extend(new);
                log_pos = sc.log_lines.len();
                let n = g.log.len();
                if n > 2000 { g.log.drain(..n - 2000); }
            }
        }
    }
}

struct Emu {
    events: VecDeque<Ev>,
    snap: Snap,
    restart: Option<Vec<u8>>,
    /// Paused (Studio's showcase when it's stopped): the keyboard does nothing and takes no CPU.
    paused: bool,
}

fn worker(shared: Arc<Mutex<Emu>>, serial: Arc<Mutex<Link>>, image: Vec<u8>, bridge: Option<crate::bridge::Bridge>) {
    let mut s = new_keyboard(&image);
    let mut kb_sent = 0usize;
    let mut kpace = (Instant::now(), 0.0f64);
    let mut last_save = Instant::now();
    let mut uart0 = 0usize;
    let mut air = crate::wireless::Air::default();
    air.host_paired = load_air_pairs();
    let mut air_saved = air.host_paired;
    let mut uart1 = 0usize;
    let mut link = ScreenLink::default();
    let mut last = (Instant::now(), 0.0f64);
    loop {
        if shared.lock().unwrap().paused {
            std::thread::sleep(Duration::from_millis(100));
            kpace = (Instant::now(), s.ms());                  // carry on from here when it resumes
            continue;
        }
        let evs: Vec<Ev> = {
            let mut g = shared.lock().unwrap();
            if let Some(img) = g.restart.take() {
                s = new_keyboard(&img);
                kpace = (Instant::now(), 0.0);
                uart0 = 0;
                uart1 = 0;
                link = ScreenLink::default();
                g.snap = Snap::default();
            }
            g.events.drain(..).collect()
        };
        for e in evs {
            match e {
                Ev::Key(r, c, d) => s.key(r, c, d),
                Ev::Knob(n) => s.knob(n, 2.0),
                Ev::KnobPress(d) => s.knob_press(d),
                Ev::KnobClickRelease => {
                    s.run_ms(40.0);
                    s.knob_press(false);
                }
                Ev::Flash(path, img) => {
                    {
                        let mut g = shared.lock().unwrap();
                        g.snap.flash_log.clear();
                        g.snap.flashing = true;
                    }
                    let sh = shared.clone();
                    let (rep, new) = crate::flash::simulate(&mut s, &img, &path, &mut |l| {
                        sh.lock().unwrap().snap.flash_log.push(l.to_string());
                    });
                    let _ = rep;
                    if let Some(n) = new {
                        s = n;
                        kpace = (Instant::now(), 0.0);
                        uart0 = 0;
                        uart1 = 0;
                        link = ScreenLink::default();
                        let mut g = shared.lock().unwrap();
                        let fl = std::mem::take(&mut g.snap.flash_log);
                        g.snap = Snap::default();
                        g.snap.flash_log = fl;
                        g.snap.flash_log.push(format!("-- the emulated keyboard is now running {path} (with your old settings); try it.", ));
                    }
                    shared.lock().unwrap().snap.flashing = false;
                }
                Ev::DfuDownload(path, img) => {
                    let mut flash = s.m.board.flash.clone();
                    let mut lines = vec![format!("$ dfu-util -a 0 -d 5542:0104 -s 0x6000:leave -D \"{path}\"")];
                    let st = crate::check::static_checks(&img, &mut |_| {});
                    for c in st.iter().filter(|c| !c.ok) { lines.push(c.line()); }
                    match crate::flash::dfu_download(&mut flash, &img) {
                        Err(e) => { lines.push(format!("FAIL {e}")); lines.push("Nothing was written; the keyboard is still in update mode.".into()); }
                        Ok(l) => {
                            lines.extend(l);
                            s = Session::from_flash(flash);
                            kpace = (Instant::now(), 0.0);
                            uart0 = 0;
                            uart1 = 0;
                            link = ScreenLink::default();
                            let mut g = shared.lock().unwrap();
                            let keep = std::mem::take(&mut g.snap.flash_log);
                            g.snap = Snap::default();
                            g.snap.flash_log = keep;
                            g.snap.dfu_watch = Some(Instant::now());
                        }
                    }
                    let mut g = shared.lock().unwrap();
                    g.snap.flash_log.extend(lines);
                }
                Ev::DfuLeave => {
                    let flash = { let mut f = s.m.board.flash.clone(); f[0x5000..0x6000].fill(0xff); f };
                    s = Session::from_flash(flash);
                    kpace = (Instant::now(), 0.0);
                    uart0 = 0;
                    uart1 = 0;
                    link = ScreenLink::default();
                    let mut g = shared.lock().unwrap();
                    g.snap = Snap::default();
                }
                Ev::Cable(on) => s.set_cable(on),
                Ev::AirHostBt(on) => air.host_bt = on,
                Ev::AirDongle(on) => air.dongle = on,
                Ev::AirRange(on) => air.in_range = on,
                Ev::AirPair => air.pair_request = true,
                Ev::AirForget(w) => air.forget(&mut s, w),
                Ev::Battery(p) => { BATTERY.store(p, std::sync::atomic::Ordering::Relaxed); s.set_battery(p) }
                Ev::Via(pkt) => { let _ = s.via(&pkt); }
                Ev::DfuForce => {
                    s.m.halted = Some("DFU: forced into the bootloader (recovery)".into());
                    s.m.entered_dfu = true;
                }
                Ev::Combo(keys, hold) => {
                    for &(r, c) in &keys { s.key(r, c, true); s.run_ms(15.0); }
                    s.run_ms(hold);
                    for &(r, c) in keys.iter().rev() { s.key(r, c, false); s.run_ms(15.0); }
                }
                Ev::Dfu => {
                    s.key(4, 0, true);
                    s.run_ms(10.0);
                    s.key(4, 11, true);
                    s.run_ms(10.0);
                    s.tap(4, 5, 80.0);
                    s.key(4, 11, false);
                    s.key(4, 0, false);
                }
            }
        }
        {
            let mut l = serial.lock().unwrap();
            s.m.board.uart_rx[1].extend(l.to_keyboard.drain(..));
        }
        air.tick(&mut s);
        if air.host_paired != air_saved { air_saved = air.host_paired; save_air_pairs(&air_saved); }
        if let Some(b) = &bridge {
            // the PC reaches the keyboard over USB if it's up, else over Bluetooth / 2.4G when connected
            let usb_ok = s.m.usb.cable && s.m.usb.configured && s.m.halted.is_none() && s.m.powered_off.is_none();
            let kind = if usb_ok { 1 } else { match air.link { Some(crate::wireless::AirLink::Rf) => 3, Some(_) => 2, None => 1 } };
            let up = usb_ok || air.link.is_some();
            b.set_link(if kind == 1 { s.m.usb.cable } else { up }, up, kind);
            let mut q = b.inbox.lock().unwrap();
            while let Some(r) = q.pop_front() {
                if usb_ok { s.m.usb.out_queue.push_back((2, r)); } else if air.link.is_some() { air.to_keyboard.push_back(r); }
            }
            for r in air.vendor_in.drain(..) { b.send_in(&r); }
        } else {
            air.vendor_in.clear();
        }
        let before = s.m.board.uart_tx[1].len();
        if s.m.halted.is_none() {
            let emu_ms = s.ms() - kpace.1;
            let wall_ms = kpace.0.elapsed().as_secs_f64() * 1000.0;
            if emu_ms > wall_ms + 5.0 {
                std::thread::sleep(Duration::from_millis(((emu_ms - wall_ms) as u64).min(20)));
            } else {
                s.run_ms(2.0);
            }
        } else {
            std::thread::sleep(Duration::from_millis(30));
        }
        let tx = &s.m.board.uart_tx[1];
        let _ = before;
        if tx.len() < kb_sent { kb_sent = 0; } // keyboard restarted
        if tx.len() > kb_sent {
            let n = whole_frames(&tx[kb_sent..]);
            if n > 0 {
                serial.lock().unwrap().to_screen.extend(tx[kb_sent..kb_sent + n].iter());
                kb_sent += n;
            }
        }
        if last_save.elapsed() > Duration::from_secs(2) {
            last_save = Instant::now();
            save_keyboard(&mut s);
        }
        // publish state
        let mut g = shared.lock().unwrap();
        let sn = &mut g.snap;
        sn.leds = if s.m.entered_dfu { Some(vec![[0, 0, 0]; 130]) } else { s.m.board.led_frame() };
        sn.ms = s.ms();
        let (t0, m0) = last;
        if t0.elapsed() > Duration::from_millis(500) {
            sn.speed = (sn.ms - m0) / t0.elapsed().as_secs_f64() / 1000.0;
            last = (Instant::now(), sn.ms);
        }
        sn.configured = s.m.usb.configured;
        sn.cable = s.m.usb.cable;
        sn.off = s.m.powered_off.is_some();
        if let Some(t0) = sn.dfu_watch {
            if s.m.usb.configured {
                sn.flash_log.push(format!("ok   new firmware started and connected over USB after {:.1} s (emulated). Test it on the keyboard above.", s.ms() / 1000.0));
                sn.dfu_watch = None;
            } else if let Some(h) = &s.m.halted {
                sn.flash_log.push(format!("FAIL new firmware stopped: {h}"));
                sn.flash_log.push("On a real keyboard this is a brick unless the bootloader can still be entered. Use \"Recovery: force bootloader\" to try another file.".into());
                sn.dfu_watch = None;
            } else if t0.elapsed() > Duration::from_secs(60) {
                sn.flash_log.push("FAIL new firmware did not connect over USB within 60 s (real time) - it may be broken.".into());
                sn.dfu_watch = None;
            }
        }
        let st = crate::nd104::kb_state(&s.m.board.ram);
        sn.kb_state = format!("Mode: {}{} | {} | {} | Win key {}", st.mode, if st.mode == "Bluetooth" { format!(" {}", st.bt_slot) } else { String::new() },
            if st.mac { "Mac" } else { "Windows" }, if st.nkro { "NKRO" } else { "6KRO" }, if st.win_lock { "LOCKED" } else { "on" });
        sn.halted = s.m.halted.clone();
        sn.dfu = s.m.entered_dfu;
        sn.reboots = s.m.reboots;
        for (ep, d, cyc) in s.m.usb.reports.drain(..) {
            if ep == 2 {
                // vendor (VIA / raw HID) replies go to Studio / the engine over the bridge
                if let Some(b) = &bridge { b.send_in(&d); }
                continue;
            }
            sn.reports.push_front(format!("{:8.1} ms  {}", cyc as f64 / 78_000.0, decode(ep, &d)));
        }
        for (l, m) in air.reports.drain(..) {
            let d = if m.first() == Some(&1) && m.len() >= 9 { decode(1, &m[1..9]) } else { decode(3, &m) };
            sn.reports.push_front(format!("{:8.1} ms  {l}: {d}", s.ms()));
        }
        for e in air.events.drain(..) { sn.events.push_back((Instant::now(), e)); }
        sn.air = air.status(&mut s);
        sn.air_bt = air.host_bt; sn.air_dongle = air.dongle; sn.air_range = air.in_range; sn.air_paired = air.host_paired;
        sn.reports.truncate(300);
        let u0 = &s.m.board.uart_tx[0];
        if u0.len() > uart0 {
            let new = String::from_utf8_lossy(&u0[uart0..]).to_string();
            for e in log_events(&new) {
                sn.events.push_back((Instant::now(), e));
            }
            while sn.events.len() > 5 { sn.events.pop_front(); }
            sn.fwlog.push_str(&new);
            uart0 = u0.len();
            if sn.fwlog.len() > 60_000 {
                let cut = sn.fwlog.len() - 50_000;
                sn.fwlog.drain(..cut);
            }
        }
        let u1 = &s.m.board.uart_tx[1];
        if u1.len() > uart1 {
            let n = link.frames.len();
            link.feed(&u1[uart1..]);
            uart1 = u1.len();
            for (cmd, p) in &link.frames[n..] {
                sn.screen.push_front(format!("{:8.1} ms  {}", sn.ms, describe(*cmd, p)));
            }
            sn.screen.truncate(300);
            sn.battery = link.battery;
            sn.caps = link.caps_lock;
        }
    }
}

/// The whole emulator (top bar, keyboard + screen, tabs) as a panel any egui program can show.
/// Fn and the modifiers (Ctrl, Shift, Alt, Win).
fn is_mod(row: usize, col: usize) -> bool { matches!(LAYER0[row][col], 0x5221 | 0xe0..=0xe7) }

/// The keys that finish a combination without Fn, given what is held now: both Shifts + B/Esc (update mode),
/// Backspace (wipe), 1-9/F1-F9/0/` (base layer), N, the debug letters; Space + Backspace (factory reset).
fn plain_combo(code: u16, shift: bool, space_or_bksp: bool) -> bool {
    (shift && matches!(code, 0xe1 | 0xe5 | 0x05 | 0x29 | 0x2a | 0x1e..=0x27 | 0x35 | 0x3a..=0x42 | 0x11 | 0x08 | 0x16 | 0x19 | 0x07 | 0x1b | 0x0e | 0x10 | 0x06))
        || (space_or_bksp && matches!(code, 0x2c | 0x2a))
}

/// Hold a key this long with the mouse and it stays held after you let go (for combos).
const LONG_PRESS: Duration = Duration::from_millis(500);

pub struct EmuPanel {
    /// Local link for Studio / the engine (None if the port was taken).
    pub bridge: Option<crate::bridge::Bridge>,
    shared: Arc<Mutex<Emu>>,
    fw_path: String,
    /// (label, path) of known keyboard firmware files
    presets: Vec<(String, String)>,
    scr_presets: Vec<(String, String)>,
    orig_path: String,
    manual_path: String,
    held: HashSet<(usize, usize)>,
    /// When the left button went down on a key: held that long (LONG_PRESS) it stays held after letting go.
    press_at: Option<Instant>,
    /// This press released a held key: letting go does nothing more.
    press_unlatched: bool,
    /// Fn / modifiers clicked once: held until the next ordinary key has been tapped, then let go.
    oneshot: HashSet<(usize, usize)>,
    /// The key the left button went down on.
    press_key: Option<(usize, usize)>,
    /// Where each key was drawn last frame (for tests that click through the real mouse handling).
    pub key_rects: Vec<((usize, usize), egui::Rect)>,
    /// Some(log): every key down/up sent to the emulated keyboard is noted here (tests).
    pub key_log: Option<Vec<(usize, usize, bool)>>,
    latched: HashSet<(usize, usize)>,
    pc_keys: HashSet<(usize, usize)>,
    tab: usize,
    check_out: Arc<Mutex<String>>,
    screen: Arc<Mutex<ScreenState>>,
    /// What the last screen recording became (shown beside the button).
    rec_msg: Option<String>,
    /// This emulator's saved-settings folder (its profile).
    pdir: std::path::PathBuf,
    /// The big, sharp screen picture of `screen_view` (and the frame it shows).
    big_tex: Option<egui::TextureHandle>,
    big_no: u64,
    screen_tex: Option<egui::TextureHandle>,
    screen_frame_no: u64,
    scr_mcu: String,
    scr_ui: String,
    /// Knob rotation in degrees: target (from detents sent) and the angle currently drawn.
    knob_angle: f32,
    knob_shown: f32,
    battery: u8,
    /// (window size, keyboard unit) of the last layout
    layout: (egui::Vec2, f32),
    /// Drag-to-turn state: start pointer pos and detents already sent during this drag.
    knob_drag: Option<(egui::Pos2, i32)>,
    knob_center: egui::Pos2,
    knob_scroll: f32,
    knob_click: Option<Instant>,
    /// Every clicked key stays down until clicked again.
    hold_mode: bool,
    started: Instant,
    autotest_step: u32,
    knob_held: bool,
    /// Keys to outline on the keyboard (from hovering a row in Key functions).
    hint: Vec<(usize, usize)>,
    hint_next: Vec<(usize, usize)>,
    show_back: bool,
    show_fn: bool,
    dfu_path: String,
    colourway: Colourway,
    /// Preview mode (Studio's Effects page): no emulator; draws given LED colours, and a click picks an LED
    /// (Some(Some(led))) instead of pressing a key.
    paint: Option<Option<usize>>,
}

/// Dark-grey keycaps on the real ND104 (grey colourway); everything else is light grey.
fn is_dark(name: &str) -> bool {
    matches!(name, "Esc" | "F5" | "F6" | "F7" | "F8" | "PrtSc" | "ScrLk" | "Pause" | "Bksp" | "Tab" | "Caps" | "Enter"
        | "LShift" | "RShift" | "LCtrl" | "LGui" | "LAlt" | "RAlt" | "Menu" | "MO(1)" | "RCtrl" | "Ins" | "Home" | "PgUp"
        | "Del" | "End" | "PgDn" | "Up" | "Down" | "Left" | "Right" | "NumLk" | "KP/" | "KP*" | "KP-" | "KP+" | "KPEnt")
}

/// The legend printed on the real keycap: (upper line, lower line).
fn real_legend(name: &str) -> (String, String) {
    let two = |a: &str, b: &str| (a.to_string(), b.to_string());
    let one = |a: &str| (a.to_string(), String::new());
    match name {
        "1" => two("!", "1"), "2" => two("@", "2"), "3" => two("#", "3"), "4" => two("$", "4"), "5" => two("%", "5"),
        "6" => two("^", "6"), "7" => two("&", "7"), "8" => two("*", "8"), "9" => two("(", "9"), "0" => two(")", "0"),
        "`" => two("~", "`"), "-" => two("_", "-"), "=" => two("+", "="), "[" => two("{", "["), "]" => two("}", "]"),
        "\\" => two("|", "\\"), ";" => two(":", ";"), "'" => two("\"", "'"), "," => two("<", ","), "." => two(">", "."),
        "/" => two("?", "/"),
        "Bksp" => one("← Backspace"), "Tab" => two("⇤", "Tab ⇥"), "Caps" => one("Caps Lock"), "Enter" => one("↵ Enter"),
        "LShift" | "RShift" => one("⇧ Shift"), "LCtrl" | "RCtrl" => one("Ctrl"), "LGui" => one("Win"), "LAlt" | "RAlt" => one("Alt"),
        "Menu" => one("☰"), "MO(1)" => one("Fn"), "PrtSc" => one("Print"), "ScrLk" => one("Scroll"), "Ins" => one("Insert"),
        "Del" => one("Delete"), "Up" => one("↑"), "Down" => one("↓"), "Left" => one("←"), "Right" => one("→"),
        "NumLk" => one("Num"), "KP/" => one("/"), "KP*" => one("*"), "KP-" => one("−"), "KP+" => one("+"), "KPEnt" => two("Enter", "↵"),
        "KP7" => two("7", "Home"), "KP8" => two("8", "↑"), "KP9" => two("9", "Pg Up"), "KP4" => two("4", "←"), "KP5" => one("5"),
        "KP6" => two("6", "→"), "KP1" => two("1", "End"), "KP2" => two("2", "↓"), "KP3" => two("3", "Pg Dn"), "KP0" => two("0", "Ins"),
        "KP." => two(".", "Del"), "Space" => one(""),
        n => one(n),
    }
}

/// Colourways of the real ND104.
#[derive(Clone, Copy, PartialEq)]
enum Colourway { Black, Grey }

struct Palette {
    case: egui::Color32, lip: egui::Color32, plate: egui::Color32, edge: egui::Color32, hi: egui::Color32,
    mod_side: egui::Color32, mod_top: egui::Color32, mod_txt: egui::Color32,
    alpha_side: egui::Color32, alpha_top: egui::Color32, alpha_txt: egui::Color32,
    metal: u8, metal_hi: u8,
}

fn palette(c: Colourway) -> Palette {
    use egui::Color32 as C;
    match c {
        Colourway::Black => Palette {
            case: C::from_rgb(38, 39, 42), lip: C::from_rgb(30, 31, 34), plate: C::from_rgb(46, 47, 51), edge: C::from_gray(70), hi: C::from_white_alpha(40),
            mod_side: C::from_rgb(22, 22, 24), mod_top: C::from_rgb(36, 36, 39), mod_txt: C::from_gray(215),
            alpha_side: C::from_rgb(40, 41, 44), alpha_top: C::from_rgb(58, 59, 63), alpha_txt: C::from_gray(235),
            metal: 70, metal_hi: 105,
        },
        Colourway::Grey => Palette {
            case: C::from_rgb(216, 218, 219), lip: C::from_rgb(200, 202, 204), plate: C::from_rgb(208, 210, 211), edge: C::from_gray(170), hi: C::from_white_alpha(160),
            mod_side: C::from_rgb(104, 105, 108), mod_top: C::from_rgb(136, 137, 140), mod_txt: C::from_gray(238),
            alpha_side: C::from_rgb(196, 196, 193), alpha_top: C::from_rgb(234, 234, 230), alpha_txt: C::from_gray(95),
            metal: 150, metal_hi: 196,
        },
    }
}

fn key_width(name: &str) -> f32 {
    match name {
        "Tab" | "\\" => 1.5,
        "Caps" => 1.75,
        "Enter" => 2.25,
        "LShift" => 2.25,
        "RShift" => 2.75,
        "Bksp" => 2.0,
        "LCtrl" | "LGui" | "LAlt" | "RAlt" | "RCtrl" | "Menu" | "MO(1)" => 1.25,
        "Space" => 6.25,
        "KP0" => 2.0,
        _ => 1.0,
    }
}

impl EmuPanel {
    fn send(&self, e: Ev) {
        self.shared.lock().unwrap().events.push_back(e);
    }
    /// Turn the knob by `n` detents (positive = clockwise): emulated encoder + drawn rotation.
    fn turn(&mut self, n: i32) {
        if n == 0 {
            return;
        }
        self.send(Ev::Knob(n));
        self.knob_angle += 18.0 * n as f32; // 20 detents per turn
        self.knob_click = Some(Instant::now());
    }

    fn load_fw(&mut self) {
        match std::fs::read(&self.fw_path) {
            Ok(img) => {
                let mut g = self.shared.lock().unwrap();
                g.restart = Some(img);
                g.events.clear();
                drop(g);
                self.latched.clear();
            }
            Err(e) => *self.check_out.lock().unwrap() = format!("cannot read firmware: {e}"),
        }
    }

    fn flash_fw(&mut self) {
        match std::fs::read(&self.fw_path) {
            Ok(img) => {
                self.send(Ev::Flash(self.fw_path.clone(), img));
                self.tab = 3;
                self.latched.clear();
            }
            Err(e) => {
                self.shared.lock().unwrap().snap.flash_log = vec![format!("FAIL cannot read {}: {e}", self.fw_path)];
                self.tab = 3;
            }
        }
    }

    /// Let go of the Fn/modifiers that were clicked once (held only for the next key).
    fn release_oneshots(&mut self) {
        for rc in std::mem::take(&mut self.oneshot) {
            if self.latched.remove(&rc) { self.set_key(rc, false); }
        }
    }

    fn set_key(&mut self, rc: (usize, usize), down: bool) {
        if let Some(l) = self.key_log.as_mut() { l.push((rc.0, rc.1, down)); }
        self.send(Ev::Key(rc.0, rc.1, down));
    }

    fn keyboard(&mut self, ui: &mut egui::Ui, snap: &Snap) {
        let avail = ui.available_width().min(1600.0);
        // QMK x units -> pixels. Sized from the window only (not from the space the wrapping top
        // bar leaves), and only recomputed when the window is resized, so the keyboard never
        // grows / shrinks while status text changes length.
        let win = ui.ctx().content_rect().size();
        if self.layout.0 != win {
            let u = (avail / 258.0).min((win.y - 190.0).max(200.0) * 0.55 / 95.0);
            self.layout = (win, u);
        }
        let u = self.layout.1;
        let (full, _) = ui.allocate_exact_size(egui::vec2(avail, 95.0 * u), egui::Sense::hover());
        let rect = egui::Rect::from_center_size(full.center() + egui::vec2(1.5 * u, 0.0), egui::vec2(258.0 * u, 95.0 * u));
        let pal = palette(self.colourway);
        let p = ui.painter_at(full);
        let origin = rect.min + egui::vec2(10.0 * u, 2.0 * u);
        // the case: 247 units wide, centred on what's drawn inside it (key groups and their outlines), measured on
        // screen, so the bezel is the same width on both sides
        let cx = 113.6;
        let case = egui::Rect::from_min_max(origin + egui::vec2(cx - 123.5, -6.5) * u, origin + egui::vec2(cx + 123.5, 84.5) * u);
        let led = |i: usize| -> egui::Color32 {
            snap.leds.as_ref().and_then(|l| l.get(i)).map(|c| {
                let k = |v: u8| ((v as f32 * 2.6).min(255.0)) as u8; // the firmware runs LEDs dim; brighten for display
                egui::Color32::from_rgb(k(c[0]), k(c[1]), k(c[2]))
            }).unwrap_or(egui::Color32::from_gray(60))
        };
        let down_now: HashSet<(usize, usize)> = self.held.union(&self.latched).chain(self.pc_keys.iter()).cloned().collect();
        let fn_on = down_now.contains(&(5, 10));
        let layer2 = fn_on && (down_now.contains(&(4, 11)) || down_now.contains(&(7, 8)));
        // without Fn: a Shift held shows the Shift combinations, Space or Backspace held shows factory reset
        let plain_shift = !fn_on && down_now.iter().any(|&(r, c)| matches!(LAYER0[r][c], 0xe1 | 0xe5));
        let plain_sb = !fn_on && down_now.iter().any(|&(r, c)| matches!(LAYER0[r][c], 0x2c | 0x2a));
        let hits: std::cell::RefCell<Vec<(egui::Rect, usize)>> = Default::default();   // light-bar / strip LEDs drawn (preview painting)
        let bar = |p: &egui::Painter, center: egui::Pos2, size: egui::Vec2, leds: &[usize]| {
            let r = egui::Rect::from_center_size(center, size);
            p.rect_filled(r.expand(0.6 * u), 1.6 * u, egui::Color32::from_gray(18));
            let seg_w = r.width() / leds.len() as f32;
            for (n, &i) in leds.iter().enumerate() {
                let c = led(i);
                let seg = egui::Rect::from_min_size(egui::pos2(r.min.x + n as f32 * seg_w, r.min.y), egui::vec2(seg_w, r.height()));
                p.rect_filled(seg.expand(1.5 * u), 1.8 * u, egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 45));
                p.rect_filled(seg.shrink2(egui::vec2(0.15 * u, 0.0)), 1.0 * u, c);
                hits.borrow_mut().push((seg.expand(1.5 * u), i));
            }
            p.rect_stroke(r, 1.4 * u, egui::Stroke::new(1.0_f32, egui::Color32::from_white_alpha(40)), egui::StrokeKind::Outside);
        };
        let alu = pal.case;
        let screw = |p: &egui::Painter, c: egui::Pos2| {
            p.circle_filled(c, 0.9 * u, egui::Color32::from_gray(120));
            p.circle_filled(c, 0.55 * u, egui::Color32::from_gray(70));
        };
        if self.show_back {
            // ---- underside, traced from the ND104 line drawing (Desktop/CHILLKEY): screws in the
            // corners, stepped inner shell, back-edge recess with two foot tabs, 4 round rubber feet,
            // pill-shaped centre panel with diagonal hatching, a concentric-ring circle at each end,
            // the Chilkey logo in the middle, and a J-shaped light slot near each end.
            // Drawing coordinates (outer case 57..1287 x 192..560) are mapped onto the case rect.
            let m = |x: f32, y: f32| egui::pos2(case.min.x + (x - 57.0) / 1230.0 * case.width(), case.min.y + (y - 192.0) / 368.0 * case.height());
            let sx = case.width() / 1230.0;
            let line = pal.edge;
            let st = |w: f32| egui::Stroke::new(w, line);
            p.rect_filled(case.translate(egui::vec2(0.0, 1.5 * u)), 4.0 * u, egui::Color32::from_black_alpha(90));
            p.rect_filled(case, 4.0 * u, pal.case);
            p.rect_stroke(case, 4.0 * u, st(1.5), egui::StrokeKind::Inside);
            // screws in the four outer corners
            for (x, y) in [(82.0, 218.0), (1262.0, 218.0), (82.0, 537.0), (1262.0, 537.0)] {
                p.circle_filled(m(x, y), 6.0 * sx, pal.plate);
                p.circle_stroke(m(x, y), 6.0 * sx, st(1.0));
            }
            // stepped inner shell (two outlines with rounded top corners, open at the front edge)
            let shell = |x0: f32, x1: f32, y0: f32, r: f32| {
                let mut pts = vec![m(x0, 560.0)];
                for t in 0..=10 { let a = std::f32::consts::FRAC_PI_2 * t as f32 / 10.0; pts.push(m(x0 + r - r * a.sin(), y0 + r - r * a.sin().max(0.0) * 0.0 - r * (1.0 - (1.0 - a.cos())))); }
                for t in 0..=10 { let a = std::f32::consts::FRAC_PI_2 * t as f32 / 10.0; pts.push(m(x1 - r + r * (1.0 - a.cos()) - 0.0, y0 + r - r * a.cos())); }
                pts.push(m(x1, 560.0));
                pts
            };
            let _ = shell;
            for (x0, x1, y0, r, fill) in [(150.0f32, 1195.0f32, 215.0f32, 75.0f32, pal.lip), (178.0, 1166.0, 232.0, 58.0, pal.plate)] {
                let rr = egui::Rect::from_min_max(m(x0, y0), m(x1, 600.0));
                let clip = p.with_clip_rect(egui::Rect::from_min_max(rr.min, egui::pos2(rr.max.x, case.max.y - 1.0)));
                clip.rect_filled(rr, egui::CornerRadius { nw: (r * sx) as u8, ne: (r * sx) as u8, sw: 0, se: 0 }, fill);
                clip.rect_stroke(rr, egui::CornerRadius { nw: (r * sx) as u8, ne: (r * sx) as u8, sw: 0, se: 0 }, st(1.2), egui::StrokeKind::Inside);
            }
            // back-edge recess with the two flip-out foot tabs
            let rec = egui::Rect::from_min_max(m(230.0, 196.0), m(1115.0, 226.0));
            p.rect_filled(rec, 2.0, pal.lip);
            p.rect_stroke(rec, 2.0, st(1.0), egui::StrokeKind::Inside);
            for x in [475.0f32, 865.0] {
                let t = egui::Rect::from_min_max(m(x - 6.0, 190.0), m(x + 6.0, 200.0));
                p.rect_filled(t, 1.0, pal.plate);
                p.rect_stroke(t, 1.0, st(1.0), egui::StrokeKind::Inside);
            }
            // 4 round rubber feet
            for (x, y) in [(228.0, 280.0), (1113.0, 280.0), (228.0, 500.0), (1113.0, 500.0)] {
                p.circle_filled(m(x, y) + egui::vec2(0.0, 0.5 * u), 13.0 * sx, egui::Color32::from_black_alpha(35));
                p.circle_filled(m(x, y), 13.0 * sx, egui::Color32::from_gray(if self.colourway == Colourway::Black { 28 } else { 246 }));
                p.circle_stroke(m(x, y), 13.0 * sx, st(1.2));
                p.circle_stroke(m(x, y), 9.0 * sx, egui::Stroke::new(1.0_f32, pal.edge));
            }
            // pill-shaped centre panel with diagonal hatched bands
            let pill = egui::Rect::from_min_max(m(255.0, 305.0), m(1090.0, 467.0));
            let rad = pill.height() / 2.0;
            p.rect_filled(pill, rad, pal.lip);
            {
                let clip = p.with_clip_rect(egui::Rect::from_min_max(m(405.0, 305.0), m(940.0, 467.0)));
                // bands of short horizontal lines between diagonal "/" boundaries
                for band in 0..6 {
                    if band % 2 == 1 { continue; }
                    let x0 = 330.0 + band as f32 * 105.0;
                    let mut y = 312.0;
                    while y < 462.0 {
                        let off = (467.0 - y) * 0.75;
                        let a = m(x0 + off, y);
                        let b2 = m(x0 + off + 100.0, y);
                        clip.line_segment([a, b2], egui::Stroke::new(1.0_f32, pal.edge));
                        y += 9.0;
                    }
                }
            }
            p.rect_stroke(pill, rad, st(1.5), egui::StrokeKind::Inside);
            // a concentric-ring circle at each end of the panel
            for cx in [332.0f32, 1010.0] {
                let c = m(cx, 386.0);
                p.circle_filled(c, 79.0 * sx, pal.plate);
                for (r, w) in [(79.0f32, 1.6f32), (64.0, 1.2), (47.0, 1.0), (31.0, 1.0), (19.0, 1.0), (8.0, 1.2)] {
                    p.circle_stroke(c, r * sx, st(w));
                }
            }
            // Chilkey logo: two C halves around a dot
            let lc = m(670.0, 386.0);
            let lr = 44.0 * sx;
            let arc = |a0: f32, a1: f32, r: f32| -> Vec<egui::Pos2> { (0..=24).map(|t| { let a = a0 + (a1 - a0) * t as f32 / 24.0; lc + egui::vec2(a.cos(), a.sin()) * r }).collect() };
            let pi = std::f32::consts::PI;
            p.circle_filled(lc, lr * 1.1, pal.plate);
            p.add(egui::Shape::line(arc(pi * 0.55, pi * 1.45, lr), egui::Stroke::new(4.0 * sx, pal.mod_txt)));
            p.add(egui::Shape::line(arc(-pi * 0.45, pi * 0.45, lr), egui::Stroke::new(4.0 * sx, pal.mod_txt)));
            p.add(egui::Shape::line(arc(pi * 0.55, pi * 1.45, lr * 0.6), egui::Stroke::new(3.0 * sx, pal.mod_txt)));
            p.add(egui::Shape::line(arc(-pi * 0.45, pi * 0.45, lr * 0.6), egui::Stroke::new(3.0 * sx, pal.mod_txt)));
            p.circle_filled(lc, 7.0 * sx, pal.mod_txt);
            // J-shaped light slots near each end; hooks point outward. Flipped view: the keyboard's
            // left strip (LEDs 120-124) is the one on the right here.
            for (side, x, out) in [(1usize, 148.0f32, -1.0f32), (0usize, 1196.0, 1.0)] {
                let mut pts: Vec<egui::Pos2> = (0..=24).map(|t| m(x, 292.0 + (518.0 - 292.0) * t as f32 / 24.0)).collect();
                for t in 1..=8 {
                    let a = t as f32 / 8.0 * std::f32::consts::FRAC_PI_2;
                    pts.push(m(x + out * (1.0 - a.cos()) * 12.0, 518.0 + a.sin() * 14.0));
                }
                let n = pts.len();
                for k in 0..5 {
                    let (a0, a1) = (k * (n - 1) / 5, ((k + 1) * (n - 1) / 5).min(n - 1));
                    let seg: Vec<egui::Pos2> = pts[a0..=a1].to_vec();
                    let c = led(EDGE_GLOW.start + side * 5 + k);
                    hits.borrow_mut().push((egui::Rect::from_points(&seg).expand(3.0 * u), EDGE_GLOW.start + side * 5 + k));
                    for (w, al) in [(7.0f32, 28u8), (3.6, 70), (1.2, 255)] {
                        p.add(egui::Shape::line(seg.clone(), egui::Stroke::new(w * u, egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), al))));
                    }
                }
            }
            p.text(case.left_bottom() + egui::vec2(2.0 * u, 2.5 * u), egui::Align2::LEFT_TOP, "Underside (flipped left-to-right), traced from the ND104 line drawing. Light slots show the live underglow colours.", egui::FontId::proportional(1.8 * u), egui::Color32::from_gray(150));
            if self.paint.is_some() { self.paint_hit(ui, &hits.borrow()); }
            return;
        }
        // ---- top view ----
        // light from the two strips under the left and right ends spilling out around the case ends
        for (side, x) in [(0usize, case.min.x), (1, case.max.x)] {
            for n in 0..5 {
                let c = led(EDGE_GLOW.start + side * 5 + n);
                let y = case.min.y + (8.0 + n as f32 * 16.0) * u;
                for g in 1..=5 {
                    p.rect_filled(egui::Rect::from_center_size(egui::pos2(x, y + 8.0 * u), egui::vec2(g as f32 * 1.6, 17.0 + g as f32 * 1.5) * u), 2.0 * u, egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 32));
                }
            }
        }
        // aluminium case with a thicker front lip
        p.rect_filled(case.translate(egui::vec2(0.0, 1.2 * u)), 3.5 * u, egui::Color32::from_black_alpha(80));
        p.rect_filled(case, 3.5 * u, alu);
        p.rect_filled(egui::Rect::from_min_max(egui::pos2(case.min.x, case.max.y - 4.0 * u), case.max), 3.5 * u, pal.lip);
        p.line_segment([case.left_top() + egui::vec2(3.0 * u, 0.4 * u), case.right_top() + egui::vec2(-3.0 * u, 0.4 * u)], egui::Stroke::new(1.0_f32, pal.hi));
        p.rect_stroke(case, 3.5 * u, egui::Stroke::new(1.0_f32, pal.edge), egui::StrokeKind::Inside);
        // group outlines as in the ND104 line drawing: main block, numpad, and the
        // Calc / screen / knob module above the numpad
        for (x0, y0, x1, y1) in [(-2.5f32, 5.0f32, 153.5f32, 83.0f32), (189.0, 18.5, 233.0, 83.0), (189.0, 4.0, 233.0, 18.0)] {
            let g = egui::Rect::from_min_max(origin + egui::vec2(x0, y0) * u, origin + egui::vec2(x1, y1) * u);
            p.rect_stroke(g, 1.0 * u, egui::Stroke::new(1.0_f32, pal.edge), egui::StrokeKind::Inside);
        }
        // screwed plate around Print..PgDn and the light-bar slot
        let plate = egui::Rect::from_min_max(origin + egui::vec2(154.0, 5.0) * u, origin + egui::vec2(187.0, 56.5) * u);
        p.rect_filled(plate, 0.8 * u, pal.plate);
        p.rect_stroke(plate, 0.8 * u, egui::Stroke::new(1.0_f32, pal.edge), egui::StrokeKind::Inside);
        for c in [plate.left_top(), plate.right_top(), plate.left_bottom(), plate.right_bottom()] {
            screw(&p, c + (plate.center() - c).normalized() * 1.6 * u);
        }
        // light bar (LEDs 115-119): a slot in that plate under Delete / End / Page Down
        bar(&p, origin + egui::vec2(170.5, 51.5) * u, egui::vec2(26.0, 2.0) * u, &LIGHT_BAR.collect::<Vec<_>>());

        let unit = 10.2;
        let ptr = ui.input(|i| (i.pointer.interact_pos(), i.pointer.primary_pressed(), i.pointer.primary_released(), i.pointer.secondary_pressed(), i.raw_scroll_delta.y));
        let ledx = |r: usize, c: usize| LED_POS[LED_INDEX[r][c] as usize].0 as f32;
        let mut geos: Vec<(usize, usize, f32, f32, f32, f32, bool)> = vec![];
        for row in 0..8 {
            for col in 0..16 {
                let li = LED_INDEX[row][col];
                // positions with no keycap: LEDs under the screen (r7c13/14), and alternate switch
                // positions of the PCB (ISO \, split space, split backspace, split right shift)
                // r6c9 is the knob's push switch (no LED of its own); r7c13-15 are the three-key
                // alternative to the knob in Chilkey's VIA layout (option 5,0), not fitted here
                if (li == 0xff && (row, col) != (6, 9)) || LAYER0[row][col] == 0 || matches!((row, col), (7, 13) | (7, 14) | (7, 15) | (6, 0) | (5, 4) | (5, 5) | (5, 6) | (7, 11) | (7, 8)) {
                    continue;
                }
                let (x, y) = LED_POS[if li == 0xff { 20 } else { li as usize }];
                let (mut cx, mut cy) = (x as f32, y as f32);
                let name = legend(row, col);
                let mut w = key_width(&name);
                match (row, col) {
                    (5, 3) => { cx = (ledx(5, 3) + ledx(5, 4) + ledx(5, 5) + ledx(5, 6)) / 4.0; w = 6.25; }
                    (7, 10) => { cx = (ledx(7, 10) + ledx(7, 11)) / 2.0; w = 2.0; }
                    (4, 11) => { cx = (ledx(4, 11) + ledx(7, 8)) / 2.0; w = 2.75; }
                    (4, 0) => { cx = (ledx(4, 0) + ledx(6, 0)) / 2.0; w = 2.25; }
                    // numpad: "1 2 3 | Enter" and "0 (2u) . | Enter" as on the real board
                    (4, 15) => cx = 216.0,
                    (6, 15) => cx = 226.0,
                    (5, 14) => { cx = 200.5; w = 2.0; }
                    (5, 15) => cx = 216.0,
                    // module above the numpad (x 189..233): Calc | screen | knob, never overlapping
                    (7, 12) => { cx = 193.8; cy = 11.2; w = 0.75; }
                    (6, 9) => { cx = 226.6; cy = 11.2; w = 0.75; }
                    _ => {}
                }
                let tall = matches!(name.as_str(), "KP+" | "KPEnt");
                let size = egui::vec2(w * unit - 1.2, if tall { 2.0 * 12.8 - 1.2 } else { 12.8 - 1.2 }) * u;
                let center = origin + egui::vec2(cx, cy + if tall { 6.4 } else { 0.0 }) * u;
                geos.push((row, col, center.x - size.x / 2.0, center.x + size.x / 2.0, center.y, size.y, tall));
            }
        }
        // per row: remove overlaps between neighbours (the firmware's LED coordinates are approximate)
        let gap = 1.2 * u;
        let mut idx: Vec<usize> = (0..geos.len()).collect();
        idx.sort_by(|&i, &j| (geos[i].4 as i64, geos[i].2 as i64).cmp(&(geos[j].4 as i64, geos[j].2 as i64)));
        for k in 1..idx.len() {
            let (i, j) = (idx[k - 1], idx[k]);
            if (geos[i].4 - geos[j].4).abs() > 0.5 || geos[i].6 || geos[j].6 { continue; }
            if geos[i].3 + gap > geos[j].2 {
                let wi = geos[i].3 - geos[i].2;
                let wj = geos[j].3 - geos[j].2;
                if wi >= wj { geos[i].3 = geos[j].2 - gap; } else { geos[j].2 = geos[i].3 + gap; }
            }
        }
        self.key_rects = geos.iter().map(|&(row, col, l, rr, cy, h, _)| ((row, col), egui::Rect::from_min_max(egui::pos2(l, cy - h / 2.0), egui::pos2(rr, cy + h / 2.0)))).collect();
        for &(row, col, l, rr, cy, h, _tall) in &geos {
                let li = LED_INDEX[row][col];
                let name = legend(row, col);
                let knob = (row, col) == (6, 9);
                let calc = (row, col) == (7, 12);
                let r = egui::Rect::from_min_max(egui::pos2(l, cy - h / 2.0), egui::pos2(rr, cy + h / 2.0));
                let pressed = down_now.contains(&(row, col));
                let c = led(if li == 0xff { 20 } else { li as usize });
                if self.hint.contains(&(row, col)) {
                    let hr = if knob { egui::Rect::from_center_size(r.center(), egui::vec2(14.0, 14.0) * u) } else { r };
                    p.rect_filled(hr.expand(1.6 * u), 2.0 * u, egui::Color32::from_rgba_unmultiplied(255, 210, 60, 90));
                }
                if self.latched.contains(&(row, col)) {
                    let hr = if knob { egui::Rect::from_center_size(r.center(), egui::vec2(13.0, 13.0) * u) } else { r };
                    p.rect_stroke(hr.expand(1.0 * u), 2.0 * u, egui::Stroke::new(2.5_f32, egui::Color32::from_rgb(255, 215, 0)), egui::StrokeKind::Outside);
                }
                let k1 = LAYER1[row][col];
                let k2 = LAYER2[row][col];
                let has1 = k1 > 1 && k1 != LAYER0[row][col] && !(0x5200..0x5300).contains(&k1);
                let has2 = k2 > 1 && k2 != k1;
                if calc {
                    // round aluminium button left of the screen
                    let ctr = r.center();
                    p.circle_filled(ctr + egui::vec2(0.0, 0.5 * u), 3.9 * u, egui::Color32::from_black_alpha(60));
                    p.circle_filled(ctr, 3.7 * u, egui::Color32::from_gray(pal.metal));
                    p.circle_filled(ctr - egui::vec2(0.0, 0.4 * u), 3.1 * u, egui::Color32::from_gray(if pressed { pal.metal } else { pal.metal_hi }));
                    if fn_on || self.show_fn {
                        p.text(ctr + egui::vec2(0.0, 5.6 * u), egui::Align2::CENTER_TOP, if fn_on { "Calc mode" } else { "Calc" }, egui::FontId::proportional(1.6 * u), egui::Color32::from_rgb(40, 110, 200));
                    }
                } else if knob {
                    // the real knob: its own square plate with 4 screws, a smooth cylinder in the
                    // case colour, and a raised fin across the top (turns with the knob)
                    let ctr = r.center();
                    let rad = 4.9 * u;
                    let down = pressed || self.knob_held;
                    let plate = egui::Rect::from_center_size(ctr, egui::vec2(11.6, 11.6) * u);
                    p.rect_filled(plate, 1.2 * u, pal.plate);
                    p.rect_stroke(plate, 1.2 * u, egui::Stroke::new(1.0_f32, pal.edge), egui::StrokeKind::Inside);
                    for cn in [plate.left_top(), plate.right_top(), plate.left_bottom(), plate.right_bottom()] {
                        screw(&p, cn + (plate.center() - cn).normalized() * 1.5 * u);
                    }
                    let body = pal.case;
                    let shade = |c: egui::Color32, f: f32| egui::Color32::from_rgb((c.r() as f32 * f).min(255.0) as u8, (c.g() as f32 * f).min(255.0) as u8, (c.b() as f32 * f).min(255.0) as u8);
                    p.circle_filled(ctr + egui::vec2(0.5, 0.9) * u, rad + 0.3 * u, egui::Color32::from_black_alpha(80));
                    p.circle_filled(ctr, rad, shade(body, if down { 0.82 } else { 0.92 }));
                    p.circle_filled(ctr - egui::vec2(0.3, 0.3) * u, rad * 0.86, shade(body, if down { 0.95 } else { 1.08 }));
                    p.circle_stroke(ctr, rad, egui::Stroke::new(1.0_f32, pal.edge));
                    // the fin across the diameter
                    let a0 = self.knob_shown.to_radians();
                    let d = egui::vec2(a0.sin(), -a0.cos());
                    let n = egui::vec2(-d.y, d.x);
                    let fin = [ctr + d * rad * 0.92 + n * 0.8 * u, ctr + d * rad * 0.92 - n * 0.8 * u, ctr - d * rad * 0.92 - n * 0.8 * u, ctr - d * rad * 0.92 + n * 0.8 * u];
                    p.add(egui::Shape::convex_polygon(fin.iter().map(|q| *q + egui::vec2(0.4, 0.6) * u).collect(), egui::Color32::from_black_alpha(70), egui::Stroke::NONE));
                    p.add(egui::Shape::convex_polygon(fin.to_vec(), shade(body, if down { 1.0 } else { 1.18 }), egui::Stroke::new(1.0_f32, pal.edge)));
                    // a faint ring of the knob's LED colour
                    p.circle_stroke(ctr, rad + 0.7 * u, egui::Stroke::new(1.0_f32, egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 120)));
                    // 20 detent marks on the plate; the one under the fin lights up on each click
                    let flash = self.knob_click.map_or(0.0, |t| (1.0 - t.elapsed().as_secs_f32() / 0.18).max(0.0));
                    for i in 0..20 {
                        let a = (i as f32 * 18.0).to_radians();
                        let dir = egui::vec2(a.sin(), -a.cos());
                        let on = ((self.knob_shown.rem_euclid(360.0) / 18.0).round() as i32).rem_euclid(20) == i;
                        let col = if on { egui::Color32::from_rgba_unmultiplied(255, 255, 255, (120.0 + 135.0 * flash) as u8) } else { egui::Color32::from_gray(90) };
                        p.line_segment([ctr + dir * (rad + 1.3 * u), ctr + dir * (rad + if on { 2.3 } else { 1.9 } * u)], egui::Stroke::new(if on { 1.6_f32 } else { 1.0_f32 }, col));
                    }
                    if fn_on {
                        p.text(ctr + egui::vec2(0.0, rad + 2.0 * u), egui::Align2::CENTER_CENTER, "Fn+turn: screen page", egui::FontId::proportional(1.8 * u), egui::Color32::from_rgb(120, 200, 255));
                    }
                } else {
                    let active = if layer2 { has2 } else if fn_on { has1 } else { false };
                    let shown_fn = self.show_fn && !fn_on && has1;                                    // "Fn legends": every Fn key
                    let code0 = LAYER0[row][col];
                    let plain = !fn_on && (plain_combo(code0, plain_shift, plain_sb) || (self.show_fn && plain_combo(code0, true, true)));
                    let dark = is_dark(&name);
                    // RGB backlight glowing out of the gaps around the cap (south-facing LEDs)
                    for g in 1..=3 {
                        p.rect_filled(r.expand(g as f32 * 0.45 * u), 1.6 * u, egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 55));
                    }
                    let (side, top, legend_col) = if dark { (pal.mod_side, pal.mod_top, pal.mod_txt) } else { (pal.alpha_side, pal.alpha_top, pal.alpha_txt) };
                    let push = if pressed { 0.7 * u } else { 0.0 };
                    p.rect_filled(r, 1.2 * u, if pressed { side.gamma_multiply(0.85) } else { side });
                    let tr = egui::Rect::from_min_max(r.min + egui::vec2(1.0 * u, 0.5 * u + push), r.max - egui::vec2(1.0 * u, 1.9 * u - push));
                    // blue = an Fn function (purple with Fn + Right Shift), orange = finishes a combination without Fn
                    let top = if active && layer2 { egui::Color32::from_rgb(120, 70, 170) } else if active { egui::Color32::from_rgb(70, 120, 180) }
                              else if plain && !pressed { egui::Color32::from_rgb(170, 105, 40) } else if shown_fn { egui::Color32::from_rgb(52, 74, 104) }
                              else if pressed { top.gamma_multiply(0.88) } else { top };
                    p.rect_filled(tr, 1.0 * u, top);
                    if plain { p.rect_stroke(r.expand(0.4 * u), 1.4 * u, egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(255, 150, 40)), egui::StrokeKind::Outside); }
                    let (l1, l2) = real_legend(&name);
                    let fsz = if l1.chars().count() > 6 || l2.chars().count() > 6 { 1.75 } else { 2.2 };
                    let lc = if active { egui::Color32::WHITE } else { legend_col };
                    let at = tr.left_top() + egui::vec2(0.9 * u, 0.6 * u);
                    if active {
                        let f = crate::keycodes::name(if layer2 { k2 } else { k1 });
                        p.text(tr.center(), egui::Align2::CENTER_CENTER, &f, egui::FontId::proportional(2.1 * u), egui::Color32::WHITE);
                        p.text(at, egui::Align2::LEFT_TOP, &l1, egui::FontId::proportional(1.5 * u), egui::Color32::from_gray(220));
                    } else if !l2.is_empty() {
                        p.text(at, egui::Align2::LEFT_TOP, &l1, egui::FontId::proportional(fsz * u), lc);
                        p.text(at + egui::vec2(0.0, 2.9 * u), egui::Align2::LEFT_TOP, &l2, egui::FontId::proportional(fsz * u), lc);
                    } else {
                        p.text(at, egui::Align2::LEFT_TOP, &l1, egui::FontId::proportional(fsz * u), lc);
                    }
                    if self.show_fn && !fn_on {
                        if has1 {
                            p.text(tr.right_bottom() - egui::vec2(0.5 * u, 0.2 * u), egui::Align2::RIGHT_BOTTOM, crate::keycodes::name(k1), egui::FontId::proportional(1.35 * u), egui::Color32::from_rgb(40, 110, 200));
                        }
                        if has2 {
                            p.text(tr.right_top() + egui::vec2(-0.5 * u, 0.2 * u), egui::Align2::RIGHT_TOP, crate::keycodes::name(k2), egui::FontId::proportional(1.25 * u), egui::Color32::from_rgb(150, 70, 210));
                        }
                    }
                }
                if self.paint.is_some() {                   // preview: a click picks this key's LED
                    if let (Some(pos), true) = (ptr.0, ptr.1) { if li != 0xff && r.contains(pos) { self.paint = Some(Some(li as usize)); } }
                }
                if let Some(pos) = ptr.0.filter(|_| self.paint.is_none()) {
                    let hit = if knob { r.center().distance(pos) < 6.0 * u } else if calc { r.center().distance(pos) < 3.5 * u } else { r.contains(pos) };
                    if hit {
                        if knob && ptr.4 != 0.0 {
                            // scrolling builds up to whole detent clicks (one wheel notch = one click)
                            self.knob_scroll += ptr.4;
                            let n = (self.knob_scroll / 40.0).trunc() as i32;
                            if n != 0 {
                                self.knob_scroll -= n as f32 * 40.0;
                                self.turn(n.clamp(-3, 3));
                            }
                        }
                        if ptr.1 {
                            if knob {
                                self.knob_center = r.center();
                                self.knob_drag = Some((pos, 0));
                            } else if self.latched.remove(&(row, col)) {
                                // clicking a held key lets it go (an ordinary key: the one-shot Fn/modifiers with it)
                                self.set_key((row, col), false);
                                if !self.oneshot.remove(&(row, col)) && !is_mod(row, col) { self.release_oneshots(); }
                                self.press_unlatched = true;
                            } else if is_mod(row, col) && !self.hold_mode && !(fn_on && has1) {   // (Fn + Win: Win is the key being tapped)
                                // Fn, Shift, Ctrl, Alt, Win: one click holds it for the next key (Fn, then P = Fn + P);
                                // press and hold it and it stays held until clicked again
                                self.latched.insert((row, col));
                                self.oneshot.insert((row, col));
                                self.set_key((row, col), true);
                                self.press_at = Some(Instant::now());
                                self.press_key = Some((row, col));
                                self.press_unlatched = true;
                            } else if self.hold_mode {
                                // "Hold keys" mode: every click holds the key until it's clicked again
                                self.latched.insert((row, col));
                                self.set_key((row, col), true);
                                self.press_unlatched = true;
                            } else {
                                // a click taps the key (down now, up when the button comes up); keep the
                                // button down for LONG_PRESS and the key stays held, for combos
                                self.set_key((row, col), true);
                                self.held.insert((row, col));
                                self.press_at = Some(Instant::now());
                                self.press_key = Some((row, col));
                                self.press_unlatched = false;
                            }
                        }
                        if ptr.3 && knob {
                            self.knob_held = !self.knob_held;
                            self.send(Ev::KnobPress(self.knob_held));
                        } else if ptr.3 {
                            if self.latched.remove(&(row, col)) { self.set_key((row, col), false); } else { self.latched.insert((row, col)); self.set_key((row, col), true); }
                        }
                    }
                }
        }
        // knob drag: turn it like a dial around its centre; every 18 degrees is one detent click
        if let (Some((start, sent)), Some(pos)) = (self.knob_drag, ptr.0) {
            let c = self.knob_center;
            let a0 = (start - c).angle();
            let a1 = (pos - c).angle();
            let mut d = (a1 - a0).to_degrees();
            // unwrap across +-180 using the last sent position as reference
            let prev = sent as f32 * 18.0;
            while d - prev > 180.0 { d -= 360.0; }
            while d - prev < -180.0 { d += 360.0; }
            let want = if (pos - c).length() < 2.0 { sent } else { (d / 18.0).round() as i32 };
            if want != sent {
                self.turn((want - sent).clamp(-4, 4));
                self.knob_drag = Some((start, sent + (want - sent).clamp(-4, 4)));
            }
        }
        // press and hold: after LONG_PRESS the key being pressed stays down (outlined in yellow, listed under Held)
        if let Some(t) = self.press_at {
            if ptr.2 || !ui.input(|i| i.pointer.primary_down()) {
                self.press_at = None;
            } else if t.elapsed() >= LONG_PRESS {
                self.press_at = None;
                for rc in self.held.iter() { self.latched.insert(*rc); }
                if let Some(k) = self.press_key { self.oneshot.remove(&k); }      // a held-down modifier stays held
            } else {
                ui.ctx().request_repaint_after(Duration::from_millis(30));
            }
        }
        if ptr.2 {
            if let Some((_, sent)) = self.knob_drag.take() {
                if sent == 0 {
                    self.send(Ev::KnobPress(true));
                    self.send(Ev::KnobClickRelease);
                    if let Some(l) = self.key_log.as_mut() { l.push((6, 9, true)); }
                }
                self.release_oneshots();                                          // Fn + press the knob: done, Fn comes up
            }
            let mut tapped = false;
            for rc in std::mem::take(&mut self.held) {
                if !self.latched.contains(&rc) {
                    self.set_key(rc, false);
                    tapped = true;
                }
            }
            if tapped { self.release_oneshots(); }                                 // Fn + P done: Fn comes up too
        }
        // detented: the knob jumps from click to click (a 60 ms snap), it never glides
        let gap = self.knob_angle - self.knob_shown;
        self.knob_shown = if gap.abs() > 18.0 { self.knob_angle - gap.signum() * 9.0 } else { self.knob_angle };
        // the screen (320x172) sits between the Calc button and the knob
        let w = 18.2;
        let sc = origin + egui::vec2(210.0, 11.2) * u;
        let sr = egui::Rect::from_center_size(sc, egui::vec2(w, w * 172.0 / 320.0) * u);
        let bez = sr.expand(1.6 * u);
        p.rect_filled(bez.translate(egui::vec2(0.0, 0.6 * u)), 1.2 * u, egui::Color32::from_black_alpha(60));
        p.rect_filled(bez, 1.2 * u, pal.plate);
        p.rect_filled(sr.expand(0.5 * u), 0.6 * u, egui::Color32::from_gray(12));
        if let Some(t) = &self.screen_tex {
            p.image(t.id(), sr, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
        } else {
            p.rect_filled(sr, 0.5 * u, egui::Color32::from_rgb(12, 16, 24));
            if self.paint.is_none() { p.text(sr.center(), egui::Align2::CENTER_CENTER, "screen booting...", egui::FontId::proportional(1.6 * u), egui::Color32::from_gray(150)); }
        }
        if self.paint.is_some() { self.paint_hit(ui, &hits.borrow()); }
    }

    /// Preview mode: a click on a light-bar / strip LED picks it.
    fn paint_hit(&mut self, ui: &egui::Ui, hits: &[(egui::Rect, usize)]) {
        let (pos, pressed) = ui.input(|i| (i.pointer.interact_pos(), i.pointer.primary_pressed()));
        if let (Some(pos), true) = (pos, pressed) {
            if let Some(&(_, i)) = hits.iter().find(|(r, _)| r.contains(pos)) { self.paint = Some(Some(i)); }
        }
    }

    fn pc_keyboard(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        let events = ctx.input(|i| i.events.clone());
        for e in events {
            if let egui::Event::Key { key, pressed, repeat: false, .. } = e {
                let name = match key {
                    egui::Key::Escape => "Esc".to_string(),
                    egui::Key::Enter => "Enter".into(),
                    egui::Key::Space => "Space".into(),
                    egui::Key::Backspace => "Bksp".into(),
                    egui::Key::Tab => "Tab".into(),
                    egui::Key::ArrowUp => "Up".into(),
                    egui::Key::ArrowDown => "Down".into(),
                    egui::Key::ArrowLeft => "Left".into(),
                    egui::Key::ArrowRight => "Right".into(),
                    egui::Key::Delete => "Del".into(),
                    egui::Key::Insert => "Ins".into(),
                    egui::Key::Home => "Home".into(),
                    egui::Key::End => "End".into(),
                    egui::Key::PageUp => "PgUp".into(),
                    egui::Key::PageDown => "PgDn".into(),
                    egui::Key::Minus => "-".into(),
                    egui::Key::Equals => "=".into(),
                    egui::Key::Comma => ",".into(),
                    egui::Key::Period => ".".into(),
                    egui::Key::Slash => "/".into(),
                    egui::Key::Semicolon => ";".into(),
                    egui::Key::OpenBracket => "[".into(),
                    egui::Key::CloseBracket => "]".into(),
                    egui::Key::Backslash => "\\".into(),
                    egui::Key::Backtick => "`".into(),
                    egui::Key::Quote => "'".into(),
                    k => k.name().to_string(),
                };
                if let Some(rc) = crate::nd104::find_key(&name) {
                    if pressed { self.pc_keys.insert(rc); } else { self.pc_keys.remove(&rc); }
                    self.set_key(rc, pressed);
                }
            }
            if let egui::Event::Key { .. } = e {}
        }
        // modifiers
        let m = ctx.input(|i| i.modifiers);
        for (on, name) in [(m.shift, "LShift"), (m.ctrl, "LCtrl"), (m.alt, "LAlt")] {
            let rc = crate::nd104::find_key(name).unwrap();
            if on != self.pc_keys.contains(&rc) {
                if on { self.pc_keys.insert(rc); } else { self.pc_keys.remove(&rc); }
                self.set_key(rc, on);
            }
        }
    }
}

impl EmuPanel {
    /// Draw the emulator inside `outer` (it fills the area it gets).
    pub fn ui(&mut self, outer: &mut egui::Ui) {
        let ctx_owned = outer.ctx().clone();
        let ctx = &ctx_owned;
        // KBEMU_AUTOTEST=fnknob: after start-up, click Fn (latched) then "Knob ▶", like a user
        if std::env::var("KBEMU_AUTOTEST").is_ok_and(|v| v == "fnknob") {
            let t = self.started.elapsed().as_secs_f32();
            let step = self.autotest_step;
            if step == 0 && t > 14.0 { self.latched.insert((5, 10)); self.set_key((5, 10), true); self.autotest_step = 1; eprintln!("[autotest] Fn latched at {t:.1}s"); }
            if step == 1 && t > 15.0 { self.turn(1); self.autotest_step = 2; eprintln!("[autotest] Knob > at {t:.1}s"); }
            if step == 2 && t > 19.0 { self.turn(1); self.autotest_step = 3; eprintln!("[autotest] Knob > again at {t:.1}s"); }
            if step == 3 && t > 22.0 {
                self.autotest_step = 4;
                let g = self.shared.lock().unwrap();
                for l in g.snap.screen.iter().filter(|l| !l.contains("status:")).take(20) { eprintln!("[autotest] kb->screen {l}"); }
                drop(g);
                let sg = self.screen.lock().unwrap();
                for l in sg.log.iter().filter(|l| l.contains("keypad") || l.contains("Output") || l.contains("page") || l.contains("uart")).rev().take(20) { eprintln!("[autotest] screen log {l}"); }
                eprintln!("[autotest] screen ms {:.0} mhz {:.0} knob_angle {} shown {}", sg.ms, sg.mhz, self.knob_angle, self.knob_shown);
            }
        }
        ctx.request_repaint_after(Duration::from_millis(33));
        self.hint = std::mem::take(&mut self.hint_next);
        if let Ok(req) = std::env::var("KBEMU_SHOT_REQ") {
            if std::path::Path::new(&req).exists() {
                let _ = std::fs::remove_file(&req);
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            }
            let shots: Vec<std::sync::Arc<egui::ColorImage>> = ctx.input(|i| i.events.iter().filter_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }).collect());
            for img in shots {
                let rgb: Vec<u8> = img.pixels.iter().flat_map(|c| [c.r(), c.g(), c.b()]).collect();
                let out = std::env::var("KBEMU_SHOT_OUT").unwrap_or("/tmp/kbemu-shot.png".into());
                let _ = std::fs::write(out, crate::panel::png(img.size[0], img.size[1], &rgb));
            }
        }
        self.pc_keyboard(ctx);
        let (scr_frame, scr_no, _scr_ms, scr_speed, scr_mhz, scr_halted, scr_log) = {
            let g = self.screen.lock().unwrap();
            (if g.frame_no != self.screen_frame_no { Some(g.frame.clone()) } else { None }, g.frame_no, g.ms, g.speed, g.mhz, g.halted.clone(), g.log.iter().rev().take(300).cloned().collect::<Vec<_>>())
        };
        if let Some(f) = scr_frame {
            if f.len() == 320 * 172 * 3 {
                let img = egui::ColorImage::from_rgb([320, 172], &f);
                match &mut self.screen_tex {
                    Some(t) => t.set(img, egui::TextureOptions::LINEAR),
                    None => self.screen_tex = Some(ctx.load_texture("nd104-screen", img, egui::TextureOptions::LINEAR)),
                }
            }
            self.screen_frame_no = scr_no;
        }
        let snap = {
            let g = self.shared.lock().unwrap();
            Snap {
                leds: g.snap.leds.clone(),
                ms: g.snap.ms,
                speed: g.snap.speed,
                configured: g.snap.configured,
                halted: g.snap.halted.clone(),
                dfu: g.snap.dfu,
                reboots: g.snap.reboots,
                reports: g.snap.reports.iter().take(200).cloned().collect(),
                fwlog: g.snap.fwlog.clone(),
                screen: g.snap.screen.iter().take(200).cloned().collect(),
                battery: g.snap.battery,
                caps: g.snap.caps,
                flash_log: g.snap.flash_log.clone(),
                flashing: g.snap.flashing,
                kb_state: g.snap.kb_state.clone(),
                dfu_watch: g.snap.dfu_watch,
                cable: g.snap.cable,
                events: g.snap.events.clone(),
                off: g.snap.off,
                air: g.snap.air.clone(),
                air_bt: g.snap.air_bt,
                air_dongle: g.snap.air_dongle,
                air_range: g.snap.air_range,
                air_paired: g.snap.air_paired,
            }
        };
        let recent: Vec<&String> = snap.events.iter().filter(|(t, _)| t.elapsed() < Duration::from_secs(10)).map(|(_, e)| e).collect();
        if !recent.is_empty() || snap.off {
            egui::TopBottomPanel::top("emu_banner").show_inside(outer, |ui| {
                if snap.off {
                    ui.colored_label(egui::Color32::from_rgb(255, 200, 80), "Keyboard is OFF (deep sleep). Press any key or turn the knob to wake it.");
                }
                for e in recent {
                    ui.colored_label(egui::Color32::from_rgb(255, 200, 80), format!("● {e}"));
                }
            });
        }
        egui::TopBottomPanel::top("emu_top").show_inside(outer, |ui| {
            ui.add_space(4.0);
            // ---- 1. status strip ----
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let ok = egui::Color32::from_rgb(120, 220, 140);
                let warn = egui::Color32::from_rgb(255, 190, 90);
                let bad = egui::Color32::from_rgb(255, 120, 120);
                chip(ui, "Keyboard", &format!("{:.0}% real time", snap.speed * 100.0), if snap.speed > 0.9 { ok } else { warn })
                    .on_hover_text(format!("emulated {:.1} s", snap.ms / 1000.0));
                let (usb, uc) = if !snap.cable { ("unplugged (battery)", warn) } else if snap.configured { ("connected", ok) } else { ("not connected", warn) };
                chip(ui, "USB", usb, uc);
                match &scr_halted {
                    Some(h) => { chip(ui, "Screen", &format!("stopped: {h}"), bad); }
                    None => {
                        chip(ui, "Screen", &format!("{:.0}% real time · {:.0} MHz", scr_speed * 100.0, scr_mhz), if scr_speed > 0.9 { ok } else { warn })
                            .on_hover_text("Time on the screen chip follows the wall clock. If this PC can't run all 120 M instructions/s, the chip is emulated as a slower-clocked one: clock, timers and animations stay real-time, only redraws are less frequent.");
                    }
                }
                match &self.bridge {
                    Some(b) => { chip(ui, "Studio link", &format!("{} connected", b.client_count()), if b.client_count() > 0 { ok } else { egui::Color32::GRAY })
                        .on_hover_text(format!("Chilkey ND104 Studio and the nd104 engine reach this emulated keyboard on 127.0.0.1:{} (Studio sidebar: Talk to = Emulator)", b.port)); }
                    None => { chip(ui, "Studio link", "off (port taken)", warn); }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let info = egui::Color32::from_rgb(140, 210, 255); let _ = info;
                chip(ui, "Mode", &snap.kb_state.trim_start_matches("Mode: ").replace(" | ", " · "), info);
                chip(ui, "Battery", &snap.battery.map(|b| format!("{b}%")).unwrap_or("-".into()), egui::Color32::GRAY);
                if snap.reboots > 0 { chip(ui, "Reboots", &snap.reboots.to_string(), egui::Color32::GRAY); }
                if !self.latched.is_empty() {
                    chip(ui, "Held", &self.latched.iter().map(|(r, c)| legend(*r, *c)).collect::<Vec<_>>().join(" + "), egui::Color32::from_rgb(255, 215, 0));
                }
            });
            ui.add_space(4.0);
            // ---- 2. testing toolbar ----
            ui.horizontal_wrapped(|ui| {
                let hold_txt = if self.hold_mode { "✋ Hold keys: ON" } else { "✋ Hold keys" };
                if ui.add(egui::Button::new(egui::RichText::new(hold_txt).strong()).selected(self.hold_mode)).on_hover_text("ON: every key you click stays pressed until you click it again, so you can build any combo (Space + Backspace, Fn + Z held, ...). Held keys are outlined in yellow.").clicked() {
                    self.hold_mode = !self.hold_mode;
                }
                if ui.add_enabled(!self.latched.is_empty() || self.knob_held, egui::Button::new(format!("Release all ({})", self.latched.len()))).clicked() {
                    for rc in std::mem::take(&mut self.latched) { self.set_key(rc, false); }
                    if self.knob_held { self.knob_held = false; self.send(Ev::KnobPress(false)); }
                }
                if ui.button("Knob ◀").on_hover_text("Turn the knob one click to the left").clicked() { self.turn(-1); }
                if ui.button("Knob ▶").on_hover_text("Turn the knob one click to the right").clicked() { self.turn(1); }
                ui.separator();
                if ui.button(if snap.cable { "🔌 Unplug USB" } else { "🔌 Plug in USB" }).on_hover_text("Like pulling / plugging the real cable: the PC loses the keyboard and the firmware sees USB power go away").clicked() {
                    self.send(Ev::Cable(!snap.cable));
                }
                // the emulated PC's wireless side (Bluetooth 1-3 with Fn + Z / X / C, 2.4G with Fn + V)
                if ui.add(egui::Button::new(if snap.air_bt { "🔵 PC Bluetooth: on" } else { "🔵 PC Bluetooth: off" }).selected(snap.air_bt))
                    .on_hover_text("The emulated PC's Bluetooth. Off drops a Bluetooth connection (the keyboard goes back to looking for its PC); on, a paired slot reconnects by itself").clicked() {
                    self.send(Ev::AirHostBt(!snap.air_bt));
                }
                if ui.add(egui::Button::new(if snap.air_dongle { "📡 2.4G receiver: in" } else { "📡 2.4G receiver: out" }).selected(snap.air_dongle))
                    .on_hover_text("The 2.4G USB receiver in the emulated PC. Pulling it drops a 2.4G connection").clicked() {
                    self.send(Ev::AirDongle(!snap.air_dongle));
                }
                if ui.add(egui::Button::new(if snap.air_range { "🚶 In range" } else { "🚶 Out of range" }).selected(!snap.air_range))
                    .on_hover_text("Carry the keyboard out of radio range: the wireless link times out; back in range, it reconnects").clicked() {
                    self.send(Ev::AirRange(!snap.air_range));
                }
                if ui.button("🔗 Pair").on_hover_text("Pair the emulated PC with the keyboard while it's in pairing mode (a new Bluetooth slot, or after holding Fn + Z/X/C or Fn + V for 3 s)").clicked() {
                    self.send(Ev::AirPair);
                }
                ui.menu_button("Forget…", |ui| {
                    for (i, n) in ["Bluetooth 1", "Bluetooth 2", "Bluetooth 3", "2.4G receiver"].iter().enumerate() {
                        if ui.add_enabled(snap.air_paired[i], egui::Button::new(format!("Forget {n}"))).clicked() { self.send(Ev::AirForget(i as u8 + 1)); ui.close(); }
                    }
                }).response.on_hover_text("Make the emulated PC forget a pairing (like removing the device in the PC's Bluetooth settings)");
                ui.label(egui::RichText::new(&snap.air).color(if snap.air.contains("connected to") { egui::Color32::from_rgb(110, 200, 140) } else { egui::Color32::from_gray(170) }));
                let before = self.battery;
                ui.add(egui::Slider::new(&mut self.battery, 0..=100).suffix("%").text("battery")).on_hover_text("Battery charge the keyboard measures (matters when the cable is unplugged)");
                if self.battery != before {
                    self.send(Ev::Battery(self.battery));
                }
            });
            ui.horizontal_wrapped(|ui| {
                if ui.button(if self.show_back { "Show top" } else { "Show underside" }).on_hover_text("Flip the keyboard over to see the bottom and its two light strips").clicked() { self.show_back = !self.show_back; }
                match self.record_now() {
                    Some((_, secs, _)) => if ui.button(egui::RichText::new(format!("⏹ Stop recording ({secs:.0} s)")).color(egui::Color32::from_rgb(255, 110, 110))).clicked() { self.record_stop(); },
                    None => {
                        if ui.button("⏺ Record the screen").on_hover_text("Make a video of the emulated screen (MP4, 1280 x 688, real speed): for Reddit and the like. Saved in your Videos folder.").clicked() {
                            self.record_start(recording_path());
                        }
                        if ui.button("⏺ GIF").on_hover_text("Record an animated GIF of the screen (640 x 344, 25 frames a second): for GitHub READMEs. Saved in your Videos folder.").clicked() {
                            self.record_start(gif_path());
                        }
                    }
                }
                if ui.button("📷 Screenshot").on_hover_text("Save what the screen shows now as a PNG (1280 x 688, sharp pixels) in your Pictures folder").clicked() {
                    self.rec_msg = Some(self.screenshot(&screenshot_path(), 4).unwrap_or_else(|e| format!("Screenshot failed: {e}")));
                }
                if let Some(r) = self.record_result() { self.rec_msg = Some(match r { Ok(m) => m, Err(e) => format!("Recording failed: {e}") }); }
                if let Some(m) = &self.rec_msg { ui.label(egui::RichText::new(m).color(egui::Color32::from_gray(190))); }
                ui.checkbox(&mut self.show_fn, "Fn legends").on_hover_text("Show every combination: Fn keys in blue (their Fn function in blue, Fn + Right Shift in purple), combinations without Fn outlined in orange");
                egui::ComboBox::from_id_salt("colourway").selected_text(if self.colourway == Colourway::Black { "Black" } else { "Light grey" }).width(90.0).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.colourway, Colourway::Black, "Black");
                    ui.selectable_value(&mut self.colourway, Colourway::Grey, "Light grey");
                });
            });
            ui.add_space(2.0);
            // ---- 3. firmware (collapsible) ----
            let kb_label = self.presets.iter().find(|p| p.1 == self.fw_path).map(|p| p.0.clone()).unwrap_or("custom file".into());
            let scr_label = self.scr_presets.iter().find(|p| p.1 == self.scr_mcu).map(|p| p.0.clone()).unwrap_or("custom file".into());
            egui::CollapsingHeader::new(egui::RichText::new(format!("⚙ Firmware  ·  keyboard: {}  ·  screen: {}", short_label(&kb_label), short_label(&scr_label))).strong())
                .id_salt("emu_fw").default_open(false).show(ui, |ui| {
                egui::Grid::new("emu_fw_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                    ui.label("Keyboard");
                    ui.horizontal_wrapped(|ui| {
                        egui::ComboBox::from_id_salt("fwpick").selected_text(&kb_label).width(320.0).show_ui(ui, |ui| {
                            for (label, path) in self.presets.clone() {
                                if ui.selectable_label(self.fw_path == path, label).clicked() { self.fw_path = path; }
                            }
                        });
                        if ui.button("Run it").on_hover_text("Restart the emulated keyboard on the chosen firmware (keeps its saved settings)").clicked() {
                            self.load_fw();
                        }
                        if ui.add_enabled(!snap.flashing, egui::Button::new("Flash it (DFU)")).on_hover_text("Update the emulated keyboard with the chosen file the way the real one is updated: LShift+RShift+B into update mode, DFU download at 0x6000, reboot, then every check").clicked() {
                            self.flash_fw();
                        }
                        if ui.add_enabled(!snap.flashing, egui::Button::new(egui::RichText::new("⟲ Flash ORIGINAL").strong())).on_hover_text("One click: put Chilkey's original V3.0.14 back on the emulated keyboard via DFU").clicked() {
                            self.fw_path = self.orig_path.clone();
                            self.flash_fw();
                        }
                    });
                    ui.end_row();

                    ui.label("Behaviour");
                    ui.horizontal(|ui| {
                        let on_orig = self.fw_path == self.orig_path;
                        if ui.selectable_label(on_orig, "Original firmware").on_hover_text("Exactly what Chilkey ships").clicked() && !on_orig {
                            self.fw_path = self.orig_path.clone();
                            self.load_fw();
                        }
                        let on_man = self.fw_path == self.manual_path;
                        if ui.add_enabled(std::path::Path::new(&self.manual_path).exists(), egui::Button::selectable(on_man, "Manual-matching")).on_hover_text("The original firmware with the hold times changed to what Chilkey's manual says: factory reset Space+Backspace 3 s (firmware: 5 s), deep sleep Fn+Caps 5 s (firmware: 3 s). Everything else identical. Built with kbpatch, passes kbcheck.").clicked() && !on_man {
                            self.fw_path = self.manual_path.clone();
                            self.load_fw();
                        }
                    });
                    ui.end_row();

                    ui.label("Keyboard file");
                    ui.horizontal_wrapped(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.fw_path).desired_width(420.0));
                        if ui.button("Load / reboot").clicked() {
                            match std::fs::read(&self.fw_path) {
                                Ok(img) => {
                                    let mut g = self.shared.lock().unwrap();
                                    g.restart = Some(img);
                                    g.events.clear();
                                    self.latched.clear();
                                }
                                Err(e) => *self.check_out.lock().unwrap() = format!("cannot read firmware: {e}"),
                            }
                        }
                        let fl = ui.add_enabled(!snap.flashing, egui::Button::new(if snap.flashing { "Flashing..." } else { "Flash + test file" }))
                            .on_hover_text("Flash the file in the box onto the emulated keyboard exactly like the real one: enter update mode, DFU write at 0x6000 keeping your settings, reboot, then test everything and show errors");
                        if fl.clicked() {
                            match std::fs::read(&self.fw_path) {
                                Ok(img) => {
                                    self.send(Ev::Flash(self.fw_path.clone(), img));
                                    self.tab = 3;
                                    self.latched.clear();
                                }
                                Err(e) => {
                                    self.shared.lock().unwrap().snap.flash_log = vec![format!("FAIL cannot read {}: {e}", self.fw_path)];
                                    self.tab = 3;
                                }
                            }
                        }
                        if ui.button("DFU combo (LShift+RShift+B)").clicked() {
                            self.send(Ev::Dfu);
                        }
                    });
                    ui.end_row();

                    ui.label("Screen");
                    ui.horizontal_wrapped(|ui| {
                        let before = self.scr_mcu.clone();
                        egui::ComboBox::from_id_salt("scrpick").selected_text(&scr_label).width(320.0).show_ui(ui, |ui| {
                            for (label, path) in self.scr_presets.clone() {
                                if ui.selectable_label(self.scr_mcu == path, label).clicked() { self.scr_mcu = path; }
                            }
                        });
                        if self.scr_mcu != before {
                            if let (Ok(m), Ok(u)) = (std::fs::read(&self.scr_mcu), std::fs::read(&self.scr_ui)) { self.screen.lock().unwrap().restart = Some((m, u)); }
                        }
                        if ui.button("Update screen (DFU)").on_hover_text("Like: dfu-util -d 5542:1000 -s 0x8000 -D MCU.bin  then  -s 0x70080000:leave -D UI.bin").clicked() {
                            let mcu = std::fs::read(&self.scr_mcu);
                            let ui_bin = std::fs::read(&self.scr_ui);
                            let mut log = vec![format!("$ dfu-util -a 0 -d 5542:1000 -s 0x8000 -D \"{}\"", self.scr_mcu), format!("$ dfu-util -a 0 -d 5542:1000 -s 0x70080000:leave -D \"{}\"", self.scr_ui)];
                            match (mcu, ui_bin) {
                                (Ok(m), Ok(u)) => {
                                    let w0 = m.get(..4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).unwrap_or(0);
                                    let w1 = m.get(4..8).map(|b| u32::from_le_bytes(b.try_into().unwrap())).unwrap_or(0);
                                    if !(0x2000_0000..0x2010_0000).contains(&w0) || w1 & 1 == 0 {
                                        log.push("FAIL the MCU file is not a screen firmware (no ARM vector table). It was not written.".into());
                                    } else if m.len() > 0x78000 {
                                        log.push(format!("FAIL MCU file too big ({} bytes)", m.len()));
                                    } else {
                                        log.push(format!("Download MCU [=========================] 100%  {} bytes at 0x8000", m.len()));
                                        log.push(format!("Download UI  [=========================] 100%  {} bytes at 0x70080000", u.len()));
                                        log.push("Screen restarts on the new firmware (its saved settings are kept). Watch the Screen tab.".into());
                                        let mut g = self.screen.lock().unwrap();
                                        g.restart = Some((m, u));
                                        g.log.clear();
                                    }
                                }
                                (Err(e), _) | (_, Err(e)) => log.push(format!("FAIL cannot open screen file: {e}")),
                            }
                            self.shared.lock().unwrap().snap.flash_log.extend(log);
                            self.tab = 3;
                        }
                        if ui.button("Load / reboot screen").clicked() {
                            match (std::fs::read(&self.scr_mcu), std::fs::read(&self.scr_ui)) {
                                (Ok(m), Ok(u)) => {
                                    let mut g = self.screen.lock().unwrap();
                                    g.restart = Some((m, u));
                                    g.log.clear();
                                    g.files = (self.scr_mcu.clone(), self.scr_ui.clone());
                                }
                                _ => self.shared.lock().unwrap().snap.flash_log = vec![format!("FAIL cannot read screen firmware {} / {}", self.scr_mcu, self.scr_ui)],
                            }
                        }
                    });
                    ui.end_row();

                    ui.label("Screen files");
                    ui.horizontal_wrapped(|ui| {
                        ui.label("MCU");
                        ui.add(egui::TextEdit::singleline(&mut self.scr_mcu).desired_width(300.0));
                        ui.label("UI");
                        ui.add(egui::TextEdit::singleline(&mut self.scr_ui).desired_width(300.0));
                    });
                    ui.end_row();

                    ui.label("Saved settings");
                    if ui.button("Reset saved settings").on_hover_text("Forget the keyboard's and screen's saved settings (like a factory-new keyboard) and restart both").clicked() {
                        let d = self.pdir.clone();
                        let _ = std::fs::remove_file(d.join("keyboard_eeprom.bin"));
                        let _ = std::fs::remove_file(d.join("screen_settings.bin"));
                        if let Ok(img) = std::fs::read(&self.fw_path) { self.shared.lock().unwrap().restart = Some(img); }
                        if let (Ok(m), Ok(u)) = (std::fs::read(&self.scr_mcu), std::fs::read(&self.scr_ui)) { self.screen.lock().unwrap().restart = Some((m, u)); }
                        self.latched.clear();
                    }
                    ui.end_row();
                });
            });
            ui.add_space(4.0);
            if snap.dfu {
                egui::Frame::new().fill(egui::Color32::from_rgb(20, 45, 70)).inner_margin(8.0).corner_radius(6.0).show(ui, |ui| {
                    ui.label(egui::RichText::new("KEYBOARD IN UPDATE MODE (DFU 5542:0104) - the keys and lights are off, like the real one").strong().color(egui::Color32::from_rgb(140, 210, 255)));
                    ui.horizontal(|ui| {
                        ui.label("Firmware to download:");
                        if self.dfu_path.is_empty() { self.dfu_path = self.fw_path.clone(); }
                        ui.add(egui::TextEdit::singleline(&mut self.dfu_path).desired_width(520.0));
                        if ui.button("Download (dfu-util ... -s 0x6000:leave)").clicked() {
                            match std::fs::read(&self.dfu_path) {
                                Ok(img) => { self.send(Ev::DfuDownload(self.dfu_path.clone(), img)); self.tab = 3; }
                                Err(e) => self.shared.lock().unwrap().snap.flash_log.push(format!("FAIL dfu-util: cannot open {}: {e}", self.dfu_path)),
                            }
                        }
                        if ui.button("Leave without updating").clicked() { self.send(Ev::DfuLeave); }
                    });
                    ui.label("Tip: the Flash tab shows the dfu-util output and whether the new firmware starts.");
                });
            } else if let Some(h) = &snap.halted {
                ui.colored_label(egui::Color32::from_rgb(255, 120, 120), format!("STOPPED: {h}"));
                if ui.button("Recovery: force bootloader (update mode)").clicked() { self.send(Ev::DfuForce); }
            }
        });
        egui::CentralPanel::default().show_inside(outer, |ui| {
            self.keyboard(ui, &snap);
            ui.label("Click a key to tap it. Press and hold a key for half a second (or right-click it) and it stays held, outlined in yellow, so you can hold several for a combo; click it again to let go. Blue = Fn function, purple = Fn+Right Shift. Knob: scroll/drag = turn, click = press, right-click = hold. Your own keyboard works too.");
            ui.horizontal(|ui| {
                for (i, t) in ["USB reports", "Firmware log", "Screen link", "Flash", "Screen", "Key functions"].iter().enumerate() {
                    ui.selectable_value(&mut self.tab, i, *t);
                }
            });
            egui::ScrollArea::vertical().auto_shrink([false; 2]).stick_to_bottom(self.tab == 1).show(ui, |ui| {
                ui.style_mut().override_font_id = Some(egui::FontId::monospace(12.0));
                match self.tab {
                    0 => for l in &snap.reports { ui.label(l); },
                    1 => { ui.label(&snap.fwlog); }
                    2 => {
                        ui.label("The screen is its own MCU (UB32F341S); this is what the keyboard sends it:");
                        for l in &snap.screen { ui.label(l); }
                    }
                    5 => {
                        ui.heading("ND104 key functions (Chilkey manual)");
                        ui.label("Hover a row to see which keys to press. \"Do it\" presses it on the emulated keyboard; the real firmware does the rest.");
                        let k = |n: &str| crate::nd104::find_key(n).unwrap_or((0, 0));
                        let f = (5usize, 10usize);
                        let rs = k("RShift");
                        type Row = (&'static str, &'static str, Vec<(usize, usize)>, f64);
                        let groups: Vec<(&str, Vec<Row>)> = vec![
                            ("Connection", vec![
                                ("Fn + Space", "Wired USB mode. Only works with the cable in (without it the keyboard stays on wireless, as Chilkey warns). Plugging the cable in while on Bluetooth/2.4G does NOT switch by itself; USB only wins at power-on", vec![f, k("Space")], 100.0),
                                ("Fn + Z", "Bluetooth 1", vec![f, k("Z")], 100.0),
                                ("Fn + X", "Bluetooth 2", vec![f, k("X")], 100.0),
                                ("Fn + C", "Bluetooth 3", vec![f, k("C")], 100.0),
                                ("Fn + Z / X / C, hold 3 s", "Pair that Bluetooth slot: after 3 s the key flashes green about 4x a second (the radio itself is not emulated)", vec![f, k("Z")], 4000.0),
                                ("Fn + V", "2.4G mode (USB receiver)", vec![f, k("V")], 100.0),
                                ("Fn + V, hold 3 s", "Pair the 2.4G receiver: after 3 s V flashes purple", vec![f, k("V")], 4000.0),
                            ]),
                            ("System", vec![
                                ("Fn + Q, hold 3 s", "Windows layout (default)", vec![f, k("Q")], 3200.0),
                                ("Fn + W, hold 3 s", "Mac layout (Win/Alt behave as Cmd/Option)", vec![f, k("W")], 3200.0),
                                ("Fn + N", "Switch 6-key / N-key rollover", vec![f, k("N")], 100.0),
                                ("Fn + Win", "Lock / unlock the Windows key (its light turns white when locked)", vec![f, k("LGui")], 100.0),
                                ("Fn + Caps Lock, hold 3 s", "Deep sleep (on battery): switches off when you let go; any key or turning the knob wakes it. Manual says 5-8 s and that USB wakes it; the firmware does it after 3 s and only arms key/knob wake", vec![f, k("Caps")], 3500.0),
                                ("Space + Backspace, hold 5.5 s", "Factory reset: settings and keymap back to default; all lights go dark and Fn flashes purple. Chilkey's page says 3-5 s but the original firmware needs 5.5 s (the Manual-matching firmware: 3.5 s). With the mouse: press and hold Space, then Backspace, to hold both, or use Do it", vec![k("Space"), k("Bksp")], 5600.0),
                                ("Left Shift + Right Shift + B", "Keyboard firmware update mode (DFU). This is QMK's 'Command' feature; Left Shift + Right Shift + Esc does the same", vec![k("LShift"), rs, k("B")], 150.0),
                            ]),
                            ("Battery", vec![
                                ("Fn + Backspace, hold", "Battery level on the 1-0 keys in green while held (1 = 10% ... 0 = 100%). Set the level with the % battery slider", vec![f, k("Bksp")], 3000.0),
                                ("Fn + M", "Charging light on / off (Fn breathes green while charging: cable in and battery below 100%)", vec![f, k("M")], 100.0),
                                ("Fn + Right Shift + H", "Backlight limit on battery: dimmed (default) / full", vec![f, rs, k("H")], 100.0),
                            ]),
                            ("Key backlight", vec![
                                ("Fn + Up", "Brighter", vec![f, k("Up")], 100.0),
                                ("Fn + Down", "Dimmer", vec![f, k("Down")], 100.0),
                                ("Fn + Right", "Effect faster", vec![f, k("Right")], 100.0),
                                ("Fn + Left", "Effect slower", vec![f, k("Left")], 100.0),
                                ("Fn + ]", "Next effect", vec![f, k("]")], 100.0),
                                ("Fn + \\", "Backlight on / off", vec![f, k("\\")], 100.0),
                                ("Fn + P", "Colour (hue) +", vec![f, k("P")], 100.0),
                                ("Fn + ;", "Colour (hue) -", vec![f, k(";")], 100.0),
                                ("Fn + [", "Saturation +", vec![f, k("[")], 100.0),
                                ("Fn + '", "Saturation -", vec![f, k("'")], 100.0),
                                ("Fn + /, hold 3 s", "LED lamp test (any non-arrow key exits)", vec![f, k("/")], 3200.0),
                            ]),
                            ("Light bars (under Del/End/PgDn and along the bottom)", vec![
                                ("Fn + Right Shift + Up", "Light bars brighter", vec![f, rs, k("Up")], 100.0),
                                ("Fn + Right Shift + Down", "Light bars dimmer", vec![f, rs, k("Down")], 100.0),
                                ("Fn + Right Shift + ]", "Next light-bar effect", vec![f, rs, k("]")], 100.0),
                                ("Fn + Right Shift + \\", "Light bars on / off", vec![f, rs, k("\\")], 100.0),
                                ("Fn + Right Shift + P / ;", "Light-bar colour + / - (only on light-bar effects 15 and up; the default rainbow effects ignore it)", vec![f, rs, k("P")], 100.0),
                                ("Fn + Right Shift + [ / '", "Light-bar saturation + / -", vec![f, rs, k("[")], 100.0),
                                ("Fn + Right Shift + L", "Default startup lighting effect off / on (Chilkey's wording). Saved as a flag; the keyboard's own lighting looks the same either way, so it most likely decides whether Windows Dynamic Lighting takes over (needs a Windows PC)", vec![f, rs, k("L")], 100.0),
                            ]),
                            ("Screen", vec![
                                ("Fn + PgUp", "Next screen page (or Fn + turn the knob)", vec![f, k("PgUp")], 100.0),
                                ("Fn + PgDn", "Previous screen page", vec![f, k("PgDn")], 100.0),
                                ("Fn + Delete", "Screen on / off (or Fn + press the knob)", vec![f, k("Del")], 100.0),
                                ("Fn + Calc", "Calculator mode (Num Lock = CE while in it)", vec![f, k("Calc")], 100.0),
                                ("Fn + Right Shift + Delete", "Show typed keys on the screen: on / off (also Fn + Right Shift + press the knob)", vec![f, rs, k("Del")], 100.0),
                                ("Fn + Enter", "Screen menu: enter / confirm. Original firmware BUG: it also toggles the calculator (missing break after LCD_ENTER); fixed in the lcd-enter-fix firmware", vec![f, k("Enter")], 100.0),
                                ("Fn + Right Shift + Enter", "Screen menu: back", vec![f, rs, k("Enter")], 100.0),
                                ("Fn + Right Shift + PgUp", "Screen brighter", vec![f, rs, k("PgUp")], 100.0),
                                ("Fn + Right Shift + PgDn", "Screen dimmer", vec![f, rs, k("PgDn")], 100.0),
                                ("Fn + F13", "Restart the screen (hold 3 s = screen update mode; Fn + Right Shift + F13 = screen factory reset)", vec![f, k("F13")], 100.0),
                            ]),
                            ("Knob", vec![
                                ("Turn", "Volume up / down, one step per click (20 clicks per turn; scroll or drag the knob here)", vec![], 0.0),
                                ("Press", "Mute (click the knob)", vec![(6, 9)], 80.0),
                                ("Fn + turn", "Change screen page", vec![], 0.0),
                                ("Fn + press", "Screen on / off", vec![f, (6, 9)], 80.0),
                                ("Fn + Right Shift + press", "Typed keys on the screen on / off", vec![f, rs, (6, 9)], 80.0),
                            ]),
                            ("Power (automatic)", vec![
                                ("Plug in USB", "Charging (below 100%): Fn breathes green. USB power: never sleeps", vec![], 0.0),
                                ("On battery, 10 min idle", "Sleeps: lights off, full power-down. Any key or the knob wakes it, but it restarts, so Bluetooth reconnects (the manual says the connection stays active; the firmware powers off fully)", vec![], 0.0),
                            ]),
                            ("Hidden QMK 'Command' keys: Left Shift + Right Shift + ... (left on by Chilkey)", vec![
                                ("LShift + RShift + B / Esc", "Firmware update mode (DFU); the keyboard stops typing until updated or 3 min pass", vec![k("LShift"), rs, k("Esc")], 150.0),
                                ("LShift + RShift + Backspace", "WIPES saved settings and your VIA/Vial keymap without warning", vec![k("LShift"), rs, k("Bksp")], 150.0),
                                ("LShift + RShift + 1...9 / F1...F9", "Makes that layer the base layer: plain keys then do Fn functions (arrows change lighting, Z jumps to Bluetooth...). LShift + RShift + 0 or ` undoes it; lost on power-off", vec![k("LShift"), rs, k("1")], 150.0),
                                ("LShift + RShift + 0 / `", "Back to the normal base layer", vec![k("LShift"), rs, k("0")], 150.0),
                                ("LShift + RShift + N", "N-key rollover on / off", vec![k("LShift"), rs, k("N")], 150.0),
                                ("LShift + RShift + E / S / V / D / X / K / M / C", "Debug printouts on the internal debug port (harmless); C opens a debug console", vec![], 0.0),
                            ]),
                        ];
                        for (title, rows) in groups {
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new(title).strong().size(16.0).color(egui::Color32::from_rgb(140, 210, 255)));
                            egui::Grid::new(title).striped(true).num_columns(3).min_col_width(60.0).max_col_width((ui.available_width() - 340.0).max(300.0)).show(ui, |ui| {
                                for (combo, what, keys, hold) in rows {
                                    let r1 = ui.label(egui::RichText::new(combo).monospace().strong());
                                    let r2 = ui.add(egui::Label::new(what).wrap());
                                    if !keys.is_empty() {
                                        if ui.button("Do it").clicked() { self.send(Ev::Combo(keys.clone(), hold)); }
                                    } else {
                                        ui.label("");
                                    }
                                    if r1.hovered() || r2.hovered() { self.hint_next = keys.clone(); if combo.starts_with("Fn + turn") || combo == "Turn" { self.hint_next.push((6, 9)); if combo.starts_with("Fn") { self.hint_next.push(f); } } }
                                    ui.end_row();
                                }
                            });
                        }
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new("Indicator lights").strong().size(16.0).color(egui::Color32::from_rgb(140, 210, 255)));
                        ui.label("Fn key flashing red = low battery  -  flashing green = charging (off when full)  -  Caps Lock glows red when on  -  number row 1-0 = battery level  -  a slot key flashing fast = Bluetooth pairing.");
                    }
                    4 => {
                        if let Some(t) = &self.screen_tex {
                            ui.image((t.id(), egui::vec2(640.0, 344.0)));
                        }
                        ui.label("Screen MCU log (its own firmware, newest first):");
                        for l in &scr_log { ui.label(l); }
                    }
                    _ => {
                        if snap.flash_log.is_empty() {
                            ui.label("Put a firmware path in the box at the top and press \"Flash firmware (simulated)\". Nothing touches your real keyboard.");
                        }
                        for l in &snap.flash_log {
                            let col = if l.starts_with("PASS") || l.starts_with("ok") { egui::Color32::from_rgb(120, 220, 140) }
                                else if l.starts_with("FAIL") || l.starts_with("STOP") || l.starts_with("== DO NOT") { egui::Color32::from_rgb(255, 110, 110) }
                                else if l.starts_with("WARN") { egui::Color32::from_rgb(255, 200, 90) }
                                else if l.starts_with("== SAFE") { egui::Color32::from_rgb(120, 200, 255) }
                                else { egui::Color32::from_gray(210) };
                            ui.colored_label(col, l);
                        }
                        if snap.flashing { ui.spinner(); }
                    }
                }
            });
        });
    }
}

impl EmuPanel {
    /// Start the emulated keyboard and screen (background threads) on firmware `fw`
    /// (default: Chilkey's original V3.0.14).
    pub fn new(fw: Option<String>) -> EmuPanel {
        Self::try_new(EmuOptions { keyboard_fw: fw, ..Default::default() }).unwrap_or_else(|e| panic!("{e}"))
    }

    /// Start the emulator; Err (with a plain-language reason) if a firmware file is missing.
    pub fn try_new(o: EmuOptions) -> Result<EmuPanel, String> {
    let fw = o.keyboard_fw.clone().unwrap_or_else(crate::fwpaths::stock);
    let image = std::fs::read(&fw).map_err(|e| format!("Chilkey's keyboard firmware isn't at {fw} ({e})."))?;
    let home = std::env::var("HOME").unwrap_or_default();
    // firmware choices for the picker
    let root = crate::fwpaths::kb_dir();
    let orig = root.join("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin");
    let orig_bytes = std::fs::read(&orig).unwrap_or_default();
    let mut presets: Vec<(String, String)> = vec![
        ("Original V3.0.14 (Chilkey, Jul 2026)".into(), orig.display().to_string()),
        ("Original V3.0.12 (Chilkey, May 2026)".into(), root.join("official/VN001_314A108_1V0_RGB_TYPE1_20260526.bin").display().to_string()),
    ];
    let desk = format!("{home}/Desktop/VN001_314A108_1V0_RGB_TYPE1_20260710.bin");
    if let Ok(d) = std::fs::read(&desk) {
        presets.push((format!("Your Desktop copy ({})", if d == orig_bytes { "identical to the original V3.0.14" } else { "DIFFERENT from the official file" }), desk));
    }
    let manual = root.join("mods/VN001_V3.0.14_manual-match.bin");
    if manual.exists() {
        presets.push(("Manual-matching V3.0.14 (original + 2 timing patches)".into(), manual.display().to_string()));
    }
    if let Ok(rd) = std::fs::read_dir(root.join("mods")) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "bin") && p != manual {
                presets.push((format!("Mod: {}", p.file_name().unwrap().to_string_lossy()), p.display().to_string()));
            }
        }
    }
    // screen firmware: Chilkey's official file as bundled in Chilkey ND104 Studio (default), or the
    // identical copy in ~/nd104/firmware/official; modded builds are offered in the picker
    let studio = format!("{home}/Desktop/chillkey nd104 studio/source/firmware/official");
    let off_dir = if std::path::Path::new(&format!("{studio}/ND104_SCREEN_MCU_CF_320_172_V1.0.0_20260305.bin")).exists() { studio.clone() } else { format!("{home}/nd104/firmware/official") };
    let off_mcu = o.screen_mcu.clone().unwrap_or(format!("{off_dir}/ND104_SCREEN_MCU_CF_320_172_V1.0.0_20260305.bin"));
    let scr_mcu = std::env::var("KBEMU_SCREEN").unwrap_or(off_mcu.clone());
    let scr_ui = o.screen_ui.clone().unwrap_or(format!("{off_dir}/ND104_SCREEN_UI_320_172_V1.0.0_20251230.bin"));
    let mut scr_presets: Vec<(String, String)> = vec![("Official screen firmware (Chilkey)".into(), off_mcu)];
    for (label, f) in [("Modded: your Studio custom build", "ND104_SCREEN_custom.bin"), ("Modded: now-playing build", "ND104_SCREEN_MCU_CF_V1.2.2_nowplaying.bin")] {
        let p = format!("{home}/nd104/firmware/build/{f}");
        if std::path::Path::new(&p).exists() { scr_presets.push((label.into(), p)); }
    }
    let link = Arc::new(Mutex::new(Link::default()));
    let shared = Arc::new(Mutex::new(Emu { events: VecDeque::new(), snap: Snap::default(), restart: None, paused: false }));
    let sh = shared.clone();
    let lk = link.clone();
    let bridge = crate::bridge::Bridge::start_on(o.port.unwrap_or_else(crate::bridge::port)).ok();
    let pdir = profile_dir(o.profile.as_deref());
    let br = bridge.clone();
    let d1 = pdir.clone();
    std::thread::spawn(move || { PROFILE_DIR.with(|p| *p.borrow_mut() = Some(d1)); worker(sh, lk, image, br) });
    let screen = Arc::new(Mutex::new(ScreenState::default()));
    if std::env::var("KBEMU_NO_SCREEN").is_err() { if let (Ok(m), Ok(u)) = (std::fs::read(&scr_mcu), std::fs::read(&scr_ui)) {
        let st = screen.clone();
        let lk = link.clone();
        let d2 = pdir.clone();
        std::thread::spawn(move || { PROFILE_DIR.with(|p| *p.borrow_mut() = Some(d2)); screen_worker(st, lk, m, u) });
    } }
    Ok(EmuPanel { bridge, shared, fw_path: fw, scr_presets, presets, orig_path: orig.display().to_string(), manual_path: manual.display().to_string(), held: HashSet::new(), press_at: None, press_unlatched: false, oneshot: HashSet::new(), press_key: None, key_rects: Vec::new(), key_log: None, latched: HashSet::new(), pc_keys: HashSet::new(), tab: std::env::var("KBEMU_TAB").ok().and_then(|t| t.parse().ok()).unwrap_or(0), check_out: Arc::new(Mutex::new(String::new())),
        screen, rec_msg: None, pdir, big_tex: None, big_no: 0, screen_tex: None, screen_frame_no: 0, scr_mcu, scr_ui, knob_angle: 0.0, knob_shown: 0.0, battery: 80, layout: (egui::Vec2::ZERO, 1.0), knob_drag: None, knob_center: egui::Pos2::ZERO, knob_scroll: 0.0, knob_click: None, hold_mode: false, started: Instant::now(), autotest_step: 0, knob_held: false, hint: vec![], hint_next: vec![], show_back: std::env::var("KBEMU_BACK").is_ok(), show_fn: false, dfu_path: String::new(), colourway: if std::env::var("KBEMU_GREY").is_ok() { Colourway::Grey } else { Colourway::Black }, paint: None })
    }
}

/// Where the emulator gets its firmware (None = the usual places).
#[derive(Default, Clone)]
pub struct EmuOptions {
    pub keyboard_fw: Option<String>,
    pub screen_mcu: Option<String>,
    pub screen_ui: Option<String>,
    /// A second, separate emulator: its own saved settings (subfolder of ~/.config/nd104-emu) ...
    pub profile: Option<String>,
    /// ... and its own link port for Studio and the engine (default 47104 / $ND104_EMU_PORT).
    pub port: Option<u16>,
}

/// Thread-safe remote control of a running emulator (for background jobs in Studio).
#[derive(Clone)]
pub struct EmuHandle {
    screen: Arc<Mutex<ScreenState>>,
    ui_path: String,
}

impl EmuHandle {
    /// Install screen firmware on the emulated screen, like a DFU install on the real one: the screen
    /// restarts on the new file and keeps its saved settings. Waits until it has booted and drawn.
    pub fn install_screen_firmware(&self, mcu: &[u8], log: &mut dyn FnMut(&str)) -> Result<(), String> {
        if mcu.len() < 0x1000 || mcu.len() > 0x100000 {
            return Err(format!("{} bytes is not a screen firmware", mcu.len()));
        }
        let ui = std::fs::read(&self.ui_path).map_err(|e| format!("graphics file {}: {e}", self.ui_path))?;
        let ms0 = self.screen.lock().unwrap().ms;
        self.screen.lock().unwrap().restart = Some((mcu.to_vec(), ui));
        let mut restarted = false;
        let mut before = 0;
        log("Emulated screen restarting on the new firmware…");
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(40) {
            std::thread::sleep(Duration::from_millis(200));
            let g = self.screen.lock().unwrap();
            if let Some(h) = &g.halted {
                return Err(format!("the emulated screen stopped: {h}"));
            }
            if !restarted && g.ms < ms0 {
                restarted = true;
                before = g.frame_no;
            }
            if restarted && g.frame_no > before + 3 && g.ms > 3000.0 {
                return Ok(());
            }
        }
        Err("the emulated screen didn't draw anything within 40 s".into())
    }

    /// The emulated screen right now, as a PNG.
    pub fn screen_png(&self) -> Vec<u8> {
        let f = self.screen.lock().unwrap().frame.clone();
        if f.len() == 320 * 172 * 3 { crate::panel::png(320, 172, &f) } else { Vec::new() }
    }

    /// Recent lines from the emulated screen firmware's log.
    pub fn screen_log(&self, n: usize) -> Vec<String> {
        let g = self.screen.lock().unwrap();
        g.log.iter().rev().take(n).rev().cloned().collect()
    }
}

impl EmuPanel {
    /// Plug in (true) / pull out (false) the virtual USB cable, like the "Unplug USB" button.
    pub fn set_cable(&self, on: bool) { self.send(Ev::Cable(on)); }
    /// Press these keys in order, hold `hold_ms`, release (e.g. Fn + Z).
    pub fn combo(&self, keys: &[(usize, usize)], hold_ms: f64) { self.send(Ev::Combo(keys.to_vec(), hold_ms)); }
    /// The emulated PC's wireless side, like the buttons: Bluetooth on/off, receiver in/out, in range, pair now.
    pub fn air_host_bt(&self, on: bool) { self.send(Ev::AirHostBt(on)); }
    pub fn air_dongle(&self, on: bool) { self.send(Ev::AirDongle(on)); }
    pub fn air_range(&self, on: bool) { self.send(Ev::AirRange(on)); }
    pub fn air_pair(&self) { self.send(Ev::AirPair); }
    /// Just the screen, `width` points wide, with sharp pixels (Studio's Showcase page). Returns its response
    /// (click = press the knob).
    pub fn screen_view(&mut self, ui: &mut egui::Ui, width: f32) -> egui::Response {
        let (f, no) = { let g = self.screen.lock().unwrap(); (if g.frame_no != self.big_no { Some(g.frame.clone()) } else { None }, g.frame_no) };
        if let Some(f) = f.filter(|f| f.len() == 320 * 172 * 3) {
            let img = egui::ColorImage::from_rgb([320, 172], &f);
            match &mut self.big_tex {
                Some(t) => t.set(img, egui::TextureOptions::NEAREST),
                None => self.big_tex = Some(ui.ctx().load_texture("nd104-screen-big", img, egui::TextureOptions::NEAREST)),
            }
            self.big_no = no;
        }
        ui.ctx().request_repaint_after(Duration::from_millis(33));
        let size = egui::vec2(width, width * 172.0 / 320.0);
        let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
        ui.painter().rect_filled(rect, 6.0, egui::Color32::BLACK);
        if let Some(t) = &self.big_tex {
            ui.painter().image(t.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
        }
        if resp.clicked() { self.knob_click_now(); }       // (scrolling on it is turned into knob steps by the caller)
        resp
    }
    /// Pause (true) or resume both chips: paused, the emulator takes no CPU.
    pub fn set_paused(&self, on: bool) { self.shared.lock().unwrap().paused = on; self.screen.lock().unwrap().paused = on; }
    /// Turn the knob n detents (positive = right).
    pub fn knob_turn(&mut self, n: i32) { self.turn(n); }
    /// Press and let go of the knob.
    pub fn knob_click_now(&self) { self.send(Ev::KnobPress(true)); self.send(Ev::KnobClickRelease); }
    /// Next (true) or previous screen, like Fn + PgDn / Fn + PgUp on the keyboard.
    pub fn page_key(&self, next: bool) { self.send(Ev::Combo(vec![(5, 10), (6, if next { 6 } else { 4 })], 80.0)); }
    /// Tap the Calc key.
    pub fn calc_tap(&self) { self.send(Ev::Combo(vec![(7, 12)], 80.0)); }
    /// Is the emulated screen running (not stopped)? And its frames so far.
    pub fn screen_status(&self) -> (Option<String>, u64) { let g = self.screen.lock().unwrap(); (g.halted.clone(), g.frame_no) }

    /// Save what the screen shows now as a PNG, `scale` times bigger (1 = the real 320 x 172; sharp pixels).
    /// Read the emulated screen's memory (for bots and tests): `n` bytes at `addr`, or None after 1 s.
    pub fn screen_peek(&self, addr: u32, n: u32) -> Option<Vec<u8>> {
        { let mut g = self.screen.lock().unwrap(); g.peeked = None; g.peek = Some((addr, n)); }
        let t = std::time::Instant::now();
        while t.elapsed() < std::time::Duration::from_secs(1) {
            if let Some(v) = self.screen.lock().unwrap().peeked.take() { return Some(v); }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        None
    }

    pub fn screenshot(&self, path: &std::path::Path, scale: usize) -> Result<String, String> {
        let f = self.screen.lock().unwrap().frame.clone();
        if f.len() != 320 * 172 * 3 { return Err("the screen hasn't drawn anything yet".into()); }
        let (w, h, px) = upscale(&f, scale.max(1));
        if let Some(d) = path.parent() { let _ = std::fs::create_dir_all(d); }
        image::save_buffer_with_format(path, &px, w as u32, h as u32, image::ExtendedColorType::Rgb8, image::ImageFormat::Png).map_err(|e| e.to_string())?;
        Ok(format!("Saved {} ({w} x {h}).", path.display()))
    }

    /// Start recording the emulated screen to this file (.mp4 video or .gif; a folder of pictures without ffmpeg).
    pub fn record_start(&self, path: std::path::PathBuf) { self.screen.lock().unwrap().rec_start = Some(path); }
    /// Stop recording; the file is finished in the background (see `record_result`).
    pub fn record_stop(&self) { self.screen.lock().unwrap().rec_stop = true; }
    /// While recording: (file, seconds, frames).
    pub fn record_now(&self) -> Option<(std::path::PathBuf, f64, u64)> { self.screen.lock().unwrap().rec_now.clone() }
    /// What the last recording became (taken once).
    pub fn record_result(&self) -> Option<Result<String, String>> { self.screen.lock().unwrap().rec_done.take() }
    /// The wireless status line.
    pub fn air_status(&self) -> String { self.shared.lock().unwrap().snap.air.clone() }

    /// Update the emulated keyboard with this firmware the way the real one is updated (simulated DFU + every safety
    /// check; the log is on the panel's Flash tab), then send these configurator commands (e.g. pick an effect).
    pub fn flash_image(&mut self, name: &str, img: Vec<u8>, then: &[Vec<u8>]) {
        self.send(Ev::Flash(name.to_string(), img));
        for p in then { self.send(Ev::Via(p.clone())); }
        self.tab = 3;
        self.latched.clear();
    }
    /// Send a configurator (VIA) command to the emulated keyboard.
    pub fn via(&self, pkt: &[u8]) { self.send(Ev::Via(pkt.to_vec())); }
    /// Show the keyboard's underside (its light strips) or its top.
    pub fn show_underside(&mut self, on: bool) { self.show_back = on; }
    /// An update (simulated flash) is running.
    pub fn flashing(&self) -> bool { self.shared.lock().unwrap().snap.flashing }

    /// The emulator's keyboard drawing without an emulator (Studio's lighting-effect designer): no threads, nothing runs.
    pub fn preview() -> EmuPanel {
        let shared = Arc::new(Mutex::new(Emu { events: VecDeque::new(), snap: Snap::default(), restart: None, paused: false }));
        EmuPanel { bridge: None, shared, fw_path: String::new(), scr_presets: vec![], presets: vec![], orig_path: String::new(), manual_path: String::new(),
            held: HashSet::new(), press_at: None, press_unlatched: false, oneshot: HashSet::new(), press_key: None, key_rects: Vec::new(), key_log: None,
            latched: HashSet::new(), pc_keys: HashSet::new(), tab: 0, check_out: Arc::new(Mutex::new(String::new())), screen: Default::default(), screen_tex: None,
            rec_msg: None, pdir: profile_dir(None), big_tex: None, big_no: 0, screen_frame_no: 0, scr_mcu: String::new(), scr_ui: String::new(), knob_angle: 0.0, knob_shown: 0.0, battery: 100, layout: (egui::Vec2::ZERO, 1.0),
            knob_drag: None, knob_center: egui::Pos2::ZERO, knob_scroll: 0.0, knob_click: None, hold_mode: false, started: Instant::now(), autotest_step: 0,
            knob_held: false, hint: vec![], hint_next: vec![], show_back: false, show_fn: false, dfu_path: String::new(), colourway: Colourway::Black, paint: Some(None) }
    }

    /// Preview mode: draw the keyboard (top, or the underside) lit with these 130 LED colours, as the LEDs get them
    /// (the firmware's dim values, brightened for the screen like the live emulator). Returns the LED clicked.
    pub fn draw_leds(&mut self, ui: &mut egui::Ui, leds: &[[u8; 3]], underside: bool) -> Option<usize> {
        self.show_back = underside;
        self.paint = Some(None);
        let snap = Snap { leds: Some(leds.to_vec()), ..Default::default() };
        self.keyboard(ui, &snap);
        self.paint.take().flatten()
    }

    pub fn handle(&self) -> EmuHandle {
        EmuHandle { screen: self.screen.clone(), ui_path: self.scr_ui.clone() }
    }
}

/// A small "label: value" status chip. In a wrapping row it moves to the next line as a whole.
fn chip(ui: &mut egui::Ui, label: &str, value: &str, col: egui::Color32) -> egui::Response {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let w = ui.fonts_mut(|f| f.layout_no_wrap(format!("{label} {value}"), font, egui::Color32::WHITE).size().x) + 22.0;
    if ui.available_width() < w && ui.min_rect().width() > 1.0 {
        ui.end_row();
    }
    egui::Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .stroke(egui::Stroke::new(1.0_f32, ui.visuals().widgets.noninteractive.bg_stroke.color))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend); // a chip never wraps inside
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(egui::RichText::new(label).weak());
                ui.label(egui::RichText::new(value).color(col));
            });
        })
        .response
}

/// First part of a firmware label ("Original V3.0.14 (Chilkey, Jul 2026)" -> "Original V3.0.14").
fn short_label(s: &str) -> String {
    s.split(" (").next().unwrap_or(s).to_string()
}

/// System fonts as fallbacks (after egui's own, so the look stays the same): they have the symbols egui's fonts lack
/// (arrows, ■ ⏺ ⟳, shift/enter on the caps). Windows had none of the Linux ones, so these showed as boxes there.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let win = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    let win_fonts = ["segoeui.ttf", "seguisym.ttf", "seguiemj.ttf"].map(|f| format!(r"{win}\Fonts\{f}"));
    let paths: Vec<String> = ["/usr/share/fonts/TTF/DejaVuSans.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "/usr/share/fonts/noto/NotoSansSymbols2-Regular.ttf",
                              "/System/Library/Fonts/Supplemental/Arial Unicode.ttf", "/System/Library/Fonts/Apple Symbols.ttf"]
        .iter().map(|s| s.to_string()).chain(if cfg!(windows) { win_fonts.to_vec() } else { vec![] }).collect();
    for path in paths.iter().map(String::as_str) {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(path.into(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
            for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts.families.entry(fam).or_default().push(path.into());
            }
        }
    }
    ctx.set_fonts(fonts);
}

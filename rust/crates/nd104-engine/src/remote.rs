//! Remote control: Studio (or `nd104 remote ...`) drives the screen as if you turned and pressed the knob,
//! and jumps straight to any screen. Only this computer can connect (127.0.0.1), and only with the key
//! in remote.json, which only your user account can read.
use crate::say;
use nd104_core::{device::Device, paths, protocol as p};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::time::Duration;

pub enum Cmd { Turn(i32), Press, Calc, Hold(u32, i32), Key(u16), Poll, Library, Close }

/// The screen is busy (an animation, or the knob was just used): screenshots should wait, or they slow it down.
pub static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Screen names (as Studio calls them) and the firmware's page codes.
pub const SCREENS: [(&str, u8); 24] = [("app_notify", 39), ("radar", 13), ("dvd", 14), ("clock", 16), ("weather", 17), ("image", 18), ("gif", 19), ("nowplaying", 1), ("spotify", 1),
    ("system", 2), ("pomodoro", 3), ("wifi", 4), ("notes", 5), ("drives", 6), ("pet", 7), ("settings", 8), ("tank", 12),
    ("app_moon", 32), ("app_crypto", 33), ("app_agenda", 34), ("app_typing", 35), ("app_clipboard", 36), ("app_dice", 37), ("app_visualizer", 38)];

fn info_file() -> std::path::PathBuf { paths::config_dir().join("remote.json") }

fn write_private(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)] { use std::os::unix::fs::OpenOptionsExt; o.mode(0o600); }
    o.open(path)?.write_all(text.as_bytes())
}

pub fn start(tx: crossbeam_channel::Sender<Cmd>) {
    let Ok(l) = TcpListener::bind("127.0.0.1:0") else { say!("remote control: couldn't open"); return };
    let port = l.local_addr().map(|a| a.port()).unwrap_or(0);
    let token: String = { use rand::Rng; let mut r = rand::thread_rng(); (0..32).map(|_| format!("{:x}", r.gen_range(0..16))).collect() };
    let _ = std::fs::create_dir_all(paths::config_dir());
    if write_private(&info_file(), &serde_json::json!({"port": port, "token": token}).to_string()).is_err() { return; }
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
            let mut line = String::new();
            if BufReader::new(&s).read_line(&mut line).is_err() { continue; }
            let mut w = line.split_whitespace();
            let reply = if w.next() != Some(token.as_str()) { "err: wrong key".to_string() } else {
                handle(w.collect::<Vec<_>>(), &tx)
            };
            let _ = (&s).write_all(format!("{reply}\n").as_bytes());
        }
    });
}

fn handle(args: Vec<&str>, tx: &crossbeam_channel::Sender<Cmd>) -> String {
    let kb = || Device::keyboard();
    match args.as_slice() {
        ["turn", n] => { let n: i32 = n.parse().unwrap_or(1).clamp(-20, 20); let _ = tx.send(Cmd::Turn(n)); "ok".into() }
        ["left"] => { let _ = tx.send(Cmd::Turn(-1)); "ok".into() }
        ["right"] => { let _ = tx.send(Cmd::Turn(1)); "ok".into() }
        ["quit"] => {   // stop the engine (Studio restarts it with the new program after an update)
            std::thread::spawn(|| { std::thread::sleep(std::time::Duration::from_millis(300)); let _ = std::fs::remove_file(nd104_core::paths::heartbeat_file()); std::process::exit(0) });
            "ok".into()
        }
        ["speedtest"] => if crate::speedtest::start() { "ok".into() } else { "err: a speed test is already running".into() },
        ["speedtest-status"] => { let s = crate::speedtest::state(); format!("ok {} {} {:.0} {:.0} {:.0} {:.0}", s.running, if s.phase.is_empty() { "-" } else { s.phase }, s.live, s.down.unwrap_or(-1.0), s.up.unwrap_or(-1.0), s.ping_ms.unwrap_or(-1.0)) }
        ["library"] => { let _ = tx.send(Cmd::Library); "ok".into() }
        ["close"] => { let _ = tx.send(Cmd::Close); "ok".into() }
        ["press"] => { let _ = tx.send(Cmd::Press); "ok".into() }
        ["calc"] => { let _ = tx.send(Cmd::Calc); "ok".into() }
        ["hold-turn", n] => { let n: i32 = n.parse().unwrap_or(1).clamp(-10, 10); let _ = tx.send(Cmd::Hold(100, n)); "ok".into() }   // hold the knob down and turn
        ["key", code] => { match code.parse::<u16>() { Ok(c) => { let _ = tx.send(Cmd::Key(c)); "ok".into() } Err(_) => "err: key code (number)".into() } }   // a typing key, for tests
        ["long-press"] => { let _ = tx.send(Cmd::Hold(900, 0)); "ok".into() }
        ["next"] | ["prev"] => {
            let r = kb().and_then(|k| k.np(&[28, if args[0] == "next" { 1 } else { 2 }]));
            let _ = tx.send(Cmd::Poll);
            match r { Ok(Some(0xFE)) => "ok".into(), Ok(_) => "err: the keyboard needs the latest firmware for this".into(), Err(e) => format!("err: {e}") }
        }
        ["goto", name] => {
            let Some(code) = SCREENS.iter().find(|s| s.0 == *name).map(|s| s.1).or_else(|| name.parse().ok()) else { return format!("err: no screen called {name}") };
            // (once more if no answer came: over a slow link, e.g. the emulator's, an answer can be missed; going to the
            // same screen twice is harmless)
            let mut r = kb().and_then(|k| k.np(&[28, 0, code]));
            if !matches!(r, Ok(Some(_))) { std::thread::sleep(std::time::Duration::from_millis(150)); r = kb().and_then(|k| k.np(&[28, 0, code])); }
            let _ = tx.send(Cmd::Poll);
            match r { Ok(Some(0xFE)) => "ok".into(), Ok(Some(0xFC)) => format!("err: {name} isn't switched on (tick it in Studio and Apply)"),
                      Ok(_) => "err: the keyboard needs the latest firmware for this".into(), Err(e) => format!("err: {e}") }
        }
        ["busy"] => format!("ok {}", BUSY.load(std::sync::atomic::Ordering::Relaxed) as u8),
        ["heap"] => {                                     // the screen's free graphics memory right now, in KB
            let Ok(k) = kb() else { return "err: keyboard not found".into() };
            match p::query(&k, 0x40) { Ok(Some(v)) if v < 0xFA => format!("ok {}", v as u32 * 4), Ok(_) => "err: the screen firmware doesn't report it".into(), Err(e) => format!("err: {e}") }
        }
        ["accent"] => {                                   // the accent the screen uses now: "ok <preset 0-7, 127 = its own> RRGGBB"
            let Ok(k) = kb() else { return "err: keyboard not found".into() };
            let q = |w: u8| p::query(&k, w).ok().flatten().filter(|v| *v < 0x80);
            if q(0x4F) != Some(1) { return "err: the screen firmware doesn't report it".into() }
            match (q(0x4A), q(0x4C), q(0x4D), q(0x4E)) {
                (Some(i), Some(r), Some(g), Some(b)) => format!("ok {i} {:06X}", (r as u32) << 17 | (g as u32) << 9 | (b as u32) << 1),
                _ => "err: no answer".into(),
            }
        }
        ["page"] => {
            let Ok(k) = kb() else { return "err: keyboard not found".into() };
            let page = p::current_page(&k).ok().flatten().unwrap_or(0);
            let app = if page == 0xEA { p::query(&k, 6).ok().flatten().unwrap_or(0) } else { 0 };
            let page = if page == 0xE0 { p::query(&k, 7).ok().flatten().filter(|c| *c <= 3).unwrap_or(0) } else { page };   // a built-in page: which one
            let name = match page {
                0..=3 => ["clock", "weather", "image", "gif"][page as usize].to_string(),
                0xEA => ["app_moon", "app_crypto", "app_agenda", "app_typing", "app_clipboard", "app_dice", "app_visualizer", "app_notify"].get(app as usize).unwrap_or(&"app").to_string(),
                _ => SCREENS.iter().find(|s| s.1 as u32 == (page as u32 & 0x0F) && s.1 < 16).map(|s| s.0.to_string()).unwrap_or(format!("{page:#x}")),
            };
            format!("ok {name}")
        }
        _ => "err: commands: left | right | turn N | press | next | prev | goto SCREEN | page".into(),
    }
}

/// Send one command to the running engine (used by `nd104 remote ...`).
pub fn send(cmd: &str) -> anyhow::Result<String> { nd104_core::remote::send(cmd) }

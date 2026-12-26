//! Log files (all OSes), in the settings folder: engine.log (the background engine) and studio.log (the app: every
//! job's output, build and install tool output, errors). Rotated at 1 MB. `report()` gathers both plus the facts a
//! helper needs into one text file people can send (Studio → Logs → Save).
use crate::paths;
use std::io::Write;

pub fn log_file() -> std::path::PathBuf { paths::config_dir().join("engine.log") }
pub fn studio_file() -> std::path::PathBuf { paths::config_dir().join("studio.log") }

fn write_to(p: &std::path::Path, msg: &str, echo: bool) {
    let ts = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%:z");
    let text = format!("{ts} {msg}\n");
    if echo { let _ = std::io::stdout().write_all(text.as_bytes()); }   // (never panics, even with no console)
    let _ = std::fs::create_dir_all(paths::config_dir());
    if std::fs::metadata(p).map(|m| m.len() > 1 << 20).unwrap_or(false) {
        let _ = std::fs::rename(p, p.with_extension("log.1"));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
        let _ = f.write_all(text.as_bytes());
    }
}

/// A line in the engine's log.
pub fn line(msg: &str) { write_to(&log_file(), msg, true) }

/// A line in Studio's log (never printed: Studio has no console on Windows).
pub fn studio(msg: &str) { write_to(&studio_file(), msg, false) }

/// Write crashes (panics) to the log, with where they happened, before the program ends.
pub fn panics_to_log(studio_side: bool) {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = format!("CRASH (panic) in thread {:?}: {info}\n{}", std::thread::current().name().unwrap_or("?"),
                          std::backtrace::Backtrace::force_capture());
        if studio_side { studio(&msg) } else { line(&msg) }
        prev(info);
    }));
}

/// "windows Windows 11 Home 23H2 (x86_64), 10.0.22631": which system this is, for logs.
pub fn os_text() -> String {
    format!("{} {} ({}), {}", std::env::consts::OS, sysinfo::System::long_os_version().unwrap_or_default(),
            std::env::consts::ARCH, sysinfo::System::kernel_version().unwrap_or_default())
}

/// Lines from the last `minutes` minutes.
pub fn recent(minutes: i64) -> Vec<String> {
    let since = chrono::Local::now() - chrono::Duration::minutes(minutes);
    let mut out = Vec::new();
    for p in [log_file().with_extension("log.1"), log_file()] {
        if let Ok(s) = std::fs::read_to_string(p) {
            for l in s.lines() {
                let ts = l.split_whitespace().next().unwrap_or("");
                if chrono::DateTime::parse_from_rfc3339(ts).map(|t| t >= since).unwrap_or(false) {
                    out.push(l.to_string());
                }
            }
        }
    }
    out
}

/// The last `n` lines of a log (with its rotated part before it). Continuation lines (no timestamp) are kept.
pub fn tail(p: &std::path::Path, n: usize) -> Vec<String> {
    let mut all = Vec::new();
    for f in [p.with_extension("log.1"), p.to_path_buf()] {
        if let Ok(b) = std::fs::read(&f) { all.extend(String::from_utf8_lossy(&b).lines().map(String::from)); }
    }
    let skip = all.len().saturating_sub(n);
    all.split_off(skip)
}

/// Does this log line look like a problem?
pub fn is_problem(l: &str) -> bool {
    let s = l.to_lowercase();
    ["error", "fail", "crash", "panic", "couldn't", "could not", "cannot", "can't", "not found", "refused", "denied",
     "timed out", "timeout", "warning", "✗", "unresolved", "undefined reference", "not reachable", "busy", "lost"]
        .iter().any(|w| s.contains(w))
}

fn redact_config(s: &str) -> String {
    s.lines().map(|l| {
        let k = l.split('=').next().unwrap_or("").trim().to_lowercase();
        let secret = ["token", "secret", "client_id", "password", "key", "lat", "lon", "city", "ssid", "ics", "url", "email"]
            .iter().any(|w| k.contains(w));
        if secret && l.contains('=') { format!("{} = \"(hidden)\"", l.split('=').next().unwrap_or("").trim_end()) } else { l.to_string() }
    }).collect::<Vec<_>>().join("\n")
}

/// Everything needed to find a problem, as one text: versions, OS, what's connected and installed, the settings
/// (private values hidden), the problems found, then both logs. `extra` = lines the app adds (its checks).
pub fn report(app_version: &str, extra: &[String]) -> String {
    let mut r = String::new();
    let mut add = |s: &str| { r.push_str(s); r.push('\n'); };
    add(&format!("=== Chilkey ND104 Studio log report  {}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S %:z")));
    add(&format!("app version: {app_version}"));
    add(&format!("system: {}", os_text()));
    add(&format!("keyboard connected: {}   screen connected: {}", crate::device::keyboard_present(), crate::device::screen_present()));
    add(&format!("ARM compiler: {:?}", crate::firmware::find_gcc()));
    add(&format!("dfu-util: {:?}", crate::firmware::find_dfu_util()));
    add(&format!("screen firmware installed by the app: {}", crate::firmware::installed().map(|v| v.to_string()).unwrap_or("none recorded".into())));
    add(&format!("keyboard firmware installed by the app: {:?}", crate::kbfirmware::installed()));
    for l in extra { add(l); }
    let (eng, stu) = (tail(&log_file(), 3000), tail(&studio_file(), 3000));
    add("\n=== problems found (lines that look like errors, newest last)");
    let probs: Vec<&String> = stu.iter().map(|l| ("studio", l)).chain(eng.iter().map(|l| ("engine", l)))
        .filter(|(_, l)| is_problem(l)).map(|(_, l)| l).collect();
    if probs.is_empty() { add("(none)"); }
    for l in probs.iter().rev().take(200).rev() { add(l); }
    add("\n=== settings (config.toml, private values hidden)");
    add(&redact_config(&std::fs::read_to_string(paths::config_file()).unwrap_or_else(|_| "(none)".into())));
    add("\n=== studio.log");
    for l in &stu { add(l); }
    add("\n=== engine.log");
    for l in &eng { add(l); }
    r
}

#[macro_export]
macro_rules! say {
    ($($t:tt)*) => { $crate::log::line(&format!($($t)*)) };
}

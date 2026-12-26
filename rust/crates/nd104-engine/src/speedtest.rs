//! Internet speed test (press the knob on the Wi-Fi screen, or the button in Studio): ping, download and
//! upload against Cloudflare's public speed test (speed.cloudflare.com). Results are kept in speedtest.json
//! (the last 20) so Studio can show them.
use parking_lot::Mutex;
use std::io::Read;
use std::time::{Duration, Instant};

#[derive(Clone, Default)]
pub struct State {
    pub running: bool,
    pub phase: &'static str,      // "ping", "download", "upload", "" (done)
    pub live: f32,                // Mbps while measuring
    pub ping_ms: Option<f32>,
    pub down: Option<f32>,
    pub up: Option<f32>,
    pub error: String,
    pub at: Option<chrono::DateTime<chrono::Local>>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

pub fn state() -> State { STATE.lock().clone().unwrap_or_default() }
fn set(f: impl FnOnce(&mut State)) { let mut g = STATE.lock(); f(g.get_or_insert_with(State::default)); }

const HOST: &str = "https://speed.cloudflare.com";
const UA: &str = "ND104-Studio/1.0 (speed test)";

/// Start a test in the background (nothing happens if one is running).
pub fn start() -> bool {
    if state().running { return false; }
    set(|s| *s = State { running: true, phase: "ping", ..Default::default() });
    std::thread::spawn(|| {
        let r = run();
        set(|s| {
            s.running = false;
            s.phase = "";
            s.at = Some(chrono::Local::now());
            if let Err(e) = r { s.error = e; }
        });
        save();
    });
    true
}

fn agent() -> ureq::Agent { ureq::AgentBuilder::new().user_agent(UA).timeout(Duration::from_secs(20)).build() }

fn run() -> Result<(), String> {
    let a = agent();
    // ping: the quickest of 6 tiny requests
    let mut best = f32::MAX;
    for _ in 0..6 {
        let t = Instant::now();
        a.get(&format!("{HOST}/__down?bytes=0")).call().map_err(|_| "No internet (couldn't reach the test server)".to_string())?;
        best = best.min(t.elapsed().as_secs_f32() * 1000.0);
    }
    set(|s| { s.ping_ms = Some(best); s.phase = "download"; });
    // download: up to 8 seconds of 25 MB pieces
    let t0 = Instant::now();
    let mut got = 0u64;
    let mut buf = vec![0u8; 64 * 1024];
    'outer: while t0.elapsed() < Duration::from_secs(8) {
        let r = a.get(&format!("{HOST}/__down?bytes=25000000")).call().map_err(|e| format!("Download failed: {e}"))?;
        let mut rd = r.into_reader();
        loop {
            let n = rd.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 { break; }
            got += n as u64;
            let mbps = got as f32 * 8.0 / 1e6 / t0.elapsed().as_secs_f32();
            set(|s| s.live = mbps);
            if t0.elapsed() > Duration::from_secs(8) { break 'outer; }
        }
    }
    let down = got as f32 * 8.0 / 1e6 / t0.elapsed().as_secs_f32();
    set(|s| { s.down = Some(down); s.phase = "upload"; s.live = 0.0; });
    // upload: 5 MB pieces for up to 6 seconds
    let chunk = vec![0u8; 5_000_000];
    let t1 = Instant::now();
    let mut sent = 0u64;
    while t1.elapsed() < Duration::from_secs(6) {
        a.post(&format!("{HOST}/__up")).send_bytes(&chunk).map_err(|e| format!("Upload failed: {e}"))?;
        sent += chunk.len() as u64;
        set(|s| s.live = sent as f32 * 8.0 / 1e6 / t1.elapsed().as_secs_f32());
    }
    let up = sent as f32 * 8.0 / 1e6 / t1.elapsed().as_secs_f32();
    set(|s| s.up = Some(up));
    Ok(())
}

fn file() -> std::path::PathBuf { nd104_core::paths::config_dir().join("speedtest.json") }

fn save() {
    let s = state();
    if s.down.is_none() { return; }
    let mut list: Vec<serde_json::Value> = std::fs::read_to_string(file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    list.push(serde_json::json!({
        "time": s.at.map(|t| t.to_rfc3339()), "ping_ms": s.ping_ms, "down_mbps": s.down, "up_mbps": s.up,
        "wifi": nd104_core::sysinfo_ext::wifi_now().ssid,
    }));
    let n = list.len();
    if n > 20 { list.drain(..n - 20); }
    let _ = nd104_core::paths::write_atomic(&file(), serde_json::to_string_pretty(&list).unwrap_or_default().as_bytes());
    crate::say!("speed test: {:.0} down / {:.0} up Mbps, ping {:.0} ms", s.down.unwrap_or(0.0), s.up.unwrap_or(0.0), s.ping_ms.unwrap_or(0.0));
}

/// The latest Wi-Fi fields (the engine refreshes them), so the knob side can redraw the screen during a test.
static WIFI: Mutex<Option<(Vec<String>, Vec<u8>)>> = Mutex::new(None);
pub fn set_wifi(f: &[String], n: &[u8]) { *WIFI.lock() = Some((f.to_vec(), n.to_vec())); }
pub fn wifi() -> Option<(Vec<String>, Vec<u8>)> { WIFI.lock().clone() }

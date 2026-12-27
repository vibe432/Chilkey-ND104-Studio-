//! The app screens: moon, crypto, agenda, typing stats, clipboard, dice, visualizer, notifications.
//! Each is its own page in the knob cycle (the screen tells us which one with query 6).
//! Turn = the app's main action (scroll, roll, effect, days); press = its second action.
mod scenes;
pub use scenes::minute_bucket;
pub use scenes::demo as scenes_demo;
use image::{Rgb, RgbImage};
use nd104_core::{config::{Config, FirmwareOptions}, say};
use parking_lot::Mutex;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub static KEYSTROKES: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum App { Moon, Crypto, Agenda, Typing, Clipboard, Dice, Visualizer, Notify }

const ALL: [(App, &str); 8] = [(App::Moon, "app_moon"), (App::Crypto, "app_crypto"), (App::Agenda, "app_agenda"), (App::Typing, "app_typing"),
    (App::Clipboard, "app_clipboard"), (App::Dice, "app_dice"), (App::Visualizer, "app_visualizer"), (App::Notify, "app_notify")];

impl App {
    pub fn from_index(i: usize) -> Option<App> { ALL.get(i).map(|a| a.0) }
}

pub fn enabled() -> Vec<App> {
    let o = FirmwareOptions::from_config(&Config::load());
    ALL.iter().filter(|(_, k)| o.on(k)).map(|(a, _)| *a).collect()
}

/// What the screen should show (text page 5) and an optional 80x80 picture (slot 8).
pub struct View { pub fields: Vec<String>, pub nums: Vec<u8>, pub picture: Option<(String, RgbImage)> }

pub struct Apps {
    pub list: Vec<App>,
    pub cur: usize,
    pub focus: bool,
    row: usize,
    // data
    crypto: Arc<Mutex<(Vec<(String, f64, f64)>, Option<Instant>)>>,
    agenda: Arc<Mutex<(Vec<(String, String)>, Option<Instant>)>>,
    pub notes: Arc<Mutex<VecDeque<(String, String, String)>>>,       // (time, app, text)
    clips: Vec<String>,
    dice_mode: usize,
    dice_result: String,
    pub viz_effect: u8,
    moon_offset: i64,
    key_times: VecDeque<(Instant, u64)>,
    keys_day: (String, u64, u64),                                  // (date, start count, best wpm)
    roll_at: Option<Instant>,                                      // a dice roll / coin flip animating
    crypto_hist: Arc<Mutex<std::collections::HashMap<String, Vec<f64>>>>,
    key_minutes: VecDeque<u64>,
    key_minute_mark: Option<(Instant, u64)>,
}

impl Apps {
    pub fn new() -> Apps {
        let a = Apps { list: enabled(), cur: 0, focus: false, row: 0, crypto: Default::default(), agenda: Default::default(),
                       notes: Default::default(), clips: Vec::new(), dice_mode: 0, dice_result: "?".into(), viz_effect: 0, moon_offset: 0,
                       key_times: VecDeque::new(), keys_day: (String::new(), 0, 0), roll_at: None, crypto_hist: Default::default(),
                       key_minutes: VecDeque::new(), key_minute_mark: None };
        start_notification_listener(a.notes.clone());
        a
    }

    pub fn app(&self) -> Option<App> { ALL.get(self.cur).map(|a| a.0) }

    /// The screen switched to app screen `idx` (firmware order: moon, crypto, agenda, typing, clipboard, dice, visualizer, notifications).
    pub fn set_app(&mut self, idx: usize) {
        if idx != self.cur { self.cur = idx.min(7); self.row = 0; self.moon_offset = 0; }
        self.focus = true;
    }

    pub fn turn(&mut self, d: i32) {
        match self.app() {
            Some(App::Dice) => { if !self.animating() { self.roll(); self.roll_at = Some(Instant::now()); } }
            Some(App::Visualizer) => self.viz_effect = (self.viz_effect as i32 + d).rem_euclid(VIZ_NAMES.len() as i32) as u8,
            Some(App::Moon) => self.moon_offset = (self.moon_offset + d as i64).clamp(-30, 30),
            _ => self.row = (self.row as i32 + d).max(0) as usize,
        }
    }

    pub fn press(&mut self) {
        match self.app() {
            Some(App::Clipboard) => {
                if self.row == 0 {
                    if let Some(t) = arboard::Clipboard::new().ok().and_then(|mut c| c.get_text().ok()) {
                        let t = t.trim().to_string();
                        if !t.is_empty() { self.clips.retain(|c| c != &t); self.clips.insert(0, t); self.clips.truncate(20); }
                    }
                } else if let Some(t) = self.clips.get(self.row - 1).cloned() {
                    let _ = arboard::Clipboard::new().and_then(|mut c| c.set_text(t));
                    say!("clipboard: copied entry {}", self.row);
                }
            }
            Some(App::Dice) => { self.dice_mode = scenes::next_dice_mode(self.dice_mode); self.dice_result = "?".into(); self.roll_at = None; }
            Some(App::Moon) => self.moon_offset = 0,
            Some(App::Crypto) => { self.crypto.lock().1 = None; self.row = 0; }       // refresh now
            Some(App::Agenda) => { self.agenda.lock().1 = None; self.row = 0; }
            _ => self.row = 0,
        }
    }

    fn roll(&mut self) {
        let mut r = rand::thread_rng();
        use rand::Rng;
        self.dice_mode = scenes::valid_dice_mode(self.dice_mode);
        let list = scenes::pick_names();
        let players = scenes::bottle_names();
        self.dice_result = match self.dice_mode % 6 {
            0 => r.gen_range(1..=6).to_string(),
            1 => r.gen_range(1..=20).to_string(),
            2 => (if r.gen_bool(0.5) { "Heads" } else { "Tails" }).into(),
            3 => { let a = scenes::eight_answers(); a[r.gen_range(0..a.len())].clone() }
            4 => r.gen_range(0..if players.is_empty() { 12 } else { players.len() }).to_string(),   // which name (or dot) the bottle points at
            _ => if list.is_empty() { "Add a list in Studio".into() } else { list[r.gen_range(0..list.len())].clone() },
        };
        say!("dice: {} -> {}", ["d6", "d20", "coin", "8-ball", "bottle", "picker"][self.dice_mode % 6], self.dice_result);
    }

    /// Called often by the knob thread: counts keys for typing stats.
    pub fn sample_keys(&mut self) {
        let n = KEYSTROKES.load(Ordering::Relaxed);
        let now = Instant::now();
        self.key_times.push_back((now, n));
        while self.key_times.front().is_some_and(|x| now.duration_since(x.0) > Duration::from_secs(60)) { self.key_times.pop_front(); }
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        if self.keys_day.0 != today { self.keys_day = (today, n, 0); }
    }

    fn wpm(&self) -> u64 {
        match (self.key_times.front(), self.key_times.back()) {
            (Some(a), Some(b)) if b.0 > a.0 => { let mins = b.0.duration_since(a.0).as_secs_f64().max(10.0) / 60.0; ((b.1 - a.1) as f64 / 5.0 / mins) as u64 }
            _ => 0,
        }
    }

    pub fn view(&mut self) -> View {
        let Some(app) = self.app() else {
            return View { fields: fields("APPS", "", "", &[], ""), nums: vec![0xFF, 0, 0, 0, 0xFF], picture: None };
        };
        let pos = String::new();
        let hint_browse = "";
        let mut nums = vec![0xFF, 0, 0, 0, 0xFF];
        let mut picture = None;
        let f = match app {
            App::Moon => {
                let day = chrono::Utc::now() + chrono::Duration::days(self.moon_offset);
                let m = moon(day);
                picture = Some((format!("moon{:.2}", m.phase), moon_picture(m.phase)));
                nums[0] = 8;
                let when = if self.moon_offset == 0 { "Tonight".to_string() } else { day.with_timezone(&chrono::Local).format("%a %b %-d").to_string() };
                fields("MOON", &pos, m.name, &[&when, &format!("{:.0}% lit", m.illum * 100.0), &format!("Moon in {}", m.sign), &format!("Next full: {}", m.next_full)],
                       if self.focus { "Turn: other days  -  Press: today" } else { hint_browse })
            }
            App::Crypto => {
                self.refresh_crypto();
                let (rows, at) = self.crypto.lock().clone();
                let lines: Vec<String> = rows.iter().skip(self.row.min(rows.len().saturating_sub(5))).take(5)
                    .map(|(s, p, c)| format!("{:<5} {:>11}  {}{:.1}%", s, money(*p), if *c >= 0.0 { "+" } else { "" }, c)).collect();
                let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
                let big = rows.first().map(|r| format!("{} {}", r.0, money(r.1))).unwrap_or_else(|| "Loading...".into());
                fields("CRYPTO", &at.map(|_| "live".to_string()).unwrap_or_default(), &big, &refs, if self.focus { "Turn: scroll  -  Press: refresh" } else { hint_browse })
            }
            App::Agenda => {
                self.refresh_agenda();
                let ev = self.agenda.lock().0.clone();
                let lines: Vec<String> = if ev.is_empty() { vec![if Config::load().str("apps", "ics_url", "").is_empty() { "Add your calendar link in Studio".into() } else { "Nothing coming up".into() }] }
                    else { ev.iter().skip(self.row.min(ev.len().saturating_sub(5))).take(5).map(|(w, t)| format!("{w}  {t}")).collect() };
                let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
                let big = ev.first().map(|e| e.1.clone()).unwrap_or_else(|| "Agenda".into());
                fields("AGENDA", &chrono::Local::now().format("%a %b %-d").to_string(), &big, &refs, if self.focus { "Turn: scroll  -  Press: refresh" } else { hint_browse })
            }
            App::Typing => {
                let n = KEYSTROKES.load(Ordering::Relaxed);
                let today = n.saturating_sub(self.keys_day.1);
                let w = self.wpm();
                if w > self.keys_day.2 { self.keys_day.2 = w; }
                fields("TYPING", &pos, &format!("{w} WPM"), &[&format!("{today} keys today"), &format!("Best today: {} WPM", self.keys_day.2), &format!("{} words today", today / 5)],
                       if self.focus { "Counts only - never what you type" } else { hint_browse })
            }
            App::Clipboard => {
                let mut rows = vec!["+ Save what's copied now".to_string()];
                rows.extend(self.clips.iter().map(|c| c.replace('\n', " ").chars().take(36).collect::<String>()));
                self.row = self.row.min(rows.len() - 1);
                let top = self.row.saturating_sub(2).min(rows.len().saturating_sub(5));
                nums[4] = (self.row - top) as u8;
                let shown: Vec<&str> = rows.iter().skip(top).take(5).map(String::as_str).collect();
                fields("CLIPBOARD", &format!("{} saved", self.clips.len()), if self.focus { "Pick one to copy" } else { "Clipboard history" },
                       &shown, if self.focus { "Turn: pick  -  Press: do it" } else { hint_browse })
            }
            App::Dice => {
                let modes = ["d6", "d20", "Coin", "8-ball", "Bottle", "Pick from list"];
                picture = (self.dice_mode == 0).then(|| (format!("die{}", self.dice_result), die_picture(self.dice_result.parse().unwrap_or(0))));
                if picture.is_some() { nums[0] = 8; }
                let next = modes[scenes::next_dice_mode(self.dice_mode)];
                fields("DICE", modes[self.dice_mode % 6], &self.dice_result, &[if self.focus { "Twist the knob to roll!" } else { "" }],
                       &if self.focus { format!("Turn: roll  -  Press: {next}") } else { hint_browse.to_string() })
            }
            App::Visualizer => {
                nums[1] = if self.focus { 1 } else { 0 };
                let fx = VIZ_NAMES[self.viz_effect as usize % VIZ_NAMES.len()];
                fields("VISUALIZER", fx, "", &[], "Turn: change effect")
            }
            App::Notify => {
                let n = self.notes.lock().clone();
                let lines: Vec<String> = if n.is_empty() { vec![notify_support().into()] }
                    else { n.iter().skip(self.row.min(n.len().saturating_sub(5))).take(5).map(|(t, a, b)| format!("{t} {a}: {b}")).collect() };
                let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
                fields("NOTIFICATIONS", &format!("{}", n.len()), n.front().map(|x| x.2.as_str()).unwrap_or("Nothing new"), &refs,
                       if self.focus { "Turn: scroll  -  Press: refresh" } else { hint_browse })
            }
        };
        View { fields: f, nums, picture }
    }

    fn refresh_crypto(&self) {
        let c = self.crypto.clone();
        let hist = self.crypto_hist.clone();
        if c.lock().1.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) { return; }
        c.lock().1 = Some(Instant::now());
        std::thread::spawn(move || {
            let cfg = Config::load();
            let ids: Vec<String> = cfg.get("apps", "crypto").and_then(|v| v.as_array().cloned()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                .unwrap_or_else(|| vec!["bitcoin".into(), "ethereum".into(), "solana".into()]);
            let cur = cfg.str("apps", "currency", "usd");
            let url = format!("https://api.coingecko.com/api/v3/simple/price?ids={}&vs_currencies={cur}&include_24hr_change=true", ids.join(","));
            if let Ok(v) = ureq::get(&url).timeout(Duration::from_secs(10)).call().and_then(|r| Ok(r.into_json::<serde_json::Value>()?)) {
                let rows = ids.iter().filter_map(|id| {
                    let p = v[id][&cur].as_f64()?;
                    let ch = v[id][format!("{cur}_24h_change")].as_f64().unwrap_or(0.0);
                    Some((symbol(id), p, ch))
                }).collect::<Vec<_>>();
                { let mut h = hist.lock(); for (sy, p, _) in &rows { let v = h.entry(sy.clone()).or_default(); v.push(*p); if v.len() > 40 { v.remove(0); } } }
                c.lock().0 = rows;
            }
        });
    }

    fn refresh_agenda(&self) {
        let a = self.agenda.clone();
        if a.lock().1.is_some_and(|t| t.elapsed() < Duration::from_secs(900)) { return; }
        a.lock().1 = Some(Instant::now());
        std::thread::spawn(move || {
            let url = Config::load().str("apps", "ics_url", "");
            if url.is_empty() { return; }
            let url = url.replacen("webcal://", "https://", 1);
            if let Ok(text) = ureq::get(&url).timeout(Duration::from_secs(15)).call().and_then(|r| Ok(r.into_string()?)) {
                a.lock().0 = agenda_from_ics(&text);
            }
        });
    }
}

fn fields(title: &str, head: &str, big: &str, lines: &[&str], foot: &str) -> Vec<String> {
    let mut f = vec![title.to_string(), head.to_string(), big.to_string()];
    for i in 0..5 { f.push(lines.get(i).map(|s| s.to_string()).unwrap_or_default()); }
    f.push(foot.to_string());
    f.resize(13, String::new());
    f
}

pub(crate) fn money(p: f64) -> String {
    if p >= 1000.0 { let i = p.round() as u64; let s = i.to_string(); let mut o = String::new();
        for (k, ch) in s.chars().enumerate() { if k > 0 && (s.len() - k) % 3 == 0 { o.push(','); } o.push(ch); } format!("${o}") }
    else if p >= 1.0 { format!("${p:.2}") } else { format!("${p:.4}") }
}

fn symbol(id: &str) -> String {
    match id { "bitcoin" => "BTC", "ethereum" => "ETH", "solana" => "SOL", "dogecoin" => "DOGE", "cardano" => "ADA", "ripple" => "XRP",
               "litecoin" => "LTC", "polkadot" => "DOT", "tether" => "USDT", "binancecoin" => "BNB", _ => "" }
        .to_string()
        .chars().collect::<String>()
        .pipe(|s| if s.is_empty() { id.chars().take(5).collect::<String>().to_uppercase() } else { s })
}

trait Pipe: Sized { fn pipe<T>(self, f: impl FnOnce(Self) -> T) -> T { f(self) } }
impl Pipe for String {}

// ---------------------------------------------------------------- moon
pub struct Moon { pub phase: f64, pub illum: f64, pub name: &'static str, pub sign: &'static str, pub next_full: String }

/// Moon phase (0 new .. 0.5 full .. 1) from the mean synodic month, and the zodiac sign of the moon's
/// ecliptic longitude (low-precision lunar theory, good to about a degree: enough for the sign).
pub fn moon(t: chrono::DateTime<chrono::Utc>) -> Moon {
    let jd = t.timestamp() as f64 / 86400.0 + 2440587.5;
    let d = jd - 2451545.0;
    let syn = 29.530588853;
    let phase = ((jd - 2451550.1) / syn).rem_euclid(1.0);
    let illum = (1.0 - (2.0 * std::f64::consts::PI * phase).cos()) / 2.0;
    let r = |x: f64| x.to_radians();
    let l0 = (218.316 + 13.176396 * d).rem_euclid(360.0);
    let m = (134.963 + 13.064993 * d).rem_euclid(360.0);
    let ms = (357.529 + 0.98560028 * d).rem_euclid(360.0);
    let dd = (297.850 + 12.190749 * d).rem_euclid(360.0);
    let lon = (l0 + 6.289 * r(m).sin() + 1.274 * r(2.0 * dd - m).sin() + 0.658 * r(2.0 * dd).sin() - 0.186 * r(ms).sin()).rem_euclid(360.0);
    const SIGNS: [&str; 12] = ["Aries", "Taurus", "Gemini", "Cancer", "Leo", "Virgo", "Libra", "Scorpio", "Sagittarius", "Capricorn", "Aquarius", "Pisces"];
    let name = match (phase * 8.0 + 0.5) as usize % 8 { 0 => "New Moon", 1 => "Waxing Crescent", 2 => "First Quarter", 3 => "Waxing Gibbous",
                                                         4 => "Full Moon", 5 => "Waning Gibbous", 6 => "Last Quarter", _ => "Waning Crescent" };
    let to_full = ((0.5 - phase).rem_euclid(1.0)) * syn;
    let next_full = (t + chrono::Duration::seconds((to_full * 86400.0) as i64)).with_timezone(&chrono::Local).format("%b %-d").to_string();
    Moon { phase, illum, name, sign: SIGNS[(lon / 30.0) as usize % 12], next_full }
}

fn moon_picture(phase: f64) -> RgbImage {
    let mut im = RgbImage::from_pixel(80, 80, Rgb([18, 18, 18]));
    let (c, rad) = (40.0f64, 34.0f64);
    let k = (2.0 * std::f64::consts::PI * phase).cos();          // terminator position
    for y in 0..80 {
        for x in 0..80 {
            let (dx, dy) = (x as f64 - c + 0.5, y as f64 - c + 0.5);
            if dx * dx + dy * dy > rad * rad { continue; }
            let half = (rad * rad - dy * dy).sqrt();
            let xt = k * half;                                     // lit region boundary
            let lit = if phase < 0.5 { dx > xt } else { dx < -xt };
            let crater = ((dx * 0.37 + dy * 0.21).sin() * (dy * 0.29 - dx * 0.13).cos() * 18.0) as i32;
            let base = if lit { 225 + crater.clamp(-20, 20) } else { 45 };
            im.put_pixel(x, y, Rgb([base as u8, base as u8, (base as i32 - if lit { 12 } else { 0 }).clamp(0, 255) as u8]));
        }
    }
    im
}

fn die_picture(n: u32) -> RgbImage {
    let mut im = RgbImage::from_pixel(80, 80, Rgb([18, 18, 18]));
    for y in 8..72 { for x in 8..72 {
        let corner = |a: i32, b: i32| (a - 18).pow(2) + (b - 18).pow(2) > 100;
        let (xi, yi) = (x as i32, y as i32);
        let cut = (xi < 18 && yi < 18 && corner(xi, yi)) || (xi > 61 && yi < 18 && corner(79 - xi, yi)) || (xi < 18 && yi > 61 && corner(xi, 79 - yi)) || (xi > 61 && yi > 61 && corner(79 - xi, 79 - yi));
        if !cut { im.put_pixel(x, y, Rgb([245, 245, 245])); }
    } }
    let pips: &[(i32, i32)] = match n { 1 => &[(40, 40)], 2 => &[(26, 26), (54, 54)], 3 => &[(26, 26), (40, 40), (54, 54)],
        4 => &[(26, 26), (54, 26), (26, 54), (54, 54)], 5 => &[(26, 26), (54, 26), (40, 40), (26, 54), (54, 54)],
        6 => &[(26, 24), (54, 24), (26, 40), (54, 40), (26, 56), (54, 56)], _ => &[] };
    for (px, py) in pips { for y in -5..=5 { for x in -5..=5 { if x * x + y * y <= 25 { im.put_pixel((px + x) as u32, (py + y) as u32, Rgb([30, 30, 30])); } } } }
    im
}

// ---------------------------------------------------------------- agenda (iCal)
fn agenda_from_ics(text: &str) -> Vec<(String, String)> {
    let unfolded = text.replace("\r\n ", "").replace("\n ", "").replace("\r\n\t", "");
    let now = chrono::Local::now();
    let mut out: Vec<(chrono::DateTime<chrono::Local>, String, bool)> = Vec::new();
    let (mut start, mut summary, mut allday) = (None, String::new(), false);
    for line in unfolded.lines() {
        let line = line.trim_end_matches('\r');
        if line == "BEGIN:VEVENT" { start = None; summary.clear(); allday = false; }
        else if let Some(v) = line.strip_prefix("SUMMARY") { summary = v.split_once(':').map(|x| x.1).unwrap_or("").replace("\\,", ",").to_string(); }
        else if line.starts_with("DTSTART") {
            let (params, val) = line.split_once(':').unwrap_or(("", ""));
            allday = params.contains("VALUE=DATE") && !val.contains('T');
            start = if allday { chrono::NaiveDate::parse_from_str(val, "%Y%m%d").ok().and_then(|d| d.and_hms_opt(0, 0, 0)).and_then(|t| t.and_local_timezone(chrono::Local).single()) }
                else if val.ends_with('Z') { chrono::NaiveDateTime::parse_from_str(val, "%Y%m%dT%H%M%SZ").ok().map(|t| t.and_utc().with_timezone(&chrono::Local)) }
                else { chrono::NaiveDateTime::parse_from_str(val, "%Y%m%dT%H%M%S").ok().and_then(|t| t.and_local_timezone(chrono::Local).single()) };
        } else if line == "END:VEVENT" {
            if let Some(s) = start { if s + chrono::Duration::hours(if allday { 24 } else { 1 }) > now && s < now + chrono::Duration::days(14) { out.push((s, summary.clone(), allday)); } }
        }
    }
    out.sort_by_key(|e| e.0);
    out.into_iter().take(20).map(|(s, t, ad)| {
        let day = if s.date_naive() == now.date_naive() { "Today".to_string() } else if s.date_naive() == (now + chrono::Duration::days(1)).date_naive() { "Tmrw".into() } else { s.format("%a").to_string() };
        (if ad { day } else { format!("{day} {}", s.format("%-I:%M%P")) }, t)
    }).collect()
}

// ---------------------------------------------------------------- notifications
pub fn notify_support() -> &'static str {
    if cfg!(target_os = "linux") { "No notifications yet" } else if cfg!(target_os = "windows") { "Windows: coming in a later update" } else { "macOS doesn't allow reading notifications" }
}

fn start_notification_listener(store: Arc<Mutex<VecDeque<(String, String, String)>>>) {
    #[cfg(target_os = "linux")]
    std::thread::spawn(move || {
        use std::io::BufRead;
        let Ok(mut child) = std::process::Command::new("dbus-monitor").args(["--session", "interface='org.freedesktop.Notifications',member='Notify'"])
            .stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn() else { return };
        let out = child.stdout.take().unwrap();
        let mut strings: Vec<String> = Vec::new();
        let mut in_call = false;
        for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
            if line.starts_with("method call") && line.contains("member=Notify") { in_call = true; strings.clear(); continue; }
            if !in_call { continue; }
            let t = line.trim();
            if let Some(s) = t.strip_prefix("string \"") { strings.push(s.trim_end_matches('"').to_string()); }
            if strings.len() >= 4 || t.starts_with("array [") && strings.len() >= 3 {
                // args: app_name, (replaces_id), app_icon, summary, body
                let app = strings.first().cloned().unwrap_or_default();
                let summary = strings.get(2).cloned().unwrap_or_default();
                let body = strings.get(3).cloned().unwrap_or_default();
                let text = if body.is_empty() { summary } else { format!("{summary} - {body}") };
                let mut s = store.lock();
                s.push_front((chrono::Local::now().format("%-I:%M").to_string(), app, text));
                s.truncate(30);
                in_call = false;
            }
        }
    });
    #[cfg(not(target_os = "linux"))]
    let _ = store;
}

// ---------------------------------------------------------------- visualizer audio
/// The firmware's visualizer effects, in order (0-3 classic, 4-9 abstract).
pub const VIZ_NAMES: [&str; 10] = ["Bars", "Mirror", "Dots", "Wave", "Plasma", "Tunnel", "Warp", "Ribbons", "Bloom", "Scope"];

/// 16 bar heights (0-100) from what the computer is playing. Linux: the sound card's monitor via parec.
/// When the computer makes no sound (music on a phone or speaker through Spotify Connect, or another OS),
/// a beat-like animation that follows play/pause takes over.
pub struct Audio { rx: Option<crossbeam_channel::Receiver<[u8; 16]>>, last: [u8; 16], phase: f32, last_real: Option<std::time::Instant>, beat: f32 }

/// 16 log-spaced bands, 60 Hz .. 8 kHz (Goertzel power at each band centre), smoothed in `env` (same on every OS).
fn bands(s: &[f32], rate: f32, env: &mut [f32; 16]) -> [u8; 16] {
    let mut bars = [0u8; 16];
    for (k, bar) in bars.iter_mut().enumerate() {
        let f = 60.0 * (8000.0f32 / 60.0).powf(k as f32 / 15.0);
        let w = 2.0 * std::f32::consts::PI * f / rate;
        let (mut s1, mut s2) = (0f32, 0f32);
        for x in s { let s0 = x + 2.0 * w.cos() * s1 - s2; s2 = s1; s1 = s0; }
        let p = (s1 * s1 + s2 * s2 - 2.0 * w.cos() * s1 * s2).max(0.0).sqrt() / s.len() as f32;
        let db = (20.0 * (p + 1e-6).log10() + 70.0).clamp(0.0, 60.0) / 60.0;
        env[k] = if db > env[k] { db } else { env[k] * 0.82 + db * 0.18 };
        *bar = (env[k] * 100.0) as u8;
    }
    bars
}

impl Audio {
    pub fn start() -> Audio {
        #[cfg(target_os = "linux")]
        {
            let (tx, rx) = crossbeam_channel::bounded(4);
            std::thread::spawn(move || loop {                // restart the capture if it ever ends
                use std::io::Read;
                let Ok(mut child) = std::process::Command::new("parec").args(["-d", "@DEFAULT_MONITOR@", "--format=s16le", "--rate=22050", "--channels=1", "--latency-msec=40"])
                    .stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn() else { return };
                let mut out = child.stdout.take().unwrap();
                let mut buf = vec![0u8; 2048];
                let mut env = [0f32; 16];
                while out.read_exact(&mut buf).is_ok() {
                    let s: Vec<f32> = buf.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
                    let bars = bands(&s, 22050.0, &mut env);
                    if bars.iter().any(|b| *b > 2) { let _ = tx.try_send(bars); }   // pure silence doesn't count as sound
                }
                let _ = child.kill();
                let _ = child.wait();
                std::thread::sleep(std::time::Duration::from_secs(2));
            });
            return Audio { rx: Some(rx), last: [0; 16], phase: 0.0, last_real: None, beat: 0.0 };
        }
        #[cfg(target_os = "windows")]
        {
            // what Windows plays, from every app (before: only an animation while a player reported "playing" to the
            // media controls, so apps that don't, like the Android subsystem, showed nothing)
            let (tx, rx) = crossbeam_channel::bounded(4);
            std::thread::Builder::new().name("visualizer-audio".into()).spawn(move || {
                let mut env = [0f32; 16];
                let mut last_err = String::new();
                loop {
                    let r = crate::platform::loopback(&mut |s, rate| {
                        let bars = bands(s, rate as f32, &mut env);
                        if bars.iter().any(|b| *b > 2) { let _ = tx.try_send(bars); }
                    });
                    if let Err(e) = r { if e != last_err { nd104_core::say!("visualizer: ERROR can't capture the computer's sound: {e}"); last_err = e; } }
                    std::thread::sleep(std::time::Duration::from_secs(2));
                }
            }).ok();
            return Audio { rx: Some(rx), last: [0; 16], phase: 0.0, last_real: None, beat: 0.0 };
        }
        #[allow(unreachable_code)]
        Audio { rx: None, last: [0; 16], phase: 0.0, last_real: None, beat: 0.0 }
    }

    pub fn bars(&mut self, playing: bool) -> [u8; 16] {
        if let Some(rx) = &self.rx {
            while let Ok(b) = rx.try_recv() { self.last = b; self.last_real = Some(std::time::Instant::now()); }
            if self.last_real.map(|t| t.elapsed().as_millis() < 1200).unwrap_or(false) { return self.last; }
        }
        // no sound here: a lively beat (about 120 BPM at 50 ms frames) with drifting bands
        self.phase += 0.22;
        self.beat = if (self.phase / 0.22) as u32 % 10 == 0 { 1.0 } else { self.beat * 0.72 };
        let mut b = [0u8; 16];
        for (k, x) in b.iter_mut().enumerate() {
            let v = if playing {
                let wave = (self.phase * 0.6 + k as f32 * 0.55).sin() * 0.5 + 0.5;
                let kick = self.beat * (1.0 - k as f32 / 16.0);
                (wave * (55.0 - k as f32 * 2.0) + kick * 45.0 + rand::random::<f32>() * 12.0).clamp(4.0, 100.0)
            } else { 3.0 };
            *x = v as u8;
        }
        b
    }
}

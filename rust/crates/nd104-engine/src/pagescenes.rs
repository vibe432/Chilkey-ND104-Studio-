//! System and Storage, drawn as scenes (dark, with gauges and bars) on their own pages.
use nd104_core::scene::{mix, Scene, CENTER, F12, F17, F21, LEFT, RIGHT};
use nd104_core::sysinfo_ext::Drive;

pub const SYSTEM: u8 = 0x80 | 2;    // scene target: page 2 (System)
pub const STORAGE: u8 = 0x80 | 6;   // page 6 (Storage)

/// The accent chosen in Studio (Look → Accent colour): what Studio wants the screen to use.
pub fn studio_accent() -> u32 {
    let s = nd104_core::config::Config::load().str("firmware", "accent", "#A78BFA");
    u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0xA78BFA)
}

/// The accent colour the screen is using right now (its own Settings, "Match clock", Studio's choice...), so the
/// pages drawn here match the ones the screen draws; asked at most every 5 s. Older screen firmware: Studio's accent.
pub fn accent() -> u32 {
    use parking_lot::Mutex;
    static C: Mutex<Option<(std::time::Instant, u32)>> = Mutex::new(None);
    if let Some((t, c)) = *C.lock() { if t.elapsed() < std::time::Duration::from_secs(5) { return c; } }
    // the whole colour read twice and kept only if both agree: a reply says only its value, not what was asked, and on
    // a slow link (Bluetooth, the emulator) a late answer to an earlier question could land on one of these and the
    // pages flickered between accents (blue, gold...)
    let read = || nd104_core::device::Device::keyboard().ok().and_then(|kb| {
        let q = |w: u8| nd104_core::protocol::query(&kb, w).ok().flatten().filter(|v| *v < 0x80);
        (q(0x4F) == Some(1)).then_some(())?;
        Some((q(0x4C)? as u32) << 17 | (q(0x4D)? as u32) << 9 | (q(0x4E)? as u32) << 1)
    });
    let from_screen = read().filter(|a| read() == Some(*a));
    let c = from_screen.unwrap_or_else(studio_accent);
    *C.lock() = Some((std::time::Instant::now(), c));
    c
}

/// How full / busy, in the accent colour; red only when it's nearly maxed out.
fn level(v: u8) -> u32 { if v >= 90 { 0xEF4444 } else { accent() } }

fn backdrop(s: &mut Scene, title: &str, accent: u32, right: &str) {
    s.gradient(0, 0, 320, 172, 0x121826, 0x07090E);
    s.circle(14, 11, 4, accent);
    s.text(24, 3, 160, F12, LEFT, 0xFFFFFF, title);
    if !right.is_empty() { s.text(150, 3, 162, F12, RIGHT, 0xB8C0CC, right); }
}

/// A ring gauge: value 0-100 sweeps clockwise from the bottom-left, like a speedometer.
fn gauge(s: &mut Scene, cx: i32, cy: i32, r: i32, v: u8, color: u32, big: &str, name: &str, sub: &str) {
    let (a0, span) = (160u32, 192u32);                       // from about 7 o'clock round to 5 o'clock
    let end = |p: u32| ((a0 + span * p / 100) % 256) as u8;
    s.arc(cx, cy, r, 9, a0 as u8, end(100), 0x1D2433);
    if v > 0 { s.arc(cx, cy, r, 9, a0 as u8, end(v.min(100) as u32), color); }
    s.circle(cx, cy, r - 13, 0x0E131D);
    s.text(cx - 40, cy - 15, 80, F21, CENTER, 0xFFFFFF, big);
    s.text(cx - 40, cy + 10, 80, F12, CENTER, mix(color, 0xFFFFFF, 0.35), name);
    if !sub.is_empty() { s.text(cx - 50, cy + r - 4, 100, F12, CENTER, 0x8A93A3, sub); }
}

/// cpu %, ram %, used / total GB, temperature (in the user's unit), CPU history (oldest first, 0-100), uptime (s).
/// Everything in the accent colour (red only when CPU/RAM pass 90% or it's running hot).
pub fn system(cpu: u8, ram: u8, used: f32, total: f32, temp: f32, unit: &str, hist: &[u8], up: u64) -> Scene {
    let mut s = Scene::new();
    let acc = accent();
    let hot = if unit == "F" { temp >= 185.0 } else { temp >= 85.0 };
    let upt = if up > 0 { format!("Up {}", nd104_core::sysinfo_ext::dur(up)) } else { String::new() };
    backdrop(&mut s, "SYSTEM", acc, &upt);
    gauge(&mut s, 70, 70, 44, cpu, level(cpu), &format!("{cpu}%"), "CPU", "");
    gauge(&mut s, 180, 70, 44, ram, level(ram), &format!("{ram}%"), "RAM", &format!("{used:.1} / {total:.0} GB"));
    // temperature: a small thermometer on the right, the reading under it
    let tpct = if unit == "F" { (temp - 86.0) / (212.0 - 86.0) * 100.0 } else { (temp - 30.0) / 70.0 * 100.0 }.clamp(0.0, 100.0) as i32;
    let tc = if hot { 0xEF4444 } else { acc };
    s.rounded(272, 30, 16, 70, 8, 0x1D2433);
    s.rounded(276, 34 + (62 - 62 * tpct / 100), 8, 62 * tpct / 100 + 1, 4, tc);
    s.circle(280, 104, 11, 0x1D2433);
    s.circle(280, 104, 7, tc);
    s.text(245, 118, 70, F12, CENTER, if hot { 0xEF4444 } else { 0xD7DEE8 }, &if temp > 0.0 { format!("{:.0} {unit}", temp) } else { "TEMP".into() });
    // CPU over the last minute along the bottom: scaled to its own peak, so an idle minute still shows its shape
    s.card(10, 134, 300, 34, 8, 0x0E131D);
    let n = hist.len().min(48);
    let recent = &hist[hist.len() - n..];
    let peak = recent.iter().copied().max().unwrap_or(0);
    let top = (peak as i32).max(20);
    s.text(16, 136, 90, F12, LEFT, 0x6B7484, "LAST MINUTE");
    s.text(16, 151, 90, F12, LEFT, 0x8A93A3, &format!("Peak {peak}%"));
    for (k, &v) in recent.iter().enumerate() {
        let h = (v as i32 * 26 / top).clamp(1, 26);
        s.fill(104 + (48 - n as i32 + k as i32) * 4, 163 - h, 3, h, if v >= 90 { 0xEF4444 } else { mix(acc, 0x0E131D, 0.15) });
    }
    s
}

/// The picked card: its shadow, then an even 2 px ring in the accent colour all the way round, then the card
/// (drawn in this order so the shadow can't cover part of the ring).
fn picked(s: &mut Scene, x: i32, y: i32, w: i32, h: i32, r: i32) {
    s.rounded(x + 2, y + 3, w, h, r, 0x000000);
    s.rounded(x - 2, y - 2, w + 4, h + 4, r + 2, accent());
    s.rounded(x, y, w, h, r, 0x1B2233);
}

fn gb(b: u64) -> String {
    let g = b as f64 / 1e9;
    if g >= 1000.0 { format!("{:.1} TB", g / 1000.0) } else { format!("{g:.0} GB") }
}

/// Storage: every drive's free space and health. `new[i]`: drive i was plugged in a moment ago (shown first, marked).
/// 1 drive: one big card; 2-3: a row each; 4 and more: compact rows, 5 at a time (`page` turns them).
/// `sel`: the drive the knob picked (its page is shown, with a ring round it). `note`: a message in place of the count.
pub fn storage(drives: &[Drive], new: &[bool], page: usize, sel: Option<usize>, note: Option<(&str, u32)>) -> Scene {
    let mut s = Scene::new();
    let n = drives.len();
    // newly plugged drives first, then the rest in their usual order
    let mut idx: Vec<usize> = (0..n).collect();
    idx.sort_by_key(|&i| !new.get(i).copied().unwrap_or(false));
    let per = if n <= 3 { 3 } else { 5 };
    let pages = n.div_ceil(per).max(1);
    let pg = match sel.and_then(|i| idx.iter().position(|&k| k == i)) { Some(at) => at / per, None => page % pages };
    let right = match n { 0 => String::new(), 1 => "1 drive".into(), _ if pages > 1 => format!("{n} drives  ·  {}/{pages}", pg + 1), _ => format!("{n} drives") };
    backdrop(&mut s, "STORAGE", accent(), if note.is_some() { "" } else { &right });
    if let Some((t, c)) = note { s.text(130, 3, 182, F12, RIGHT, c, t); }
    if n == 0 {
        s.text(0, 76, 320, F17, CENTER, 0xB8C0CC, "No drives found");
        return s;
    }
    let is_usb = |d: &Drive| { let k = d.kind.to_lowercase(); k.contains("usb") || k.contains("removable") };
    let health_col = |d: &Drive| match d.health_level { 0 => 0x4ADE80, 1 => 0xF59E0B, 2 => 0xEF4444, _ => 0x8A93A3 };
    let bar_col = |pct: u8| if pct >= 90 { 0xEF4444 } else { accent() };     // accent; red when nearly full
    let mounted = |d: &Drive| d.total > 0 && !d.health.eq_ignore_ascii_case("not mounted");
    let name_of = |d: &Drive| if d.model.is_empty() { d.kind.clone() } else { d.model.clone() };
    let shown: Vec<usize> = idx.iter().copied().skip(pg * per).take(per).collect();
    if n <= 3 {
        let rowh = match n { 1 => 140, 2 => 68, _ => 46 };
        for (k, &i) in shown.iter().enumerate() {
            let d = &drives[i];
            let fresh = new.get(i).copied().unwrap_or(false);
            let y = 24 + k as i32 * (rowh + 4);
            if sel == Some(i) { picked(&mut s, 8, y, 304, rowh, 10); } else { s.card(8, y, 304, rowh, 10, 0x151B28); }
            let ic = accent();
            s.rounded(16, y + 9, 22, 28, 4, mix(ic, 0x151B28, 0.75));
            s.rounded(19, y + 12, 16, 4, 2, ic);
            s.circle(27, y + 28, 4, ic);
            // health: "HEALTHY - 48C - 498 days on" -> a short tag on the right, the rest after the free space
            let mut parts = d.health.split(" - ");
            let word = parts.next().unwrap_or("").trim().to_string();
            let extra: Vec<String> = parts.map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
            let tag = if fresh { "NEW".to_string() } else if !mounted(d) { "Not mounted".to_string() }
                      else if d.health_level == 3 { String::new() }
                      else { let w = word.to_lowercase(); let mut c = w.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() };
            s.text(46, y + 4, 180, F12, LEFT, 0xFFFFFF, &name_of(d));
            let detail = if !mounted(d) { format!("{}  ·  {}{}", gb(d.total), if is_usb(d) { "USB" } else { d.kind.as_str() }, if fresh { "  ·  Not mounted" } else { "" }) }
                         else if extra.is_empty() { format!("{} free of {}", gb(d.free), gb(d.total)) }
                         else { format!("{} free of {}  ·  {}", gb(d.free), gb(d.total), extra[0]) };
            s.text(46, y + 19, 258, F12, LEFT, 0x9AA3B2, &detail);
            if !tag.is_empty() {
                let col = if fresh { accent() } else if !mounted(d) { 0x8A93A3 } else { health_col(d) };
                let tw = (tag.len() as i32 * 7 + 16).max(52);
                s.rounded(304 - tw, y + 4, tw, 15, 7, mix(col, 0x151B28, 0.8));
                s.text(304 - tw, y + 3, tw, F12, CENTER, col, &tag);
            }
            if n <= 2 && !mounted(d) {                               // room to say why there's no free space
                s.text(46, y + if n == 1 { 56 } else { 34 }, 258, F12, LEFT, 0x6B7484, "Mount it to see free space");
            }
            if n == 2 && mounted(d) {                                // two drives: room for how full each is
                s.text(46, y + 34, 258, F12, LEFT, 0xD7DEE8, &format!("{}% used", d.used_pct));
            }
            if n == 1 && mounted(d) {                                // one drive: the big number, a thick bar, then used / free
                s.text(46, y + 56, 200, F21, LEFT, 0xFFFFFF, &format!("{}% used", d.used_pct));
                s.rounded(46, y + 92, 258, 10, 5, 0x252D3D);
                s.rounded(46, y + 92, (258 * d.used_pct.min(100) as i32 / 100).max(10), 10, 5, bar_col(d.used_pct));
                s.text(46, y + 112, 200, F12, LEFT, 0x9AA3B2, &format!("{} used  ·  {} free", gb(d.total.saturating_sub(d.free)), gb(d.free)));
                if !d.kind.is_empty() { s.text(244, y + 112, 60, F12, RIGHT, 0x6B7484, &d.kind); }
            } else if mounted(d) {
                let (bx, by, bw) = (46, y + rowh - 12, 258);
                s.rounded(bx, by, bw, 6, 3, 0x252D3D);
                s.rounded(bx, by, (bw * d.used_pct.min(100) as i32 / 100).max(6), 6, 3, bar_col(d.used_pct));
            }
        }
    } else {
        // compact rows: icon (its dot = health), name, free space on the right, a thin bar under
        for (k, &i) in shown.iter().enumerate() {
            let d = &drives[i];
            let fresh = new.get(i).copied().unwrap_or(false);
            let y = 22 + k as i32 * 30;
            if sel == Some(i) { picked(&mut s, 8, y, 304, 28, 8); } else { s.card(8, y, 304, 28, 8, 0x151B28); }
            let ic = accent();
            s.rounded(14, y + 5, 14, 18, 3, mix(ic, 0x151B28, 0.7));
            s.circle(21, y + 15, 3, if mounted(d) { health_col(d) } else { 0x5B6474 });
            let name = if fresh { format!("NEW  {}", name_of(d)) } else { name_of(d) };
            s.text(34, y + 1, 168, F12, LEFT, if fresh { accent() } else { 0xFFFFFF }, &name);
            let right = if mounted(d) { format!("{} free", gb(d.free)) } else { "Not mounted".to_string() };
            s.text(196, y + 1, 108, F12, RIGHT, 0x9AA3B2, &right);
            if mounted(d) {
                s.rounded(34, y + 19, 270, 4, 2, 0x252D3D);
                s.rounded(34, y + 19, (270 * d.used_pct.min(100) as i32 / 100).max(4), 4, 2, bar_col(d.used_pct));
            }
        }
    }
    s
}

/// Bytes a second, short: "12.3 MB/s", "850 KB/s", "idle".
pub fn rate(b: f32) -> String {
    if b < 1000.0 { "idle".into() } else if b < 1e6 { format!("{:.0} KB/s", b / 1e3) } else if b < 1e8 { format!("{:.1} MB/s", b / 1e6) } else { format!("{:.0} MB/s", b / 1e6) }
}

/// One drive's own screen: where it's mounted, how full, reads/writes right now (a graph: reads up, writes down),
/// the buttons (`btn` picked; `busy`: dimmed) and a status line.
pub fn drive(d: &Drive, fs: &str, io: &[(f32, f32)], buttons: &[&str], btn: usize, busy: bool, status: &str, status_col: u32) -> Scene {
    let mut s = Scene::new();
    let acc = accent();
    let mounted = d.total > 0 && !d.health.eq_ignore_ascii_case("not mounted");
    let name = if d.model.is_empty() { d.kind.clone() } else { d.model.clone() };
    let right = if d.kind.is_empty() { gb(d.total) } else { format!("{}  ·  {}", d.kind, gb(d.total)) };
    backdrop(&mut s, &name, acc, &right);
    let place = d.mounts.iter().min_by_key(|m| m.len()).map(|m| {
        let parts: Vec<&str> = m.split('/').collect();
        if m.starts_with("/run/media/") || m.starts_with("/media/") { parts.last().copied().unwrap_or("").to_string() } else { m.clone() }
    });
    let line = match (&place, fs.is_empty()) {
        (Some(p), false) => format!("{fs}  ·  {p}"), (Some(p), true) => p.clone(),
        (None, false) => format!("{fs}  ·  Not mounted"), (None, true) => "Not mounted".into(),
    };
    s.text(10, 21, 300, F12, LEFT, 0x9AA3B2, &line);
    if mounted {
        let col = if d.used_pct >= 90 { 0xEF4444 } else { acc };
        s.rounded(10, 39, 300, 8, 4, 0x252D3D);
        s.rounded(10, 39, (300 * d.used_pct.min(100) as i32 / 100).max(8), 8, 4, col);
        s.text(10, 49, 200, F12, LEFT, 0xD7DEE8, &format!("{}% used  ·  {} free", d.used_pct, gb(d.free)));
    } else {
        s.text(10, 40, 300, F12, LEFT, 0x6B7484, "Mount it to see free space");
    }
    let mut hp = d.health.split(" - ").map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    let word = hp.next().unwrap_or_default();
    let temp = hp.next();
    if d.health_level < 3 {
        let w = word.to_lowercase(); let mut c = w.chars();
        let w = c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
        let hc = match d.health_level { 0 => 0x4ADE80, 1 => 0xF59E0B, _ => 0xEF4444 };
        s.text(210, 49, 100, F12, RIGHT, hc, &match temp { Some(t) => format!("{w}  ·  {t}"), None => w });
    }
    // reads and writes: numbers on the left, the last ~40 s as a graph on the right
    s.card(8, 68, 304, 52, 8, 0x0E131D);
    let (r, w) = io.last().copied().unwrap_or((0.0, 0.0));
    let (rc, wc) = (acc, mix(acc, 0xFFFFFF, 0.55));                // reads: the accent, writes: a paler accent
    s.circle(18, 80, 3, rc);
    s.text(26, 73, 120, F12, LEFT, 0xD7DEE8, &format!("Read  {}", rate(r)));
    s.circle(18, 104, 3, wc);
    s.text(26, 97, 120, F12, LEFT, 0xD7DEE8, &format!("Write  {}", rate(w)));
    let n = io.len().min(38);
    let top = io[io.len() - n..].iter().fold(1e6f32, |m, &(a, b)| m.max(a).max(b));
    let (gx, mid) = (156, 94);
    s.fill(gx, mid, 150, 1, 0x252D3D);
    for (k, &(a, b)) in io[io.len() - n..].iter().enumerate() {
        let x = gx + (38 - n as i32 + k as i32) * 4;
        let ha = (a / top * 21.0).round() as i32;
        let hb = (b / top * 21.0).round() as i32;
        if ha > 0 { s.fill(x, mid - ha, 3, ha, rc); }
        if hb > 0 { s.fill(x, mid + 1, 3, hb, wc); }
    }
    // buttons
    let k = buttons.len().max(1) as i32;
    let bw = (304 - (k - 1) * 6) / k;
    for (i, b) in buttons.iter().enumerate() {
        let x = 8 + i as i32 * (bw + 6);
        let on = i == btn;
        let fill = if busy { 0x151B28 } else if on { acc } else { 0x1D2433 };
        s.rounded(x, 126, bw, 22, 11, fill);
        let tc = if busy { 0x5B6474 } else if on { if lum(acc) > 150 { 0x0B0E14 } else { 0xFFFFFF } } else { 0xD7DEE8 };
        s.text(x, 129, bw, F12, CENTER, tc, b);
    }
    if !status.is_empty() { s.text(8, 153, 304, F12, CENTER, status_col, status); }
    s
}

fn lum(c: u32) -> u32 { (((c >> 16) & 255) * 299 + ((c >> 8) & 255) * 587 + (c & 255) * 114) / 1000 }

pub const WIFI: u8 = 0x80 | 4;      // page 4 (Wi-Fi)
pub const POMODORO: u8 = 0x80 | 3;  // page 3 (Pomodoro)

/// Wi-Fi: `f` = the monitor's fields [ssid, status, connected for, down today, signal, details, outages], signal 0-100.
/// In the accent colour; amber / red only when the internet is gone.
pub fn wifi(f: &[String], signal: u8, up: bool, st: &crate::speedtest::State) -> Scene {
    let mut s = Scene::new();
    let acc = accent();
    let get = |i: usize| f.get(i).cloned().unwrap_or_default();
    let status = get(1);
    let offline = !up && status == "OFFLINE";
    let col = if up { acc } else if status == "NO INTERNET" { 0xF59E0B } else { 0xEF4444 };
    s.gradient(0, 0, 320, 172, 0x121826, 0x07090E);
    s.circle(14, 11, 4, col);
    s.text(24, 3, 160, F12, LEFT, 0xFFFFFF, "WI-FI");
    s.text(150, 3, 162, F12, RIGHT, if up { mix(acc, 0xFFFFFF, 0.45) } else { col }, &status);
    // signal: the fan (lit by strength) on its own card, the reading and a 5-step bar under it
    s.card(8, 22, 96, 110, 10, 0x151B28);
    let (cx, cy) = (56, 86);
    let lit = if offline { 0 } else if signal >= 67 { 3 } else if signal >= 34 { 2 } else { 1 };
    for k in 0..3 {
        let r = 15 + k * 14;
        s.arc(cx, cy, r, 7, 224, 32, if k < lit { col } else { 0x252D3D });
    }
    s.circle(cx, cy + 1, 5, if lit > 0 { col } else { 0x252D3D });
    s.text(8, 98, 96, F12, CENTER, 0xD7DEE8, &get(4));
    let steps = if offline { 0 } else { (signal as i32 + 19) / 20 };
    for k in 0..5 { s.rounded(20 + k * 15, 119, 12, 5, 2, if k < steps { col } else { 0x252D3D }); }
    // the network: name, band and speed, then how long it's been up and how long it was down today
    // "Hide personal details" (Studio ▸ Showcase, for recordings you post): a made-up network name and address
    let private = nd104_core::config::Config::load().bool("showcase", "hide_personal", false);
    let name = if private && !get(0).is_empty() { "Home Wi-Fi".to_string() } else { get(0) };
    s.text(114, 21, 198, F21, LEFT, 0xFFFFFF, &name);
    let details: Vec<String> = get(5).split(" - ").map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
    let ip = details.iter().find(|x| x.starts_with("IP ")).cloned().map(|x| if private { "IP 192.168.1.20".to_string() } else { x }).unwrap_or_default();
    let link: Vec<String> = details.iter().filter(|x| !x.starts_with("IP ")).cloned().collect();
    s.text(114, 46, 198, F12, LEFT, 0x9AA3B2, &link.join("  ·  "));
    let tile = |s: &mut Scene, x: i32, label: &str, value: &str, c: u32| {
        s.card(x, 64, 95, 40, 8, 0x151B28);
        s.fill(x + 8, 68, 3, 11, acc);
        s.text(x + 15, 66, 78, F12, LEFT, 0x8A93A3, label);
        s.text(x + 8, 81, 84, F17, LEFT, c, value);
    };
    tile(&mut s, 114, "UP FOR", &get(2), 0xFFFFFF);
    let down = get(3);
    let clean = down.is_empty() || down.starts_with('0');
    tile(&mut s, 215, "DOWNTIME", if down.is_empty() { "0s" } else { &down }, if clean { mix(acc, 0xFFFFFF, 0.3) } else { 0xF87171 });
    s.text(114, 108, 198, F12, LEFT, 0xB8C0CC, &ip);
    let outages = get(6);
    s.text(114, 122, 198, F12, LEFT, if outages.starts_with("Offline") { 0xF87171 } else { 0x6B7484 }, &outages);
    // speed test: press the knob. A bar fills through ping, download, upload.
    s.card(8, 138, 304, 30, 8, 0x0E131D);
    if st.running {
        let (k, what) = match st.phase { "ping" => (1, "Checking ping...".to_string()), "download" => (2, format!("Download  {:.0} Mbps", st.live)), _ => (3, format!("Upload  {:.0} Mbps", st.live)) };
        s.rounded(16, 160, 288, 4, 2, 0x252D3D);
        s.rounded(16, 160, 288 * k / 3, 4, 2, acc);
        s.text(16, 142, 288, F12, LEFT, 0xFFFFFF, &format!("Speed test {k}/3   {what}"));
    } else if let (Some(d), Some(u)) = (st.down, st.up) {
        s.circle(20, 153, 4, acc);
        s.text(30, 145, 278, F12, LEFT, 0xFFFFFF, &format!("Down {d:.0}  ·  Up {u:.0} Mbps  ·  Ping {:.0} ms", st.ping_ms.unwrap_or(0.0)));
    } else if !st.error.is_empty() {
        s.text(16, 145, 290, F12, LEFT, 0xEF4444, &st.error);
    } else {
        s.circle(20, 153, 4, acc);
        s.text(30, 145, 278, F12, LEFT, mix(acc, 0xFFFFFF, 0.3), "Press the knob for a speed test");
    }
    s
}

/// Pomodoro: phase 0 ready / 1 focus / 2 short break / 3 long break; seconds left and phase length; focus rounds done
/// (0-3); the timers (name, focus, short break, long break minutes) and the one picked. All in the accent colour:
/// focus in the accent itself, breaks in a lighter shade of it.
pub fn pomodoro(phase: u8, running: bool, done: u8, left: u32, len: u32, presets: &[(String, u8, u8, u8)], pick: usize) -> Scene {
    let mut s = Scene::new();
    let acc = accent();
    let light = mix(acc, 0xFFFFFF, 0.5);
    let bg = 0x0E131D;
    let (name, col) = match phase { 1 => ("FOCUS", acc), 2 => ("SHORT BREAK", light), 3 => ("LONG BREAK", light), _ => ("READY", acc) };
    let paused = phase != 0 && !running;
    let ring = if paused { mix(col, bg, 0.55) } else { col };
    backdrop(&mut s, "POMODORO", acc, "");
    if phase != 0 { s.text(150, 3, 162, F12, RIGHT, if paused { 0x8A93A3 } else { mix(acc, 0xFFFFFF, 0.4) }, if paused { "Paused" } else { "Running" }); }
    let n = presets.len().max(1);
    let (pname, pf, ps, pl) = presets.get(pick % n).cloned().unwrap_or_else(|| ("CLASSIC 25 / 5".into(), 25, 5, 15));

    // the ring: track, hour ticks, the time gone by, and a dot where it's got to
    let (cx, cy, r, t) = (84, 98, 64, 12);
    s.circle(cx, cy, r + 3, 0x0B0F17);
    s.arc(cx, cy, r, t, 0, 0, 0x1D2433);
    let frac = if phase == 0 { 0.0 } else if len > 0 { (len.saturating_sub(left)) as f32 / len as f32 } else { 0.0 };
    if frac > 0.004 { s.arc(cx, cy, r, t, 0, ((frac * 255.0) as u32).clamp(1, 255) as u8, ring); }
    for k in 0..12 {
        let a = k as f32 * std::f32::consts::TAU / 12.0;
        let rr = (r - t - 7) as f32;
        s.circle(cx + (rr * a.sin()).round() as i32, cy - (rr * a.cos()).round() as i32, if k % 3 == 0 { 2 } else { 1 }, if k % 3 == 0 { 0x3A4252 } else { 0x2A3242 });
    }
    {
        let a = frac * std::f32::consts::TAU;
        let rm = (r - t / 2) as f32;
        let (dx, dy) = (cx + (rm * a.sin()).round() as i32, cy - (rm * a.cos()).round() as i32);
        s.circle(dx, dy, t / 2 + 3, bg);
        s.circle(dx, dy, t / 2 + 1, if phase == 0 { 0x3A4252 } else { 0xFFFFFF });
    }
    let (m, sec) = (left / 60, left % 60);
    s.text(cx - 50, cy - 20, 100, F21, CENTER, if paused { 0x8A93A3 } else { 0xFFFFFF }, &format!("{m:02}:{sec:02}"));
    let sub = if phase == 0 { "READY".to_string() } else if paused { "PAUSED".into() } else { format!("of {} min", len.div_ceil(60)) };
    s.text(cx - 50, cy + 8, 100, F12, CENTER, if paused { 0x8A93A3 } else { col }, &sub);

    let x = 168;
    if phase == 0 {
        // ready: the timers as a short list, the picked one lit (turn the knob to change it)
        s.text(x, 24, 144, F12, LEFT, 0x6B7484, "PICK A TIMER");
        for (row, off) in [(0, n - 1), (1, 0), (2, 1)] {
            if n < 3 && row != 1 { continue; }                     // too few timers for a list: just the picked one
            let p = &presets.get((pick + off) % n).map(|x| x.0.clone()).unwrap_or_default();
            let y = 44 + row * 26;
            if row == 1 {
                s.rounded(x - 4, y - 2, 148, 24, 12, acc);
                s.text(x + 6, y + 2, 132, F12, LEFT, if lum(acc) > 150 { 0x0B0E14 } else { 0xFFFFFF }, p);
            } else {
                s.text(x + 6, y + 2, 132, F12, LEFT, 0x6B7484, p);
            }
        }
        s.text(x, 124, 144, F12, LEFT, 0x9AA3B2, &format!("Long break {pl} min"));
        s.text(x, 150, 144, F12, RIGHT, 0x6B7484, "Turn: pick   Press: start");
        return s;
    }
    // running / paused: which round, how far through, what comes next
    s.text(x, 24, 144, F17, LEFT, col, name);
    s.text(x, 46, 144, F12, LEFT, 0x8A93A3, &pname);
    let round = (done + if phase == 1 { 1 } else { 0 }).clamp(1, 4);
    s.text(x, 66, 144, F12, LEFT, 0xD7DEE8, &format!("Round {round} of 4"));
    for k in 0..4u8 {
        let px = x + k as i32 * 36;
        s.rounded(px, 84, 32, 6, 3, 0x1D2433);
        let fill = if k < done { 32 } else if k == done && phase == 1 { (32.0 * frac).round() as i32 } else { 0 };
        if fill > 0 { s.rounded(px, 84, fill.max(6), 6, 3, if k < done { acc } else { ring }); }
    }
    let (nname, nmin) = match phase { 1 if done + 1 >= 4 => ("Long break", pl), 1 => ("Short break", ps), _ => ("Focus", pf) };
    s.card(x - 4, 100, 148, 40, 8, 0x151B28);
    s.fill(x + 4, 106, 3, 28, light);
    s.text(x + 12, 103, 128, F12, LEFT, 0x6B7484, "UP NEXT");
    s.text(x + 12, 119, 128, F12, LEFT, 0xFFFFFF, &format!("{nname}  ·  {nmin} min"));
    s.text(x, 150, 144, F12, RIGHT, 0x6B7484, if running { "Press: pause" } else { "Press: resume" });
    s
}

pub const NOTES: u8 = 0x80 | 5;    // page 5 (Notes)

/// Notes: up to 6 rows (text, done), `cur` = the row being typed (typing mode), `tag` = the message top right,
/// `left` = how many are still to do. Checkboxes, the typing line and the title in the accent colour; done ones
/// greyed and crossed out.
pub fn notes(rows: &[(String, bool)], cur: Option<usize>, tag: &str, left: usize, empty: bool) -> Scene {
    let mut s = Scene::new();
    let acc = accent();
    let typing = cur.is_some();
    backdrop(&mut s, "NOTES", acc, "");
    if !empty { s.text(70, 3, 80, F12, LEFT, 0x6B7484, &if left == 0 { "all done".to_string() } else { format!("{left} to do") }); }
    s.text(150, 3, 162, F12, RIGHT, if typing { acc } else { 0x6B7484 }, tag);
    if empty {
        s.card(8, 30, 304, 134, 10, 0x151B28);
        s.rounded(146, 58, 28, 32, 4, mix(acc, 0x151B28, 0.75));
        for k in 0..3 { s.fill(152, 66 + k * 8, 16, 2, acc); }
        s.text(8, 100, 304, F17, CENTER, 0xFFFFFF, "Nothing here yet");
        s.text(8, 124, 304, F12, CENTER, 0x8A93A3, "Press the knob and start typing");
        return s;
    }
    // ruled lines, like a notepad, under every row (filled or not)
    for k in 0..6 { s.fill(12, 24 + k * 24 + 23, 296, 1, 0x161C29); }
    for (i, (text, done)) in rows.iter().enumerate().take(6) {
        let y = 24 + i as i32 * 24;
        let here = cur == Some(i);
        if here {
            s.rounded(6, y, 308, 23, 6, mix(acc, 0x0E131D, 0.8));
            s.fill(6, y + 4, 3, 15, acc);
        }
        // the checkbox: a filled accent box with a tick when done, an outline otherwise
        let (bx, by) = (16, y + 5);
        if *done {
            s.rounded(bx, by, 14, 14, 4, acc);
            let ink = if lum(acc) > 150 { 0x0B0E14 } else { 0xFFFFFF };
            s.line(bx + 3, by + 7, bx + 6, by + 10, 2, ink);
            s.line(bx + 6, by + 10, bx + 11, by + 4, 2, ink);
        } else {
            s.rounded(bx, by, 14, 14, 4, if here { acc } else { mix(acc, 0x0E131D, 0.45) });
            s.rounded(bx + 2, by + 2, 10, 10, 3, if here { mix(acc, 0x0E131D, 0.8) } else { 0x0E131D });
        }
        let shown: String = if here { let k = text.chars().count(); text.chars().skip(k.saturating_sub(29)).collect() } else { text.clone() };
        let col = if *done { 0x5B6474 } else { 0xFFFFFF };
        s.text(38, y + 1, 270, F17, LEFT, col, &shown);
        if *done {                                                  // crossed out (about the text's width)
            let w = (shown.chars().count() as i32 * 8).clamp(8, 266);
            s.fill(38, y + 12, w, 1, 0x5B6474);
        }
    }
    s
}

pub const PET: u8 = 0x80 | 7;       // page 7 (Pet)

/// The pet's room: the house (walls, window with the real time of day outside, floor, rug, lights, furniture:
/// see room.rs and pet_home), the pet (its sprite slots, alternating frames) or its grave, a speech bubble, the
/// stats and the menu. `f`/`n` = the pet's view (see Pet::view): f = [name, line, message, tile0..3];
/// n = [food, fun, energy, clean, selected tile, frame A, frame B, item slot]. `room`: what's in each spot.
pub fn pet_room(f: &[String], n: &[u8], tick: u32, room: &nd104_core::pet::RoomView) -> Scene {
    let mut s = Scene::new();
    let acc = accent();
    let get = |i: usize| f.get(i).cloned().unwrap_or_default();
    let num = |i: usize| n.get(i).copied().unwrap_or(0);
    let hour = std::env::var("ND104_HOUR").ok().and_then(|h| h.parse().ok())          // previews can pick the time of day
        .unwrap_or_else(|| chrono::Local::now().format("%H").to_string().parse::<u32>().unwrap_or(12));
    let night = !(7..19).contains(&hour);
    let dusk = hour == 18 || hour == 19 || hour == 6;
    let c = crate::room::Ctx { acc, night, dusk, tick };
    let spot = |k: &str| { let i = nd104_core::pet_home::SPOTS.iter().position(|s| s.0 == k).unwrap_or(0);
                           room.spots.get(i).cloned().unwrap_or_else(|| nd104_core::pet_home::default_for(k).to_string()) };
    // back to front: wall, window, art, lights, floor, rug, furniture, the pet
    for k in ["wall", "window", "art", "lights", "floor", "rug", "left", "right", "corner"] { crate::room::item(&mut s, &spot(k), &c, false); }
    if room.dead {
        crate::room::grave(&mut s);
    } else {
        let (fa, fb) = (num(5), num(6));
        let frame = if fb != 0xFF && tick % 2 == 1 { fb } else { fa };
        let bob = if fb != 0xFF && tick % 2 == 1 { 2 } else { 0 };
        s.ellipse(112, 127, 26, 5, mix(acc, 0x000000, 0.65));                  // shadow
        s.picture(frame, 72, 46 + bob, false);
        if num(7) != 0xFF { s.picture(7, 150, 98, false); }
    }
    if night {                                                                  // lights low at night; lamps and fairy lights glow
        s.tint(0, 0, 320, 172, 0x0A0820, 70);
        for k in ["lights", "window", "left", "right", "corner"] { crate::room::item(&mut s, &spot(k), &c, true); }
    }
    // speech bubble
    let msg = get(2);
    if !msg.is_empty() {
        let w = (msg.len() as i32 * 7 + 20).clamp(60, 190);
        let x = (112 - w / 2).max(2);
        s.rounded(x, 4, w, 18, 9, 0xF8FAFC);
        s.triangle([(106, 21), (116, 21), (111, 28)], 0xF8FAFC);
        s.text(x, 5, w, F12, CENTER, 0x1E1B2E, &msg);
    }
    // name, line, stats (the line turns red while it's in danger)
    s.card(216, 6, 98, 88, 10, 0x0F1420);                                    // compact, so tall corner furniture shows
    s.fill(224, 10, 3, 16, if room.dead { 0x6B7280 } else { acc });
    s.text(231, 8, 80, F17, LEFT, 0xFFFFFF, &get(0));
    let danger = room.danger_h.is_some_and(|h| h >= 12.0);
    s.text(224, 27, 88, F12, LEFT, if danger { 0xF87171 } else if room.dead { 0x9AA3B2 } else { mix(acc, 0xFFFFFF, 0.45) }, &get(1));
    for (k, (lab, v)) in [("FOOD", num(0)), ("FUN", num(1)), ("ENERGY", num(2)), ("CLEAN", num(3))].iter().enumerate() {
        let y = 44 + k as i32 * 12;
        let col = if room.dead { 0x4B5563 } else if *v < 25 { 0xEF4444 } else { acc };   // the accent; red when it's running low
        s.text(224, y - 2, 52, F12, LEFT, 0xB8C0CC, lab);
        s.rounded(278, y + 3, 30, 5, 2, 0x252D3D);
        s.rounded(278, y + 3, (30 * (*v).min(100) as i32 / 100).max(3), 5, 2, col);
    }
    // the menu, the selected button in the master accent
    let sel = num(4) as usize;
    for i in 0..4 {
        let t = get(3 + i);
        if t.is_empty() { continue; }
        let x = 6 + i as i32 * 78;
        let on = i == sel;
        s.rounded(x, 148, 74, 21, 8, if on { acc } else { mix(acc, 0x12101A, 0.85) });
        s.text(x, 150, 74, F12, CENTER, if on { if lum(acc) > 150 { 0x0B0A10 } else { 0xFFFFFF } } else { 0xD7DEE8 }, &t);
    }
    s
}

pub const SETTINGS: u8 = 0x80 | 8;  // page 8 (Settings)

/// HSV (0-255 each) to RGB888.
fn hsv(h: u8, s: u8, v: u8) -> u32 {
    let (h, s, v) = (h as f32 / 255.0 * 6.0, s as f32 / 255.0, v as f32 / 255.0);
    let i = h.floor() as i32 % 6; let f = h - h.floor();
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    let (r, g, b) = match i { 0 => (v, t, p), 1 => (q, v, p), 2 => (p, v, t), 3 => (p, q, v), 4 => (t, p, v), _ => (v, p, q) };
    ((r * 255.0) as u32) << 16 | ((g * 255.0) as u32) << 8 | (b * 255.0) as u32
}

/// Settings: a picture of the ND104 lit like the real one (effect, colour, brightness), and the list below.
/// rows = (label, value); `row` is selected, `edit` = turning changes its value.
/// `preview`: the Clock style row is picked: no keyboard picture; a dark stage where the screen draws the style live
/// (op 32), or for Classic (the stock font, which only the clock page has) the time as text, given here.
pub fn settings(rows: &[(String, String)], row: usize, edit: bool, effect: u8, hue: u8, sat: u8, bright: u8, tick: u32, preview: Option<&str>) -> Scene {
    let mut s = Scene::new();
    backdrop(&mut s, "SETTINGS", accent(), if edit { "Turn: adjust   Press: save" } else { "Turn: choose   Press: change" });
    if let Some(classic) = preview {
        s.rounded(6, 14, 308, 68, 8, 0x0B0F16);
        s.rounded(6, 14, 308, 2, 1, mix(accent(), 0x0B0F16, 0.4));
        if !classic.is_empty() { s.text(6, 34, 308, F21, CENTER, 0xFFFFFF, classic); }
    } else {
    // the keyboard: plate, keys (6 rows: function row + 5), the screen and the knob top right
    s.rounded(6, 18, 308, 60, 7, 0x2A2E38);
    s.rounded(8, 20, 304, 56, 6, 0x1A1D25);
    let lit = |x: i32, y: i32| -> u32 {
        let v = (bright as u32 * 220 / 255 + 20).min(255) as u8;
        match effect {
            0 => 0x2A2E38,                                                             // off
            1 | 2 | 15 | 16 => hsv(hue, sat, if effect == 2 { (v as u32 * (60 + (tick % 4) * 13) / 100) as u8 } else { v }),
            14 => if (x * 7 + y * 13) % 11 == 0 { hsv(10, 230, v) } else { hsv(160, 200, v / 4) },   // heatmap
            13 | 17 => if (x * 5 + y * 3 + tick as i32) % 9 == 0 { hsv(hue.wrapping_add((x * 3) as u8), sat, v) } else { hsv(hue, sat, v / 5) },
            _ => hsv(((x * 255 / 300) as u8).wrapping_add((tick * 12) as u8), sat.max(160), v),   // the cycles and rainbows
        }
    };
    let u = 13;                                                                      // one key unit, px
    // plain boxes: ~110 keys, and rounded corners cost the screen a lot to draw
    let key = |s: &mut Scene, x: i32, y: i32, w: f32| { let px = (w * u as f32) as i32 - 2; s.fill(x, y, px, 7, lit(x, y)); px + 2 };
    // function row
    let (y0, x0) = (23, 12);
    let mut x = x0; x += key(&mut s, x, y0, 1.0) + u / 2;
    for g in 0..3 { for _ in 0..4 { x += key(&mut s, x, y0, 1.0); } x += if g < 2 { u / 3 } else { 0 }; }
    // the screen and the knob over the numpad
    s.rounded(250, 21, 40, 11, 2, 0x0B0D12); s.rounded(251, 22, 38, 9, 2, mix(accent(), 0x0B0D12, 0.6));
    s.circle(302, 26, 6, 0x6B7280); s.circle(302, 26, 4, 0x9CA3AF);
    // main block, nav cluster, numpad
    let rows_w: [&[f32]; 5] = [&[1.0; 13], &[1.5, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.5],
        &[1.75, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 2.25], &[2.25, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 2.75],
        &[1.25, 1.25, 1.25, 6.25, 1.25, 1.25, 1.25, 1.25]];
    for (r, ws) in rows_w.iter().enumerate() {
        let y = 34 + r as i32 * 8;
        let mut x = x0;
        for w in ws.iter() { x += key(&mut s, x, y, *w); }
        if r == 0 { key(&mut s, x, y, 2.0); }                                        // backspace
        let nx = 12 + (15.25 * u as f32) as i32;                                     // nav cluster
        if r <= 1 { for k in 0..3 { key(&mut s, nx + k * u, y, 1.0); } }
        if r == 3 { key(&mut s, nx + u, y, 1.0); }
        if r == 4 { for k in 0..3 { key(&mut s, nx + k * u, y, 1.0); } }
        let px = 12 + (18.5 * u as f32) as i32;                                      // numpad
        for k in 0..4 { if !(r == 4 && k == 1) && !((r == 1 || r == 3) && k == 3) { key(&mut s, px + k * u, y, if r == 4 && k == 0 { 2.0 } else { 1.0 }); } }
    }
    }
    // the list: 4 rows around the selection
    let top = row.saturating_sub(1).min(rows.len().saturating_sub(4));
    for (k, (lab, val)) in rows.iter().enumerate().skip(top).take(4) {
        let y = 84 + (k - top) as i32 * 21;
        let on = k == row;
        if on { s.rounded(6, y, 308, 20, 7, mix(accent(), 0x161A24, if edit { 0.55 } else { 0.75 })); }
        s.text(16, y + 2, 170, F12, LEFT, if on { 0xFFFFFF } else { 0xB8C0CC }, lab);
        let v = if on && edit { format!("<  {val}  >") } else { val.clone() };
        s.text(150, y + 2, 156, F12, RIGHT, if on && edit { mix(accent(), 0xFFFFFF, 0.4) } else if on { 0xFFFFFF } else { 0x8A93A3 }, &v);
    }
    s
}

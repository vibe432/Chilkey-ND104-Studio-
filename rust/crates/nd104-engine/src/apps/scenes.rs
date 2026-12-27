//! The app screens as drawn scenes (firmware op 27): characterful layouts and animations.
use super::{moon, money, App, Apps, KEYSTROKES};
use nd104_core::scene::{mix, Scene, CENTER, F12, F17, F21, LEFT, RIGHT};
use std::f32::consts::PI;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

#[allow(dead_code)]
const ROLL: f32 = 1.1;                      // seconds a roll or flip animates

/// How long each dice mode animates: d6, d20, coin, 8-ball, bottle, picker.
pub fn roll_secs(mode: usize) -> f32 { [1.1, 1.1, 1.1, 1.7, 2.8, 1.1][mode % 6] }

fn str_list(key: &str) -> Vec<String> {
    nd104_core::config::Config::load().get("apps", key).and_then(|v| v.as_array().cloned()).unwrap_or_default()
        .iter().filter_map(|x| x.as_str().map(|s| s.trim().to_string())).filter(|s| !s.is_empty()).collect()
}
/// The picker's choices (Studio: Dice → Picker choices).
pub fn pick_names() -> Vec<String> {
    let l = str_list("pick_list");
    if l.is_empty() { ["Pizza", "Tacos", "Sushi", "Burgers"].iter().map(|x| x.to_string()).collect() } else { l }   // Studio's starter list
}
/// Who's playing spin the bottle (Studio: Dice → Spin the bottle players), at most 8 round the circle.
pub fn bottle_names() -> Vec<String> { str_list("bottle_names").into_iter().take(8).collect() }

/// The 8-ball's answers: yours from Studio, or the built-in ones.
pub fn eight_answers() -> Vec<String> {
    let l: Vec<String> = str_list("eight_ball").into_iter().map(|x| x.chars().take(24).collect()).collect();
    if l.is_empty() { EIGHT_BALL.iter().map(|x| x.to_string()).collect() } else { l }
}

pub const DICE_KEYS: [&str; 6] = ["d6", "d20", "coin", "8ball", "bottle", "picker"];
/// The modes ticked in Studio (all of them if none were chosen).
pub fn dice_modes() -> Vec<usize> {
    let on = str_list("dice_modes");
    let m: Vec<usize> = (0..6).filter(|i| on.iter().any(|k| k == DICE_KEYS[*i])).collect();
    if m.is_empty() { (0..6).collect() } else { m }
}
/// The ticked mode after `cur` (or the first ticked one if `cur` was turned off).
pub fn next_dice_mode(cur: usize) -> usize {
    let m = dice_modes();
    m.iter().copied().find(|i| *i > cur % 6).unwrap_or(m[0])
}
/// `cur` if it is still ticked, else the first ticked mode.
pub fn valid_dice_mode(cur: usize) -> usize { let m = dice_modes(); if m.contains(&(cur % 6)) { cur % 6 } else { m[0] } }

pub const EIGHT_BALL: [&str; 20] = ["Absolutely", "Without a doubt", "Count on it", "Looking good", "Yes!", "The stars say yes",
    "Most likely", "Go for it", "Probably", "Ask again later", "Hmm... unclear", "Can't say right now", "Focus and ask again",
    "Maybe tomorrow", "Not likely", "Doubtful", "No way", "Don't bet on it", "The stars say no", "Nope"];

fn header(s: &mut Scene, title: &str, _own: u32, right: &str) {
    s.circle(14, 11, 4, crate::pagescenes::accent());   // the master accent (keyboard Settings / Studio); the screen keeps its own colours
    s.text(24, 3, 160, F12, LEFT, 0xFFFFFF, title);
    if !right.is_empty() { s.text(170, 3, 142, F12, RIGHT, 0xB8C0CC, right); }
}
fn footer(s: &mut Scene, hint: &str) {
    if !hint.is_empty() { s.text(0, 155, 320, F12, CENTER, 0x8A93A3, hint); }
}

impl Apps {
    /// Is something moving (the engine then sends frames quickly)?
    /// This app is drawn as a scene (everything but the visualizer).
    pub fn has_scene(&self) -> bool { !matches!(self.app(), Some(App::Visualizer) | None) }

    pub fn animating(&self) -> bool { self.roll_at.is_some_and(|t| t.elapsed().as_secs_f32() < roll_secs(self.dice_mode) + 0.15) }

    pub fn scene(&mut self) -> Option<Scene> {
        let app = self.app()?;
        let mut s = Scene::new();
        match app {
            App::Dice => self.dice_scene(&mut s),
            App::Moon => self.moon_scene(&mut s),
            App::Crypto => self.crypto_scene(&mut s),
            App::Agenda => self.agenda_scene(&mut s),
            App::Typing => self.typing_scene(&mut s),
            App::Clipboard => self.clipboard_scene(&mut s),
            App::Notify => self.notify_scene(&mut s),
            App::Visualizer => return None,
        }
        Some(s)
    }

    // ------------------------------------------------------------------ dice, d20, coin, 8-ball, bottle, picker (dark)
    fn dice_scene(&mut self, s: &mut Scene) {
        let acc = crate::pagescenes::accent();   // the master accent (Settings / Studio)
        let modes = ["D6", "D20", "COIN FLIP", "8-BALL", "SPIN THE BOTTLE", "PICKER"];
        self.dice_mode = valid_dice_mode(self.dice_mode);     // a mode switched off in Studio jumps to a ticked one
        let mode = self.dice_mode % 6;
        s.gradient(0, 0, 320, 172, 0x17142A, 0x09080F);
        s.ellipse(160, 92, 112, 66, 0x14112A);                                     // soft spotlight
        s.ellipse(160, 92, 86, 54, 0x18142F);
        s.ellipse(160, 92, 60, 40, 0x1B1735);
        s.tint(0, 0, 320, 18, 0x000000, 110);
        header(s, modes[mode], acc, "");
        let dur = roll_secs(mode);
        let t = self.roll_at.map(|t| t.elapsed().as_secs_f32()).unwrap_or(99.0);
        let rolling = t < dur;
        let p = (t / dur).min(1.0);
        let bounce = if rolling { ((p * PI * 3.0).sin().abs() * 26.0 * (1.0 - p)) as i32 } else { 0 };
        let mut rng = rand::thread_rng();
        use rand::Rng;
        let shadow = 0x100D1E;
        match mode {
            0 => {
                let fresh = self.dice_result == "?";
                let face: u32 = if rolling { rng.gen_range(1..=6) } else { self.dice_result.parse().unwrap_or(6) };
                let size = if rolling { 58 + ((p * 40.0).sin() * 7.0) as i32 } else { 64 };
                let (cx, cy) = (160 + if rolling { ((p * 31.0).sin() * 34.0 * (1.0 - p)) as i32 } else { 0 }, 80 - bounce);
                s.ellipse(cx, 132, size / 2 - bounce / 4, 6, shadow);
                let (x, y) = (cx - size / 2, cy - size / 2);
                s.rounded(x + 3, y + 4, size, size, 12, 0x05040A);
                s.rounded(x, y, size, size, 12, 0xD9D4E8);
                s.rounded(x + 3, y + 3, size - 6, size - 8, 10, 0xF7F5FC);
                let r = size / 10 + 1;
                let at = |a: i32| a * size / 64;
                let pips: &[(i32, i32)] = match face { 1 => &[(32, 32)], 2 => &[(18, 18), (46, 46)], 3 => &[(18, 18), (32, 32), (46, 46)],
                    4 => &[(18, 18), (46, 18), (18, 46), (46, 46)], 5 => &[(18, 18), (46, 18), (32, 32), (18, 46), (46, 46)],
                    6 => &[(18, 16), (46, 16), (18, 32), (46, 32), (18, 48), (46, 48)], _ => &[] };
                for (px, py) in pips { s.circle(x + at(*px), y + at(*py), r, if face == 1 { 0xE5484D } else { 0x221F2E }); }
                if !rolling { s.text(0, 128, 320, F17, CENTER, 0xFFFFFF, &if fresh { "Turn the knob to roll!".to_string() } else { format!("You rolled {face}") }); }
            }
            1 => {
                let n: u32 = if rolling { rng.gen_range(1..=20) } else { self.dice_result.parse().unwrap_or(0) };
                let (cx, cy, r) = (160, 78 - bounce, 40);
                let wob = if rolling { (p * 40.0).sin() * 0.5 * (1.0 - p) } else { 0.0 };
                let pt = |k: i32, rad: f32| { let a = wob + k as f32 * PI / 3.0 - PI / 2.0; (cx + (a.cos() * rad) as i32, cy + (a.sin() * rad) as i32) };
                s.ellipse(160, 132, 34 - bounce / 4, 6, shadow);
                for k in 0..6 { s.triangle([(cx, cy), pt(k, r as f32), pt(k + 1, r as f32)], if k % 2 == 0 { 0x6D3FD1 } else { 0x5A2FB8 }); }
                s.triangle([pt(0, 24.0), pt(2, 24.0), pt(4, 24.0)], 0x8B5CF6);
                s.triangle([pt(0, 14.0), pt(2, 14.0), pt(4, 14.0)], 0x9F77FA);
                let label = if n > 0 { n.to_string() } else { "20".into() };
                s.text(cx - 30, cy - 13, 60, F21, CENTER, 0xFFFFFF, &label);
                if !rolling { s.text(0, 128, 320, F17, CENTER, if n == 20 { 0xF5C542 } else { 0xFFFFFF },
                    &if n == 0 { "Turn the knob to roll!".to_string() } else if n == 20 { "Natural 20!".into() } else if n == 1 { "Critical miss...".into() } else { format!("You rolled {n}") }); }
            }
            2 => {
                let heads = self.dice_result != "Tails";
                let spin = if rolling { p * 7.0 * PI } else if heads { 0.0 } else { PI };
                let w = (spin.cos() * 34.0).abs().max(3.0) as i32;
                let front = spin.cos() >= 0.0;
                let (cx, cy) = (160, 80 - if rolling { ((p * PI).sin() * 22.0) as i32 } else { 0 });
                s.ellipse(160, 132, 30 - (cy - 80).abs() / 3, 6, shadow);
                s.ellipse(cx, cy + 3, w, 34, 0x8A6A16);
                s.ellipse(cx, cy, w, 34, if front { 0xF5C542 } else { 0xD9DDE3 });
                if w > 14 {
                    s.ellipse(cx, cy, w * 4 / 5, 27, if front { 0xE0A82E } else { 0xB9BFC8 });
                    s.text(cx - 30, cy - 13, 60, F21, CENTER, if front { 0x7A5410 } else { 0x5A6270 }, if front { "H" } else { "T" });
                    s.ellipse(cx - w / 3, cy - 18, (w / 6).max(2), 5, 0xFFF4C2);
                }
                if !rolling { s.text(0, 128, 320, F17, CENTER, 0xFFFFFF, if self.dice_result == "?" { "Turn the knob to flip!" } else if heads { "HEADS" } else { "TAILS" }); }
            }
            3 => {
                // the 8-ball: a real shake, the window clouds over, then the answer floats up inside it
                let shaking = rolling && p < 0.65;
                let fade = 1.0 - p / 0.65;
                let shake = if shaking { ((t * 38.0).sin() * 15.0 * fade) as i32 } else { 0 };
                let lift = if shaking { ((t * 27.0).cos().abs() * 6.0 * fade) as i32 } else { 0 };
                let (cx, cy, r) = (160 + shake, 82 - lift, 52);
                s.ellipse(160, 140, 44 - lift, 6, shadow);
                s.circle(cx, cy, r + 2, 0x2C2840);                                     // rim light
                s.circle(cx, cy, r, 0x0C0B12);
                s.ellipse(cx - 18, cy - 26, 18, 9, 0x1B1A26);                          // soft gloss
                s.ellipse(cx - 20, cy - 29, 8, 3, 0x34324A);
                let fresh = self.dice_result == "?";
                if fresh && !rolling {
                    s.circle(cx, cy, 24, 0xF3F1F8);
                    s.text(cx - 24, cy - 14, 48, F21, CENTER, 0x0B0A10, "8");
                    s.text(0, 140, 320, F12, CENTER, mix(acc, 0xFFFFFF, 0.45), "Ask a question, then turn the knob");
                } else {
                    s.circle(cx, cy, 33, 0x1E1C33);                                    // the window
                    s.circle(cx, cy, 31, 0x081032);
                    if shaking {                                                        // murky swirl while shaking
                        for k in 0..6 { let a = t * 8.0 + k as f32 * 1.047; s.circle(cx + (a.cos() * 15.0) as i32, cy + (a.sin() * 15.0) as i32, 5, 0x142573); }
                    } else {
                        let grow = if rolling { ((p - 0.65) / 0.35).clamp(0.15, 1.0) } else { 1.0 };
                        let tr = 27.0 * grow;
                        s.triangle([(cx - tr as i32, cy - (tr * 0.6) as i32), (cx + tr as i32, cy - (tr * 0.6) as i32), (cx, cy + (tr * 0.95) as i32)], 0x1F3BB8);
                        if !rolling {                                                   // the answer, in two short lines, inside the window
                            let words: Vec<&str> = self.dice_result.split_whitespace().collect();
                            let mut lines = vec![String::new()];
                            for w in words {
                                let n = lines.len();
                                let cur_len = lines[n - 1].len();
                                if cur_len > 0 && cur_len + 1 + w.len() > 10 && n < 3 { lines.push(w.to_string()); }
                                else { let cur = &mut lines[n - 1]; if !cur.is_empty() { cur.push(' '); } cur.push_str(w); }
                            }
                            let y0 = cy - 7 * lines.len() as i32 - 1;
                            for (k, l) in lines.iter().enumerate() { s.text(cx - 34, y0 + k as i32 * 14, 68, F12, CENTER, 0xFFFFFF, l); }
                        }
                    }
                }
            }
            4 => {
                // spin the bottle: fast spin that slows down and points at someone
                let names = bottle_names();
                let n = if names.is_empty() { 12 } else { names.len() };
                let target = self.dice_result.parse::<usize>().ok().filter(|i| *i < n);
                let base = |i: usize| -PI / 2.0 + i as f32 * 2.0 * PI / n as f32;          // where name i sits (12 o'clock first)
                let rest = target.map(base).unwrap_or(-PI / 2.0);
                let ang = if rolling { rest - (1.0 - p).powi(3) * 5.0 * 2.0 * PI } else { rest };
                let (cx, cy) = (160, 92);
                if !names.is_empty() {
                    for (i, nm) in names.iter().enumerate() {
                        let a = base(i);
                        let (x, y) = (cx + (a.cos() * 118.0) as i32, cy + (a.sin() * 54.0) as i32);
                        let hit = !rolling && target == Some(i);
                        s.rounded(x - 40, y - 9, 80, 18, 9, if hit { acc } else { mix(acc, 0x0B0A10, 0.82) });
                        s.text(x - 40, y - 8, 80, F12, CENTER, if hit { 0x0B0A10 } else { mix(acc, 0xFFFFFF, 0.45) }, nm);
                    }
                } else {
                    for k in 0..12 {
                        let a = base(k);
                        let hit = !rolling && target == Some(k);
                        s.circle(cx + (a.cos() * 118.0) as i32, cy + (a.sin() * 54.0) as i32, if hit { 6 } else { 3 }, if hit { acc } else { mix(acc, 0x0B0A10, 0.7) });
                    }
                }
                s.ellipse(cx, cy + 4, 46, 8, shadow);
                let (ex, ey) = (ang.cos() * 118.0, ang.sin() * 54.0);                       // aim at the oval the names sit on
                let len = (ex * ex + ey * ey).sqrt().max(1.0);
                let (dx, dy) = (ex / len, ey / len);
                let at = |d: f32| (cx + (dx * d) as i32, cy + (dy * d) as i32);
                let (b0, b1, n0, n1) = (at(-26.0), at(16.0), at(16.0), at(40.0));
                s.line(b0.0, b0.1, b1.0, b1.1, 18, 0x1F6B45);                                 // body
                s.line(b0.0, b0.1, b1.0, b1.1, 12, 0x2E8B57);
                s.line(n0.0, n0.1, n1.0, n1.1, 7, 0x2E8B57);                                  // neck
                let hl = (at(-20.0), at(12.0));
                s.line(hl.0 .0 + (dy * -3.0) as i32, hl.0 .1 - (dx * -3.0) as i32, hl.1 .0 + (dy * -3.0) as i32, hl.1 .1 - (dx * -3.0) as i32, 2, 0x8FE3B5);
                let cap = at(43.0);
                s.circle(cap.0, cap.1, 4, 0xC9A227);
                if !rolling {
                    let msg = match (target, names.is_empty()) {
                        (Some(i), false) => format!("It's {}!", names[i]),
                        _ if self.dice_result == "?" => "Turn the knob to spin".to_string(),
                        _ => "Add names in Studio to spin for real".to_string(),
                    };
                    s.text(0, 155, 320, F12, CENTER, 0xFFFFFF, &msg);
                }
                return;                                                                  // the result line uses the footer row
            }
            _ => {
                let list = pick_names();
                let shown: String = if rolling && !list.is_empty() { list[rng.gen_range(0..list.len())].clone() } else { self.dice_result.clone() };
                for k in [-1i32, 1] {
                    let other = if list.is_empty() { String::new() } else { list[rng.gen_range(0..list.len())].clone() };
                    s.rounded(40, 72 + k * 34 - 12, 240, 24, 8, 0x1E1932);
                    if rolling { s.text(40, 72 + k * 34 - 9, 240, F12, CENTER, 0x6E6496, &other); }
                }
                s.card(30, 52, 260, 40, 12, 0x2A2342);
                s.rounded(30, 52, 8, 40, 4, acc);
                s.text(42, 59, 240, F21, CENTER, 0xFFFFFF, if shown == "?" { "Turn to pick" } else { &shown });
            }
        }
        let verb = ["roll", "roll", "flip", "shake", "spin", "pick"][mode];
        let nx = next_dice_mode(mode);
        footer(s, &if nx == mode { format!("Turn the knob to {verb}") } else {
            format!("Turn: {verb}   Press: {}", ["D6", "D20", "COIN", "8-BALL", "BOTTLE", "PICKER"][nx]) });
    }

    // ------------------------------------------------------------------ moon
    fn moon_scene(&mut self, s: &mut Scene) {
        let day = chrono::Utc::now() + chrono::Duration::days(self.moon_offset);
        let m = moon(day);
        s.gradient(0, 0, 320, 172, 0x0A0F2A, 0x1C2556);
        s.stars(7, 70, 0xE8ECFF);
        s.stars(23, 30, 0x8E9BD8);
        header(s, "MOON", 0xF2EBD3, &if self.moon_offset == 0 { "Tonight".to_string() } else { day.with_timezone(&chrono::Local).format("%a %b %-d").to_string() });
        let (cx, cy, r) = (82, 92, 52);
        let (lit, dark) = (0xF1EAD2, 0x272C45);
        s.circle(cx, cy, r + 9, 0x1E2758);                                            // glow
        s.circle(cx, cy, r + 4, 0x2A3570);
        s.circle(cx, cy, r, lit);
        for (dx, dy, cr) in [(-18, -14, 9), (12, -24, 6), (16, 10, 11), (-8, 22, 7), (-28, 6, 5), (28, -6, 4), (2, -2, 5)] {
            s.circle(cx + dx, cy + dy, cr, 0xD9D0B4);
            s.circle(cx + dx + 1, cy + dy + 1, cr - 2, 0xE4DCC2);
        }
        let waxing = m.phase < 0.5;
        s.half(cx, cy, r, !waxing, dark);                                                // the side facing away from the sun
        let tw = ((2.0 * std::f64::consts::PI * m.phase).cos().abs() * r as f64) as i32;
        if m.illum < 0.5 { s.ellipse(cx, cy, tw, r, dark); } else { s.ellipse(cx, cy, tw, r, lit); }
        if m.illum >= 0.5 {                                                                // re-draw craters on the lit bulge
            for (dx, dy, cr) in [(-18, -14, 9), (16, 10, 11), (-8, 22, 7), (2, -2, 5)] {
                if (dx as i32).abs() < tw { s.circle(cx + dx, cy + dy, cr, 0xD9D0B4); s.circle(cx + dx + 1, cy + dy + 1, cr - 2, 0xE4DCC2); }
            }
        }
        s.text(150, 34, 166, F21, LEFT, 0xFFFFFF, m.name);
        s.rounded(150, 66, 160, 8, 4, 0x2A3366);
        s.rounded(150, 66, (160.0 * m.illum).max(8.0) as i32, 8, 4, 0xF1EAD2);
        s.text(150, 78, 166, F12, LEFT, 0xC9D1F5, &format!("{:.0}% illuminated", m.illum * 100.0));
        s.text(150, 100, 166, F17, LEFT, 0xFFD98A, &format!("Moon in {}", m.sign));
        s.text(150, 126, 166, F12, LEFT, 0xAFB8E0, &format!("Next full moon: {}", m.next_full));
        footer(s, if self.focus { "Turn: other days   Press: tonight" } else { "" });
    }

    // ------------------------------------------------------------------ crypto
    fn crypto_scene(&mut self, s: &mut Scene) {
        self.refresh_crypto();
        let rows = self.crypto.lock().0.clone();
        let hist = self.crypto_hist.lock().clone();
        s.gradient(0, 0, 320, 172, 0x10141F, 0x0A0D14);
        header(s, "CRYPTO", 0xF7931A, "24h");
        if rows.is_empty() { s.text(0, 76, 320, F17, CENTER, 0x8A93A3, "Loading prices..."); return; }
        let pick = self.row.min(rows.len() - 1);
        let (sym, price, ch) = rows[pick].clone();
        let up = ch >= 0.0;
        let col = if up { 0x22C55E } else { 0xEF4444 };
        let badge = |sym: &str| match sym { "BTC" => 0xF7931A, "ETH" => 0x627EEA, "SOL" => 0x9945FF, "DOGE" => 0xC2A633, "ADA" => 0x0033AD, "XRP" => 0x23292F, _ => 0x3B82F6 };
        s.card(8, 22, 192, 128, 12, 0x1A2030);
        s.circle(28, 42, 12, badge(&sym));
        s.circle(28, 42, 6, mix(badge(&sym), 0xFFFFFF, 0.45));
        s.text(46, 34, 100, F12, LEFT, 0xE5E7EB, &sym);
        s.text(16, 58, 180, F21, LEFT, 0xFFFFFF, &money(price));
        s.rounded(128, 33, 64, 18, 9, mix(col, 0x1A2030, 0.65));
        s.text(128, 34, 64, F12, CENTER, col, &format!("{}{:.1}%", if up { "+" } else { "" }, ch));
        // sparkline
        let h = hist.get(&sym).cloned().unwrap_or_default();
        let (gx, gy, gw, gh) = (16, 92, 176, 50);
        s.fill(gx, gy + gh, gw, 1, 0x2A3142);
        if h.len() >= 2 {
            let (lo, hi) = h.iter().fold((f64::MAX, f64::MIN), |a, v| (a.0.min(*v), a.1.max(*v)));
            let span = (hi - lo).max(hi.abs() * 0.0005).max(1e-9);
            let pts: Vec<(i32, i32)> = h.iter().enumerate().map(|(i, v)| (gx + (i as i32 * gw / (h.len() as i32 - 1)), gy + gh - ((v - lo) / span * gh as f64) as i32)).collect();
            for w in pts.windows(2) { s.line(w[0].0, w[0].1, w[1].0, w[1].1, 2, col); }
            let last = pts[pts.len() - 1];
            s.circle(last.0, last.1, 3, 0xFFFFFF);
        } else {
            // until there's history: a gentle line in the trend's direction
            s.line(gx, gy + if up { 40 } else { 10 }, gx + gw, gy + if up { 10 } else { 40 }, 2, col);
        }
        // other coins
        let others: Vec<_> = rows.iter().enumerate().filter(|(i, _)| *i != pick).take(4).collect();
        for (k, (_, (sy, p, c))) in others.iter().enumerate() {
            let y = 24 + k as i32 * 32;
            s.rounded(208, y, 104, 28, 8, 0x161B28);
            s.circle(222, y + 14, 8, badge(sy));
            s.text(234, y + 1, 74, F12, LEFT, 0xE5E7EB, &format!("{sy} {}", money(*p)));
            s.text(234, y + 13, 74, F12, LEFT, if *c >= 0.0 { 0x22C55E } else { 0xEF4444 }, &format!("{}{:.1}%", if *c >= 0.0 { "+" } else { "" }, c));
        }
        footer(s, if self.focus { "Turn: switch coin   Press: refresh" } else { "" });
    }

    // ------------------------------------------------------------------ agenda
    fn agenda_scene(&mut self, s: &mut Scene) {
        let acc = crate::pagescenes::accent();   // the master accent (Settings / Studio)
        self.refresh_agenda();
        let ev = self.agenda.lock().0.clone();
        let now = chrono::Local::now();
        s.gradient(0, 0, 320, 172, 0x141826, 0x0C0F18);
        // calendar page
        s.card(10, 26, 72, 80, 10, 0xFFFFFF);
        s.rounded(10, 26, 72, 22, 10, acc);
        s.fill(10, 38, 72, 10, acc);
        s.text(10, 28, 72, F12, CENTER, 0xFFFFFF, &now.format("%b").to_string().to_uppercase());
        s.text(10, 52, 72, F21, CENTER, 0x1F2937, &now.format("%-d").to_string());
        s.text(10, 82, 72, F12, CENTER, 0x6B7280, &now.format("%A").to_string());
        header(s, "AGENDA", acc, "");
        if ev.is_empty() {
            let (big, small) = if nd104_core::config::Config::load().str("apps", "ics_url", "").is_empty() {
                ("No calendar yet", "Add a calendar link in Studio")
            } else { ("Nothing coming up", "Enjoy the free time!") };
            s.text(92, 50, 220, F17, LEFT, 0xFFFFFF, big);
            s.text(92, 74, 220, F12, LEFT, 0x8A93A3, small);
            return;
        }
        let colours = [0x3B82F6, 0x22C55E, 0xF59E0B, 0xA855F7, 0xEC4899];
        s.fill(100, 28, 2, 124, 0x2A3142);
        let start = self.row.min(ev.len().saturating_sub(4));
        for (k, (when, title)) in ev.iter().skip(start).take(4).enumerate() {
            let y = 26 + k as i32 * 32;
            let c = colours[(start + k) % colours.len()];
            s.circle(101, y + 13, 5, c);
            s.rounded(112, y, 200, 28, 8, mix(c, 0x141826, 0.78));
            s.rounded(112, y, 5, 28, 3, c);
            s.text(122, y + 1, 186, F12, LEFT, 0xFFFFFF, title);
            s.text(122, y + 13, 186, F12, LEFT, mix(c, 0xFFFFFF, 0.4), when);
        }
        footer(s, if self.focus { "Turn: scroll   Press: refresh" } else { "" });
    }

    // ------------------------------------------------------------------ typing
    fn typing_scene(&mut self, s: &mut Scene) {
        let acc = crate::pagescenes::accent();   // the master accent (Settings / Studio)
        let n = KEYSTROKES.load(Ordering::Relaxed);
        let today = n.saturating_sub(self.keys_day.1);
        let w = self.wpm();
        if w > self.keys_day.2 { self.keys_day.2 = w; }
        s.gradient(0, 0, 320, 172, 0x1A1030, 0x0B0818);
        header(s, "TYPING", acc, "never what you type");
        // speedometer: 0..150 WPM over a 3/4 circle
        let (cx, cy, r) = (86, 98, 60);
        s.arc(cx, cy, r, 10, 160, 96, 0x2B2140);
        let frac = (w as f32 / 150.0).min(1.0);
        let a1 = (160.0 + frac * 192.0) as u32 % 256;
        let col = if w < 40 { 0x22D3EE } else if w < 80 { acc } else { 0xF43F5E };
        if w > 0 { s.arc(cx, cy, r, 10, 160, a1 as u8, col); }
        for k in 0..=6 {                                                       // ticks
            let a = (160.0 + k as f32 * 32.0) / 256.0 * 2.0 * PI;
            let (sx, sy) = (a.sin(), -a.cos());
            s.line(cx + (sx * (r - 16) as f32) as i32, cy + (sy * (r - 16) as f32) as i32, cx + (sx * (r - 22) as f32) as i32, cy + (sy * (r - 22) as f32) as i32, 2, 0x6B5B8A);
        }
        let na = (160.0 + frac * 192.0) / 256.0 * 2.0 * PI;
        s.line(cx, cy, cx + (na.sin() * (r - 14) as f32) as i32, cy - (na.cos() * (r - 14) as f32) as i32, 3, 0xFFFFFF);
        s.circle(cx, cy, 7, 0xFFFFFF);
        s.circle(cx, cy, 4, col);
        s.text(cx - 40, cy + 16, 80, F21, CENTER, 0xFFFFFF, &w.to_string());
        s.text(cx - 40, cy + 42, 80, F12, CENTER, 0xB9A8D8, "WPM");
        // stats chips
        for (k, (label, value)) in [("KEYS TODAY", today.to_string()), ("BEST TODAY", format!("{} WPM", self.keys_day.2))].iter().enumerate() {
            let y = 26 + k as i32 * 36;
            s.rounded(170, y, 140, 32, 10, 0x24183A);
            s.text(180, y + 1, 120, F12, LEFT, 0x9C8BC0, label);
            s.text(180, y + 14, 120, F12, LEFT, 0xFFFFFF, value);
        }
        // last 12 minutes
        let mins: Vec<u64> = self.key_minutes.iter().copied().collect();
        let top = mins.iter().copied().max().unwrap_or(1).max(1);
        for (i, v) in mins.iter().rev().take(12).collect::<Vec<_>>().into_iter().rev().enumerate() {
            let h = (*v as i32 * 36 / top as i32).max(2);
            s.rounded(172 + i as i32 * 11, 140 - h, 8, h, 2, mix(mix(acc, 0xFFFFFF, 0.35), acc, i as f32 / 11.0));
        }
        s.fill(170, 141, 136, 1, 0x3A2D55);
    }

    // ------------------------------------------------------------------ clipboard
    fn clipboard_scene(&mut self, s: &mut Scene) {
        let acc = crate::pagescenes::accent();   // the master accent (Settings / Studio)
        s.gradient(0, 0, 320, 172, 0x1F2933, 0x111820);
        header(s, "CLIPBOARD", acc, &format!("{} saved", self.clips.len()));
        let mut rows = vec!["+ Save what's copied now".to_string()];
        rows.extend(self.clips.iter().map(|c| c.replace('\n', " ").chars().take(34).collect::<String>()));
        self.row = self.row.min(rows.len() - 1);
        let top = self.row.saturating_sub(1).min(rows.len().saturating_sub(4));
        for (k, text) in rows.iter().enumerate().skip(top).take(4) {
            let i = (k - top) as i32;
            let sel = k == self.row;
            let (x, y) = (if sel { 14 } else { 24 }, 24 + i * 32);
            s.card(x, y, 292 - (x - 14), 28, 6, if sel { 0xFFFFFF } else { 0xE8EDF2 });
            s.rounded(x, y, 5, 28, 3, if sel { acc } else if k == 0 { mix(acc, 0xFFFFFF, 0.4) } else { 0xB6C2CF });
            s.text(x + 12, y + 6, 270, F12, LEFT, if sel { 0x0F172A } else { 0x475569 }, text);
        }
        footer(s, if self.focus { "Turn: pick   Press: copy / save" } else { "" });
    }

    // ------------------------------------------------------------------ notifications
    fn notify_scene(&mut self, s: &mut Scene) {
        let n = self.notes.lock().clone();
        s.gradient(0, 0, 320, 172, 0x18181B, 0x0E0E11);
        header(s, "NOTIFICATIONS", 0xF97316, &if n.is_empty() { String::new() } else { format!("{} new", n.len()) });
        if n.is_empty() {
            s.circle(160, 80, 26, 0x27272A);
            s.text(130, 66, 60, F21, CENTER, 0x71717A, "0");
            s.text(0, 116, 320, F12, CENTER, 0x8A8A93, super::notify_support());
            return;
        }
        let colour = |app: &str| { let h = app.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
                                   [0xF97316, 0x3B82F6, 0x22C55E, 0xA855F7, 0xEC4899, 0x14B8A6][h as usize % 6] };
        let start = self.row.min(n.len().saturating_sub(3));
        for (k, (time, app, text)) in n.iter().skip(start).take(3).enumerate() {
            let y = 24 + k as i32 * 43;
            let c = colour(app);
            s.card(10, y, 300, 39, 10, 0x232328);
            s.circle(30, y + 19, 12, c);
            s.text(18, y + 11, 24, F12, CENTER, 0xFFFFFF, &app.chars().next().unwrap_or('?').to_uppercase().to_string());
            s.text(50, y + 3, 254, F12, LEFT, c, &format!("{app}  -  {time}"));
            s.text(50, y + 19, 254, F12, LEFT, 0xE4E4E7, text);
        }
        if n.len() > 3 { footer(s, if self.focus { "Turn: scroll   Press: back to newest" } else { "" }); }
    }
}

/// Called every minute or so: keystrokes in the last minute, for the typing chart.
pub fn minute_bucket(apps: &mut Apps) {
    let n = KEYSTROKES.load(Ordering::Relaxed);
    if apps.key_minute_mark.map(|(t, _)| t.elapsed() >= Duration::from_secs(60)).unwrap_or(true) {
        if let Some((_, start)) = apps.key_minute_mark { apps.key_minutes.push_back(n.saturating_sub(start)); }
        while apps.key_minutes.len() > 12 { apps.key_minutes.pop_front(); }
        apps.key_minute_mark = Some((Instant::now(), n));
    }
}

/// Sample data for previews (nd104 scene-preview).
pub fn demo(app: usize, step: u32) -> Option<Scene> {
    let mut a = Apps::new();
    a.set_app(app);
    *a.crypto.lock() = (vec![("BTC".into(), 98342.0, 2.4), ("ETH".into(), 3521.7, -1.2), ("SOL".into(), 187.3, 5.6), ("DOGE".into(), 0.3412, -3.1)], Some(Instant::now()));
    {
        let mut h = a.crypto_hist.lock();
        h.insert("BTC".into(), (0..30).map(|i| 96000.0 + (i as f64 * 0.5).sin() * 900.0 + i as f64 * 70.0).collect());
    }
    *a.agenda.lock() = (vec![("Today 10:00".into(), "Team standup".into()), ("Today 13:30".into(), "Dentist".into()),
                            ("Tue 18:00".into(), "Gym with Sam".into()), ("Wed 09:00".into(), "Project review".into())], Some(Instant::now()));
    *a.notes.lock() = vec![("14:02".to_string(), "Discord".to_string(), "Sam: the keyboard looks sick!".to_string()),
                          ("13:47".into(), "Spotify".into(), "New release from Calibre".into()),
                          ("12:10".into(), "Mail".into(), "Your order has shipped".into())].into();
    a.clips = vec!["https://github.com/".into(), "Meeting notes: ship the fish tank".into(), "ND104 Studio".into()];
    a.keys_day = (String::new(), 0, 87);
    a.key_minutes = vec![120, 300, 260, 410, 380, 90, 0, 220, 350, 400, 310, 280].into();
    match app {
        5 => {                                           // dice: step = mode*10 + frame (frame 9 = landed)
            a.dice_mode = (step / 10) as usize % 6;
            a.dice_result = match a.dice_mode { 0 => "5".into(), 1 => "20".into(), 2 => "Heads".into(), 3 => "The stars say yes".into(), 4 => "2".into(), _ => "Pizza".into() };
            let frame = step % 10;
            a.roll_at = Some(Instant::now() - Duration::from_secs_f32(if frame >= 9 { 9.0 } else { frame as f32 * roll_secs(a.dice_mode) / 9.0 }));
        }
        0 => a.moon_offset = step as i64,
        _ => {}
    }
    a.scene()
}

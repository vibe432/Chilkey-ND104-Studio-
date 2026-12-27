//! Mega-test: visit every screen on the REAL keyboard and measure how it behaves.
//! For each screen: ask the engine to switch (remote goto), then ping the screen every ~20 ms for WAIT ms.
//!   switch  = ms until the screen reports the new page
//!   freeze  = longest gap between two answered pings (the GUI thread was busy that long)
//!   lost    = pings that got no answer
//! Then reads the screen's own timers (0x50 scene draw, 0x51 rows, 0x52 compose; ms), free graphics memory and the
//! start counter (a restart during the run = a crash).
//! usage: pagetimes [screen ...]   (default: every screen)   env WAIT=ms (default 5000), ROUNDS=n (default 1)
use nd104_core::{device::Device, protocol as p};
use std::time::{Duration, Instant};

const ALL: [(&str, u8); 23] = [("clock", 0xE0), ("nowplaying", 0xE1), ("system", 0xE2), ("pomodoro", 0xE3), ("wifi", 0xE4), ("notes", 0xE5),
    ("drives", 0xE6), ("pet", 0xE7), ("settings", 0xE8), ("tank", 0xEC), ("radar", 0xED), ("dvd", 0xEE), ("weather", 0xE0), ("image", 0xE0),
    ("app_moon", 0xEA), ("app_crypto", 0xEA), ("app_agenda", 0xEA), ("app_typing", 0xEA), ("app_clipboard", 0xEA), ("app_dice", 0xEA),
    ("app_visualizer", 0xEA), ("app_notify", 0xEA), ("gif", 0xE0)];

fn word(scr: &Device, base: u8) -> u32 { (0..4u8).map(|i| p::query(scr, base + i).ok().flatten().unwrap_or(0) as u32).enumerate().fold(0, |a, (i, b)| a | b << (8 * i)) }

fn main() {
    let wait: u64 = std::env::var("WAIT").ok().and_then(|v| v.parse().ok()).unwrap_or(5000);
    let rounds: u32 = std::env::var("ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    let scr = Device::screen().or_else(|_| Device::keyboard()).expect("screen not found");
    let pick: Vec<String> = std::env::args().skip(1).collect();
    let list: Vec<(&str, u8)> = ALL.iter().copied().filter(|(n, _)| pick.is_empty() || pick.iter().any(|x| x == n)).collect();
    let starts0 = word(&scr, 0x84);
    let _ = p::query(&scr, 0x80 + 29);                       // reset the longest-stretch recorder
    println!("starts at begin: {starts0}   wait {wait} ms per screen, {rounds} round(s)");
    println!("{:<15} {:>7} {:>7} {:>5} {:>6} {:>6} {:>6} {:>6}  {}", "screen", "switch", "ping", "lost", "draw", "rows", "comp", "heapKB", "GUI-stall ms (step)");
    let mut worst: Vec<(String, u128)> = vec![];
    for r in 0..rounds {
        for (name, page) in &list {
            for q in 0x50..0x53u8 { let _ = p::query(&scr, q); }    // clear the screen's timers
            let _ = p::query(&scr, 0x80 + 29);                       // clear the longest GUI-thread stretch
            let t0 = Instant::now();
            let reply = nd104_core::remote::send(&format!("goto {name}")).unwrap_or_else(|e| format!("err {e}"));
            if !reply.starts_with("ok") { println!("{name:<15} {reply}"); continue; }
            let (mut switch, mut last, mut freeze, mut lost) = (None, Instant::now(), 0u128, 0u32);
            while t0.elapsed() < Duration::from_millis(wait) {
                match p::current_page(&scr) {
                    Ok(Some(pg)) => {
                        let now = Instant::now();
                        freeze = freeze.max(now.duration_since(last).as_millis());
                        last = now;
                        if switch.is_none() && pg == *page { switch = Some(t0.elapsed().as_millis()); }
                    }
                    _ => lost += 1,
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            let t = |q| p::query(&scr, q).ok().flatten().map(|v| v as u32 * 4).unwrap_or(0);
            let (draw, rows, comp) = (t(0x50), t(0x51), t(0x52));
            let gui = word(&scr, 0x80 + 16); let gstep = (word(&scr, 0x80 + 28) >> 8) & 0xFF;
            let heap = p::query(&scr, 0x40).ok().flatten().filter(|v| *v < 0xFA).map(|v| v as u32 * 4).unwrap_or(0);
            let note = format!("{gui} ({gstep}){}", if switch.is_none() { " NEVER SWITCHED" } else if gui > 1000 { " SLOW" } else { "" });
            println!("{:<15} {:>7} {:>7} {:>5} {:>6} {:>6} {:>6} {:>6}  {}", name, switch.map(|s| s.to_string()).unwrap_or("-".into()), freeze, lost, draw, rows, comp, heap, note);
            if r == rounds - 1 { worst.push((name.to_string(), gui as u128)); }
        }
    }
    let starts1 = word(&scr, 0x84);
    let crumb = p::query(&scr, 0x80 + 16).ok().flatten();
    println!("starts at end: {starts1} ({})", if starts1 == starts0 { "no restarts".to_string() } else { format!("RESTARTED {} time(s)", starts1.wrapping_sub(starts0)) });
    println!("crash record magic {:#010x}, longest GUI stretch byte {:?}", word(&scr, 0xC8), crumb);
    worst.sort_by(|a, b| b.1.cmp(&a.1));
    println!("slowest: {:?}", &worst[..worst.len().min(5)]);
}

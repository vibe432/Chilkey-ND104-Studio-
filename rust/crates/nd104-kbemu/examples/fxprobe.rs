//! Measure every key-light effect: moves by itself?, how many hues at once, brightness spread, reaction to a key tap
//! (how many LEDs change within 150 ms of tapping G, and whether the change is near G or everywhere).
use nd104_kbemu::nd104::LED_POS;
use nd104_kbemu::session::Session;
fn hue(c: [u8; 3]) -> Option<u32> {
    let (r, g, b) = (c[0] as f32, c[1] as f32, c[2] as f32);
    let mx = r.max(g).max(b); let mn = r.min(g).min(b);
    if mx < 25.0 || mx - mn < 25.0 { return None; }
    let h = if mx == r { 60.0 * (((g - b) / (mx - mn)) % 6.0) } else if mx == g { 60.0 * ((b - r) / (mx - mn) + 2.0) } else { 60.0 * ((r - g) / (mx - mn) + 4.0) };
    Some(((h + 360.0) % 360.0 / 30.0) as u32)       // 12 hue buckets
}
fn main() {
    let mut s = Session::used(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap(), 80);
    s.boot(6000.0).unwrap(); s.run_ms(300.0);
    s.via(&[7, 3, 1, 255]); s.via(&[7, 3, 3, 127]); s.via(&[7, 3, 4, 0, 255]); s.via(&[7, 2, 2, 0]);
    let g = nd104_kbemu::nd104::LED_INDEX[3][5] as usize;     // the G key
    for fx in 0u8..51 {
        s.via(&[7, 3, 2, fx]); s.run_ms(1500.0);
        let f0 = s.m.board.led_frame().unwrap_or_default(); s.run_ms(300.0);
        let f1 = s.m.board.led_frame().unwrap_or_default();
        let lit = |f: &Vec<[u8; 3]>| f.iter().take(115).filter(|c| c.iter().any(|&v| v > 20)).count();
        let moved = f0.iter().zip(&f1).take(115).filter(|(a, b)| a.iter().zip(b.iter()).any(|(x, y)| (*x as i32 - *y as i32).abs() > 12)).count();
        let mut hues = std::collections::BTreeSet::new(); for c in f1.iter().take(115) { if let Some(h) = hue(*c) { hues.insert(h); } }
        let dark = |c: &[u8; 3]| c.iter().all(|&v| v < 20);
        let grey = f1.iter().take(115).filter(|c| !dark(c) && hue(**c).is_none()).count();
        // reaction: tap G, compare with a frame just before (subtract the effect's own motion over the same time)
        let pre = s.m.board.led_frame().unwrap_or_default();
        s.key(3, 5, true); s.run_ms(60.0); s.key(3, 5, false); s.run_ms(90.0);
        let post = s.m.board.led_frame().unwrap_or_default();
        let ch: Vec<usize> = (0..115).filter(|&i| pre[i].iter().zip(post[i].iter()).any(|(x, y)| (*x as i32 - *y as i32).abs() > 40)).collect();
        let (gx, gy) = LED_POS[g];
        let near = ch.iter().filter(|&&i| { let (x, y) = LED_POS[i]; ((x as i32 - gx as i32).abs() + (y as i32 - gy as i32).abs()) < 40 }).count();
        let gch = ch.contains(&g);
        println!("fx {fx:2}: lit {:3} moved {:3} hues {:2} grey {:3} | tap: {:3} changed, {:3} near G, G itself {}", lit(&f1), moved, hues.len(), grey, ch.len(), near, gch);
        s.run_ms(1500.0);
    }
}

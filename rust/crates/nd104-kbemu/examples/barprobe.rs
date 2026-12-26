//! Measure every light-bar effect (channel 2) on LEDs 115-129: lit, colours, motion over 3 samples, a sample row.
use nd104_kbemu::session::Session;
fn main() {
    let mut s = Session::used(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap(), 80);
    s.boot(6000.0).unwrap(); s.run_ms(300.0);
    s.via(&[7, 2, 1, 255]); s.via(&[7, 2, 3, 127]); s.via(&[7, 2, 4, 0, 255]); s.via(&[7, 3, 2, 0]);
    let sh = |c: [u8; 3]| -> char { let (r, g, b) = (c[0], c[1], c[2]); if r.max(g).max(b) < 20 { '.' } else if r > 2 * g.max(b) / 1 && r > 60 { 'R' } else if g > r.max(b) && g > 60 { 'G' } else if b > r.max(g) && b > 60 { 'B' } else if r > 150 && g > 150 && b > 150 { 'W' } else if r > 60 && g > 60 && b < 60 { 'Y' } else if r > 60 && b > 60 { 'M' } else if g > 60 && b > 60 { 'C' } else { 'o' } };
    for fx in 0u8..44 {
        s.via(&[7, 2, 2, fx]); s.run_ms(1200.0);
        let mut rows = vec![];
        for _ in 0..4 { let f = s.m.board.led_frame().unwrap_or_default(); rows.push((115..130).map(|i| sh(f.get(i).copied().unwrap_or([0, 0, 0]))).collect::<String>()); s.run_ms(350.0); }
        println!("bar {fx:2}: {}", rows.join("  "));
    }
}

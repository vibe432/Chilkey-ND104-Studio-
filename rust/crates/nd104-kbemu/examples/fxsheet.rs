//! Every lighting effect as a picture strip: 6 frames 0.5 s apart (a key tap at 1.2 s for the reactive ones).
//! Keys: one PNG per 8 effects (fx_keys_N.png); light bar + sides: fx_bar_N.png. Pictures to $OUT.
use nd104_kbemu::nd104::LED_POS;
use nd104_kbemu::session::Session;
const KW: usize = 236; const KH: usize = 74;      // one keyboard frame
fn main() {
    let out = std::env::var("OUT").unwrap_or(".".into());
    let mut s = Session::used(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap(), 80);
    s.boot(6000.0).unwrap(); s.run_ms(300.0);
    for ch in [3u8, 2] { s.via(&[7, ch, 1, 255]); s.via(&[7, ch, 3, 127]); s.via(&[7, ch, 4, 0, 255]); }
    let frames = 6; let fw = KW + 6;
    for (ch, count, tag) in [(3u8, 51u8, "keys"), (2u8, 44u8, "bar")] {
        let other = if ch == 3 { 2 } else { 3 };
        s.via(&[7, other, 2, 0]);                          // the other light off, so it can't confuse the picture
        let rows_per = 8usize;
        for page in 0..(count as usize + rows_per - 1) / rows_per {
            let n_rows = rows_per.min(count as usize - page * rows_per);
            let (w, h) = (fw * frames, (KH + 4) * n_rows);
            let mut img = vec![20u8; w * h * 3];
            for row in 0..n_rows {
                let fx = (page * rows_per + row) as u8;
                s.via(&[7, ch, 2, fx]); s.run_ms(400.0);
                for f in 0..frames {
                    if f == 2 { s.key(3, 5, true); s.run_ms(40.0); s.key(3, 5, false); s.run_ms(460.0); } else { s.run_ms(500.0); }
                    let leds = s.m.board.led_frame().unwrap_or_default();
                    let (ox, oy) = (f * fw, row * (KH + 4));
                    let mut put = |x: usize, y: usize, c: [u8; 3]| { if x < w && y < h { let i = (y * w + x) * 3; img[i] = c[0]; img[i + 1] = c[1]; img[i + 2] = c[2]; } };
                    if ch == 3 {
                        for (i, &(x, y)) in LED_POS.iter().enumerate() {
                            let c = leds.get(i).copied().unwrap_or([0, 0, 0]);
                            let (px, py) = (ox + x as usize + 4, oy + (y as usize) + 4);
                            for dy in 0..9 { for dx in 0..9 { put(px + dx, py + dy, c); } }
                        }
                    } else {
                        for i in 0..15 {                       // 115-119 light bar, 120-129 sides
                            let c = leds.get(115 + i).copied().unwrap_or([0, 0, 0]);
                            let px = ox + 4 + i * 15 + if i >= 5 { 10 } else { 0 };
                            for dy in 0..40 { for dx in 0..12 { put(px + dx, oy + 16 + dy, c); } }
                        }
                    }
                }
            }
            std::fs::write(format!("{out}/fx_{tag}_{page}.png"), nd104_kbemu::panel::png(w, h, &img)).unwrap();
        }
    }
    println!("done, alive {}", s.m.halted.is_none());
}

//! The last effect of each light (keys 50, bar 43): does it follow the colour setting, does it move over 6 s?
use nd104_kbemu::session::Session;
fn main() {
    let mut s = Session::used(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap(), 80);
    s.boot(6000.0).unwrap(); s.run_ms(300.0);
    for (ch, fx, led) in [(3u8, 46u8, 40usize), (3, 47, 40), (3, 48, 40), (3, 46, 60), (3, 47, 60), (3, 48, 60)] {
        for hue in [85u8] {
            s.via(&[7, ch, 1, 255]); s.via(&[7, ch, 4, hue, 255]); s.via(&[7, ch, 2, fx]); s.run_ms(800.0);
            let mut v = vec![]; for _ in 0..6 { v.push(s.m.board.led_frame().unwrap_or_default()[led]); s.run_ms(1000.0); }
            println!("ch {ch} fx {fx} hue {hue:3}: {:?}", v);
        }
    }
}

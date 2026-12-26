//! Fn + ] (key effect) and Fn + RShift + ] (light bar effect): the order the keyboard steps through and where it wraps.
use nd104_kbemu::session::Session;
fn main() {
    let mut s = Session::used(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap(), 80);
    s.boot(6000.0).unwrap(); s.run_ms(300.0);
    for (ch, shift) in [(3u8, false), (2u8, true)] {
        s.via(&[7, ch, 2, 1]); s.run_ms(50.0);
        let mut seq = vec![s.via(&[8, ch, 2]).map(|v| v[3]).unwrap_or(255)];
        for _ in 0..50 {
            s.key(5, 10, true); s.run_ms(20.0); if shift { s.key(4, 11, true); s.run_ms(20.0); }
            s.key(6, 10, true); s.run_ms(40.0); s.key(6, 10, false); s.run_ms(20.0);
            if shift { s.key(4, 11, false); } s.key(5, 10, false); s.run_ms(80.0);
            seq.push(s.via(&[8, ch, 2]).map(|v| v[3]).unwrap_or(255));
        }
        println!("channel {ch}: {:?}", seq);
    }
}

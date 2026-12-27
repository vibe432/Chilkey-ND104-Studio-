//! Find the rotary encoder pins: drive quadrature sequences on candidate pin pairs and
//! watch for consumer (volume) reports.
use nd104_kbemu::session::{parse_pin, pin_name, Session};
use nd104_kbemu::usb::hex;
fn main() {
    let img = std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")).unwrap();
    let mut s = Session::new(&img);
    s.boot(5000.0).unwrap();
    let cands: Vec<u8> = ["PA7", "PA8", "PA10", "PA11", "PA13", "PA14", "PB9", "PB14", "PB15", "PB23", "PB10", "PB11", "PB12", "PB13"].iter().map(|p| parse_pin(p).unwrap()).collect();
    let snap = s.m.board.ram.clone();
    let _ = snap;
    for &a in &cands {
        for &b in &cands {
            if a >= b { continue; }
            let drive = |s: &mut Session, p: u8, hi: bool| s.m.board.drive_pin((p / 32) as u32, (p % 32) as u32, hi);
            // two detents clockwise: (A,B) 11 -> 01 -> 00 -> 10 -> 11
            for _ in 0..2 {
                for (la, lb) in [(false, true), (false, false), (true, false), (true, true)] {
                    drive(&mut s, a, la);
                    drive(&mut s, b, lb);
                    s.run_ms(3.0);
                }
            }
            s.run_ms(30.0);
            let r3 = s.take_reports(3);
            let r1 = s.take_reports(1);
            if !r3.is_empty() || !r1.is_empty() {
                println!("{} / {}: ep3 {:?} ep1 {:?}", pin_name(a), pin_name(b), r3.iter().map(|d| hex(&d[..d.len().min(8)])).collect::<Vec<_>>(), r1.iter().map(|d| hex(d)).collect::<Vec<_>>());
            }
            drive(&mut s, a, true);
            drive(&mut s, b, true);
            s.run_ms(20.0);
            s.take_reports(3);
            s.take_reports(1);
        }
    }
}

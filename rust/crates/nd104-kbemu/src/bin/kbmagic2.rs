use nd104_kbemu::nd104::kb_state;
use nd104_kbemu::session::Session;
fn keys(s: &mut Session) -> Vec<String> {
    (1..4).flat_map(|ep| s.take_reports(ep)).filter(|r| r.iter().any(|&b| b != 0)).map(|r| nd104_kbemu::usb::hex(&r)).collect()
}
fn main() {
    let mut s = Session::new(&std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")).unwrap());
    s.boot(6000.0).unwrap(); s.run_ms(800.0); keys(&mut s);
    // LShift + RShift + 1
    s.key(4, 0, true); s.run_ms(30.0); s.key(4, 11, true); s.run_ms(30.0);
    s.tap(1, 1, 60.0); s.run_ms(30.0); s.key(4, 11, false); s.run_ms(30.0); s.key(4, 0, false); s.run_ms(400.0); keys(&mut s);
    for (name, r, c) in [("Up arrow", 4usize, 12usize), ("] key", 6, 10), ("N key", 4, 6), ("Win key", 5, 1), ("Z key", 4, 1)] {
        let b = s.via(&[0x08, 3, 1]).map(|r| r[3]);
        let e = s.via(&[0x08, 3, 2]).map(|r| r[3]);
        keys(&mut s);
        s.tap(r, c, 60.0); s.run_ms(400.0);
        let k = keys(&mut s);
        println!("after Magic+1, press {name}: usb {:?} | brightness {:?}->{:?} effect {:?}->{:?} | state {:?}", k, b, s.via(&[0x08, 3, 1]).map(|r| r[3]), e, s.via(&[0x08, 3, 2]).map(|r| r[3]), kb_state(&s.m.board.ram));
    }
    // does it survive a power cycle?
    let flash = s.m.board.flash.clone();
    let mut s2 = Session::from_flash(flash);
    s2.boot(6000.0).unwrap(); s2.run_ms(800.0); keys(&mut s2);
    s2.tap(3, 1, 60.0); s2.run_ms(300.0);
    let k = keys(&mut s2);
    s2.tap(4, 12, 60.0); s2.run_ms(300.0);
    let k2 = keys(&mut s2);
    println!("after unplug/replug (reboot): A -> {:?}; Up arrow -> {:?}", k, k2);
}

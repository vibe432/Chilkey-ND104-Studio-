use nd104_kbemu::session::Session;
fn go(name: &str, keys: &[(usize, usize)], cable: bool, bps: &[u32]) {
    let mut s = Session::new(&std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")).unwrap());
    s.boot(6000.0).unwrap(); s.set_cable(cable); s.run_ms(1000.0);
    s.m.breakpoints = bps.to_vec();
    for k in keys { s.key(k.0, k.1, true); s.run_ms(20.0); }
    let t0 = s.ms();
    while s.ms() - t0 < 7000.0 {
        s.run_ms(5.0);
        if let Some(h) = s.m.halted.take() {
            println!("{name}: {h} after {:.0} ms held", s.ms() - t0);
            println!("   calls: {}", s.m.recent_calls(24).iter().map(|(f, t)| format!("{f:x}>{t:x}")).collect::<Vec<_>>().join(" "));
            return;
        }
    }
    println!("{name}: no breakpoint hit");
}
fn main() {
    go("Space+Backspace", &[(5, 3), (7, 10)], true, &[0x185f2, 0x2746a]);
    go("Fn+Caps", &[(5, 10), (3, 0)], false, &[0x15790]);
}

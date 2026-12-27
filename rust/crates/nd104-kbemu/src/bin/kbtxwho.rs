use nd104_kbemu::session::Session;
fn main() {
    let mut s = Session::new(&std::fs::read(std::env::args().nth(1).unwrap_or(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin").into())).unwrap());
    s.boot(6000.0).unwrap(); s.run_ms(500.0);
    for (name, key, pat) in [("Fn+Enter", (3usize, 12usize), vec![0x39u8, 0x00, 0x02, 0x00, 0x03]), ("Fn+Enter", (3, 12), vec![0x39, 0x00, 0x02, 0x00, 0xa0]), ("Fn+Calc", (7, 12), vec![0x39, 0x00, 0x02, 0x00, 0xa0])] {
        s.m.board.tx_watch = Some((1, pat.clone()));
        s.m.board.tx_hit = None;
        s.key(5, 10, true); s.run_ms(30.0); s.key(key.0, key.1, true);
        let mut found = false;
        for _ in 0..2000 { s.m.run(200); if let Some(pc) = s.m.board.tx_hit.take() { println!("{name}: frame {:02x?} written at pc {pc:#x}\n   calls: {}", pat, s.m.recent_calls(14).iter().map(|(f, t)| format!("{f:x}>{t:x}")).collect::<Vec<_>>().join(" ")); found = true; break; } }
        if !found { println!("{name}: {:02x?} not seen", pat); }
        s.key(key.0, key.1, false); s.run_ms(30.0); s.key(5, 10, false); s.run_ms(1500.0);
    }
}

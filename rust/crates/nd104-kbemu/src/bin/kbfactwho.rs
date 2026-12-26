use nd104_kbemu::session::Session;
fn main() {
    let img = std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap();
    let mut s = Session::new(&img);
    s.boot(6000.0).unwrap(); s.run_ms(2000.0);
    let mut s2 = Session::from_flash(s.m.board.flash.clone());
    s2.m.breakpoints = vec![0x185f2, 0x2746a];
    for _ in 0..4000 { s2.m.run(5000); if let Some(h) = s2.m.halted.take() { println!("{h}"); println!("calls: {}", s2.m.recent_calls(30).iter().map(|(f, t)| format!("{f:x}>{t:x}")).collect::<Vec<_>>().join(" ")); break; } }
}

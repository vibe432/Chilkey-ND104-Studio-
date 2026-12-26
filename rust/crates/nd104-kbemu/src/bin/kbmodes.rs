use nd104_kbemu::session::Session;
fn main() {
    let mut s = Session::new(&std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")).unwrap());
    s.boot(5000.0).unwrap();
    let base = s.m.board.ram.clone();
    let show = |s: &Session, tag: &str, base: &[u8]| {
        let r = &s.m.board.ram;
        let diffs: Vec<String> = (0x1000..0x1600).filter(|&i| r[i] != base[i]).take(24).map(|i| format!("{:x}:{:02x}->{:02x}", 0x2000_0000 + i, base[i], r[i])).collect();
        println!("{tag:12} mode@1110={:02x?} usb_reports_now={}  diffs: {}", &r[0x1110..0x1114], s.m.usb.configured, diffs.join(" "));
    };
    show(&s, "boot", &base);
    for (tag, key) in [("Fn+Z", (4, 1)), ("Fn+V", (4, 4)), ("Fn+Space", (5, 3)), ("Fn+W(3s)", (2, 2)), ("Fn+Q(3s)", (2, 1)), ("Fn+N", (4, 6)), ("Fn+LGui", (5, 1))] {
        let b = s.m.board.ram.clone();
        let hold = if tag.contains("3s") { 3200.0 } else { 80.0 };
        s.key(5, 10, true); s.run_ms(20.0);
        s.key(key.0, key.1, true); s.run_ms(hold);
        s.key(key.0, key.1, false); s.run_ms(20.0);
        s.key(5, 10, false); s.run_ms(300.0);
        show(&s, tag, &b);
        let log = &s.m.board.uart_tx[0];
        let tail = String::from_utf8_lossy(&log[log.len().saturating_sub(300)..]).replace('\n', " | ");
        println!("             log: {}", &tail[tail.len().saturating_sub(200)..]);
    }
}

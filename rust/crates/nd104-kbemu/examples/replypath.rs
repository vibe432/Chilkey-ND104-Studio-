//! Where does the keyboard decide to pass a screen reply up to the PC? Trace both 0x1C and 0xBA.
use nd104_kbemu::session::Session;
fn crc16(d: &[u8]) -> u16 { let mut c: u16 = 0xFFFF; for &b in d { c ^= (b as u16) << 8; for _ in 0..8 { c = if c & 0x8000 != 0 { (c << 1) ^ 0x1021 } else { c << 1 }; } } c }
fn build_cmd(cmd: u8, payload: &[u8], kind: u8) -> Vec<u8> {
    let mut p = vec![0u8; 32]; p[8] = 0xA5; p[9] = cmd; p[11] = payload.len() as u8; p[12..12 + payload.len()].copy_from_slice(payload);
    let sum: u32 = p[9..].iter().map(|&b| b as u32).sum(); p[12 + payload.len()] = ((sum ^ 0xFF) & 0xFF) as u8;
    p[0] = 0x1C; p[1] = kind; p[5] = (4 + payload.len() + 1) as u8; let c = crc16(&p); p[6] = c as u8; p[7] = (c >> 8) as u8; p }
fn frame(cmd: u8, p: &[u8]) -> Vec<u8> { let mut f = vec![0xA5, cmd, 0, p.len() as u8]; f.extend_from_slice(p); let s: u32 = f[1..].iter().map(|&b| b as u32).sum(); f.push(((s ^ 0xFF) & 0xFF) as u8); f }
fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ") }
fn main() {
    let mut s = Session::new(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap());
    s.boot(6000.0).unwrap(); s.run_ms(300.0);
    let unsolicited = std::env::var("UNSOL").is_ok();
    for (name, pkt) in [("0x1C kind 2", build_cmd(0x3B, &[11, 0], 2)), ("0x1C kind 3", build_cmd(0x3B, &[11, 0], 3)), ("0x1C kind 1", build_cmd(0x3B, &[11, 0], 1)), ("0xBA", { let mut v = vec![0xBA]; v.extend(frame(0x3B, &[11, 0])); v.resize(32, 0); v })] {
        s.take_reports(2);
        if !unsolicited { s.m.usb.out_queue.push_back((2, pkt)); }
        s.run_ms(30.0);
        let early: Vec<String> = s.take_reports(2).iter().map(|r| hex(&r[..14])).collect();
        s.m.board.uart_rx[1].extend(frame(0x3B, &[0xFE]));
        let mut got = None;
        for _ in 0..20000 { s.m.run(50); let r = s.take_reports(2); if !r.is_empty() { got = Some((r, s.m.recent_calls(24))); break; } }
        println!("== {name}: before reply: {}", early.join(" | "));
        match got { Some((r, c)) => println!("   reply queued: {}\n   calls: {}", hex(&r[0][..16]), c.iter().map(|(f, t)| format!("{f:x}>{t:x}")).collect::<Vec<_>>().join(" ")), None => println!("   no report to the PC") }
        s.run_ms(200.0); s.take_reports(2);
    }
}

//! Find the RAM bytes a 0x1C packet sets that 0xBA doesn't (the "reply goes to ..." state).
use nd104_kbemu::session::Session;
fn crc16(d: &[u8]) -> u16 { let mut c: u16 = 0xFFFF; for &b in d { c ^= (b as u16) << 8; for _ in 0..8 { c = if c & 0x8000 != 0 { (c << 1) ^ 0x1021 } else { c << 1 }; } } c }
fn build_cmd(cmd: u8, payload: &[u8], kind: u8) -> Vec<u8> {
    let mut p = vec![0u8; 32]; p[8] = 0xA5; p[9] = cmd; p[11] = payload.len() as u8; p[12..12 + payload.len()].copy_from_slice(payload);
    let sum: u32 = p[9..].iter().map(|&b| b as u32).sum(); p[12 + payload.len()] = ((sum ^ 0xFF) & 0xFF) as u8;
    p[0] = 0x1C; p[1] = kind; p[5] = (4 + payload.len() + 1) as u8; let c = crc16(&p); p[6] = c as u8; p[7] = (c >> 8) as u8; p }
fn ram(s: &Session) -> Vec<u8> { s.m.board.ram.clone() }
fn main() {
    let img = std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap();
    let mut cand: Option<std::collections::BTreeMap<usize, (u8, u8)>> = None;
    for kind in [2u8, 3, 5, 7] {
        let mut s = Session::new(&img); s.boot(6000.0).unwrap(); s.run_ms(300.0);
        let mut ba = vec![0xBA, 0xA5, 0x00]; ba.resize(32, 0);
        // baseline noise: two quiet windows with a 0xBA in one
        let r0 = ram(&s); s.m.usb.out_queue.push_back((2, ba.clone())); s.run_ms(50.0); let r1 = ram(&s);
        s.run_ms(50.0); let r2 = ram(&s);
        s.m.usb.out_queue.push_back((2, build_cmd(0x38, &[0, 1, 7, 0xEA, 12, 11, 1, 2, 3, 5], kind))); s.run_ms(50.0); let r3 = ram(&s);
        let noisy: std::collections::BTreeSet<usize> = (0..r0.len()).filter(|&i| r0[i] != r1[i] || r1[i] != r2[i]).collect();
        let hits: std::collections::BTreeMap<usize, (u8, u8)> = (0..r2.len()).filter(|&i| r2[i] != r3[i] && !noisy.contains(&i) && i < 0xBC00).map(|i| (i, (r2[i], r3[i]))).collect();
        println!("kind {kind}: {}", hits.iter().map(|(a, (o, n))| format!("{:#x}:{o:02x}->{n:02x}", 0x2000_0000 + a)).collect::<Vec<_>>().join(" "));
        cand = Some(match cand { None => hits, Some(c) => c.into_iter().filter(|(a, _)| hits.contains_key(a)).collect() });
    }
    println!("changed every time: {:x?}", cand.unwrap().keys().map(|a| 0x2000_0000 + a).collect::<Vec<_>>());
}

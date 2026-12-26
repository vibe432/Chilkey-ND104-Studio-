//! Find where the firmware checks the vendor header byte: single-step after a 0x1C packet and after the same
//! packet with 0x1D, on USB and on 2.4G, and print where the instruction traces part.
use nd104_kbemu::session::Session;
use nd104_kbemu::wireless::Air;
fn crc16(d: &[u8]) -> u16 { let mut c: u16 = 0xFFFF; for &b in d { c ^= (b as u16) << 8; for _ in 0..8 { c = if c & 0x8000 != 0 { (c << 1) ^ 0x1021 } else { c << 1 }; } } c }
fn pkt(h: u8) -> Vec<u8> { let pl = [11u8, 0]; let mut p = vec![0u8; 32]; p[8] = 0xA5; p[9] = 0x3B; p[11] = 2; p[12..14].copy_from_slice(&pl);
    let sum: u32 = p[9..].iter().map(|&b| b as u32).sum(); p[14] = ((sum ^ 0xFF) & 0xFF) as u8; p[0] = 0x1C; p[1] = 2; p[5] = 7; let c = crc16(&p); p[6] = c as u8; p[7] = (c >> 8) as u8; p[0] = h; p }
fn trace(rf: bool, h: u8) -> Vec<u32> {
    let mut s = Session::new(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap());
    s.boot(6000.0).unwrap(); s.run_ms(300.0);
    let mut a = Air::default();
    if rf {
        let st = |s: &mut Session, a: &mut Air, ms: f64| { let t = s.ms(); while s.ms() - t < ms { s.run_ms(1.0); a.tick(s); } };
        s.set_cable(false); st(&mut s, &mut a, 300.0);
        s.key(5, 10, true); st(&mut s, &mut a, 30.0); s.key(4, 4, true); st(&mut s, &mut a, 80.0); s.key(4, 4, false); st(&mut s, &mut a, 30.0); s.key(5, 10, false); st(&mut s, &mut a, 1500.0);
        a.dongle = true; st(&mut s, &mut a, 300.0);
        s.key(5, 10, true); st(&mut s, &mut a, 30.0); s.key(4, 4, true); st(&mut s, &mut a, 3300.0); s.key(4, 4, false); st(&mut s, &mut a, 30.0); s.key(5, 10, false); st(&mut s, &mut a, 500.0);
        a.pair_request = true; st(&mut s, &mut a, 1500.0);
        assert!(a.link.is_some(), "2.4G didn't connect");
        a.to_keyboard.push_back(pkt(h)); a.tick(&mut s);
    } else { s.m.usb.out_queue.push_back((2, pkt(h))); }
    let mut pcs = Vec::with_capacity(400_000);
    for _ in 0..400_000 { pcs.push(s.m.cpu.pc); s.m.run(1); }
    pcs
}
fn main() {
    for rf in [false, true] {
        let (a, b) = (trace(rf, 0x1C), trace(rf, 0x1D));
        // first PC where they differ, after aligning on identical prefixes
        let i = a.iter().zip(b.iter()).position(|(x, y)| x != y);
        match i { Some(i) => println!("{}: traces part at step {i}: ...{:x?} then 1C->{:#x} 1D->{:#x}", if rf { "2.4G" } else { "USB" }, &a[i.saturating_sub(6)..i], a[i], b[i]), None => println!("identical") }
    }
}

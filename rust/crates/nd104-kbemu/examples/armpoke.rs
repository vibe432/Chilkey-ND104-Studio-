use nd104_kbemu::session::Session;
fn frame(cmd: u8, p: &[u8]) -> Vec<u8> { let mut f = vec![0xA5, cmd, 0, p.len() as u8]; f.extend_from_slice(p); let s: u32 = f[1..].iter().map(|&b| b as u32).sum(); f.push(((s ^ 0xFF) & 0xFF) as u8); f }
fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ") }
fn main() {
    for poke in [None, Some(2u8), Some(9)] {
        let mut s = Session::new(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap());
        s.boot(6000.0).unwrap(); s.run_ms(300.0);
        if let Some(k) = poke { let _ = nd104_kbemu::cpu::Bus::write(&mut s.m.board, 0x2000_0f64, 1, k as u32); }
        let mut v = vec![0xBA]; v.extend(frame(0x3B, &[11, 0])); v.resize(32, 0);
        s.take_reports(2); s.m.usb.out_queue.push_back((2, v)); s.run_ms(20.0);
        s.m.board.uart_rx[1].extend(frame(0x3B, &[0xFE])); s.run_ms(100.0);
        let r = s.take_reports(2);
        println!("poke {poke:?}: {}", if r.is_empty() { "no reply".into() } else { hex(&r[0][..16]) });
    }
}

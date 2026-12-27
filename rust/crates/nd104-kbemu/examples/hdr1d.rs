//! Stock firmware vs a valid-CRC frame with header 0x1D (and a few others): reply? screen traffic? flash? (USB and 2.4G)
use nd104_kbemu::session::Session;
fn crc16(d: &[u8]) -> u16 { let mut c: u16 = 0xFFFF; for &b in d { c ^= (b as u16) << 8; for _ in 0..8 { c = if c & 0x8000 != 0 { (c << 1) ^ 0x1021 } else { c << 1 }; } } c }
pub fn pkt(h: u8) -> Vec<u8> { let mut p = vec![0u8; 32]; p[8] = 0xA5; p[9] = 0x3B; p[11] = 2; p[12] = 11; p[13] = 0;
    let sum: u32 = p[9..].iter().map(|&b| b as u32).sum(); p[14] = ((sum ^ 0xFF) & 0xFF) as u8; p[0] = h; p[1] = 2; p[5] = 7; let c = crc16(&p); p[6] = c as u8; p[7] = (c >> 8) as u8; p }
fn main() {
    for h in [0x1Cu8, 0x1D, 0x1E, 0x5C] {
        let mut s = Session::new(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap());
        s.boot(6000.0).unwrap(); s.run_ms(300.0);
        let ops = s.m.board.flashctl.ops.len(); let tx = s.m.board.uart_tx[1].len();
        s.take_reports(2); s.m.usb.out_queue.push_back((2, pkt(h))); s.run_ms(300.0);
        let r: Vec<String> = s.take_reports(2).iter().map(|r| r[..8].iter().map(|b| format!("{b:02x}")).collect::<String>()).collect();
        let t: Vec<u8> = s.m.board.uart_tx[1][tx..].to_vec();
        let has3b = t.windows(2).any(|w| w == [0xA5, 0x3B]);
        println!("header {h:02x}: replies {r:?}  sent to screen: {}  flash ops: {}  restarted: {}", has3b, s.m.board.flashctl.ops.len() - ops, s.m.reboots);
    }
}

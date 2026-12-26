//! Which byte of the keyboard's 0x35 status frame (to the screen) is the battery? Dump it at two charge levels.
use nd104_kbemu::session::Session;
fn main() {
    for pct in [80u8, 35] {
        let mut s = Session::used(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap(), pct);
        s.boot(6000.0).unwrap(); s.run_ms(4000.0);
        let tx = s.m.board.uart_tx[1].clone();
        let mut i = 0; let mut last = None;
        while i + 4 < tx.len() { if tx[i] == 0xA5 && tx[i + 1] == 0x35 { let n = u16::from_be_bytes([tx[i + 2], tx[i + 3]]) as usize; if i + 4 + n <= tx.len() { last = Some(tx[i + 4..i + 4 + n].to_vec()); } i += 4 + n; } else { i += 1; } }
        println!("battery {pct}%: {:02x?}", last);
    }
}

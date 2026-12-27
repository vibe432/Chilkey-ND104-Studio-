//! Does the maker's "Enter DFU" (U-BEST group 0x13, command 2, CRC16 in bytes 6-7) put this keyboard firmware into
//! update mode, touching only the magic sector?
use nd104_kbemu::session::Session;
fn crc16(d: &[u8]) -> u16 { let mut c: u16 = 0xFFFF; for &b in d { c ^= (b as u16) << 8; for _ in 0..8 { c = if c & 0x8000 != 0 { (c << 1) ^ 0x1021 } else { c << 1 }; } } c }
fn main() {
    let f = std::env::args().nth(1).expect("keyboard .bin");
    let mut s = Session::used(&std::fs::read(&f).unwrap(), 80);
    s.boot(6000.0).unwrap(); s.run_ms(300.0);
    let before = s.m.board.flashctl.ops.len();
    let mut p = [0u8; 32]; p[0] = 0x13; p[1] = 0x02;
    let c = crc16(&p); p[6] = c as u8; p[7] = (c >> 8) as u8;
    s.m.usb.out_queue.push_back((2, p.to_vec()));
    s.run_ms(800.0);
    println!("frame {:02x?}", &p[..8]);
    println!("entered update mode: {}; flash ops: {:x?}", s.m.entered_dfu, &s.m.board.flashctl.ops[before..]);
}

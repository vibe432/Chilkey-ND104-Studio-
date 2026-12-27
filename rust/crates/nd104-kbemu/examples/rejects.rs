//! Which damage to a 0x1C frame makes the keyboard answer "1c 02 00 00 00 00 b1 a6" (what the real dongle returns)?
use nd104_kbemu::session::Session;
use nd104_kbemu::wireless::Air;
fn crc16(d: &[u8]) -> u16 { let mut c: u16 = 0xFFFF; for &b in d { c ^= (b as u16) << 8; for _ in 0..8 { c = if c & 0x8000 != 0 { (c << 1) ^ 0x1021 } else { c << 1 }; } } c }
fn good() -> Vec<u8> { let mut p = vec![0u8; 32]; p[8] = 0xA5; p[9] = 0x3B; p[11] = 2; p[12] = 11; p[13] = 0;
    let sum: u32 = p[9..].iter().map(|&b| b as u32).sum(); p[14] = ((sum ^ 0xFF) & 0xFF) as u8; p[0] = 0x1C; p[1] = 2; p[5] = 7; let c = crc16(&p); p[6] = c as u8; p[7] = (c >> 8) as u8; p }
fn recrc(mut p: Vec<u8>) -> Vec<u8> { p[6] = 0; p[7] = 0; let c = crc16(&p); p[6] = c as u8; p[7] = (c >> 8) as u8; p }
fn main() {
    let mut cases: Vec<(&str, Vec<u8>)> = vec![("good frame", good())];
    let mut p = good(); p[6] ^= 1; cases.push(("bad CRC", p));
    let mut p = good(); p[31] = 0x55; cases.push(("last byte changed (CRC now wrong)", p));
    let p = good(); let mut q = p[1..].to_vec(); q.push(0); cases.push(("shifted by one byte (report id eaten)", q));
    let mut q = vec![0x02]; q.extend_from_slice(&good()[..31]); cases.push(("extra leading byte 02 (report id kept)", q));
    let mut p = good(); p[1] = 9; cases.push(("unknown kind 9", recrc(p)));
    let mut p = good(); p[5] = 30; cases.push(("length 30", recrc(p)));
    let mut p = good(); p[2] = 1; cases.push(("byte2 = 1 (sequence/part?)", recrc(p)));
    let mut p = good(); p[3] = 1; cases.push(("byte3 = 1", recrc(p)));
    let mut p = good(); p[4] = 1; cases.push(("byte4 = 1", recrc(p)));
    let mut p = good(); p[1] = 0x82; cases.push(("kind 0x82 (bit 7)", recrc(p)));
    let mut p = good(); p.truncate(20); p.resize(32, 0); cases.push(("truncated to 20 bytes", p));
    for rf in [false, true] {
        println!("== {} ==", if rf { "2.4G" } else { "USB" });
        for (n, p) in &cases {
            let mut s = Session::new(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap());
            s.boot(6000.0).unwrap(); s.run_ms(300.0);
            let mut a = Air::default();
            let tx = s.m.board.uart_tx[1].len();
            let r: Vec<String> = if rf {
                let st = |s: &mut Session, a: &mut Air, ms: f64| { let t = s.ms(); while s.ms() - t < ms { s.run_ms(1.0); a.tick(s); } };
                s.set_cable(false); st(&mut s, &mut a, 300.0);
                s.key(5, 10, true); st(&mut s, &mut a, 30.0); s.key(4, 4, true); st(&mut s, &mut a, 80.0); s.key(4, 4, false); st(&mut s, &mut a, 30.0); s.key(5, 10, false); st(&mut s, &mut a, 1500.0);
                a.dongle = true; st(&mut s, &mut a, 300.0);
                s.key(5, 10, true); st(&mut s, &mut a, 30.0); s.key(4, 4, true); st(&mut s, &mut a, 3300.0); s.key(4, 4, false); st(&mut s, &mut a, 30.0); s.key(5, 10, false); st(&mut s, &mut a, 500.0);
                a.pair_request = true; st(&mut s, &mut a, 1500.0);
                a.vendor_in.clear();
                let tx2 = s.m.board.uart_tx[1].len();
                a.to_keyboard.push_back(p.clone()); st(&mut s, &mut a, 300.0);
                let t: Vec<u8> = s.m.board.uart_tx[1][tx2..].to_vec();
                let mut v: Vec<String> = a.vendor_in.drain(..).map(|r| r[..8].iter().map(|b| format!("{b:02x}")).collect::<String>()).collect();
                if t.windows(2).any(|w| w == [0xA5, 0x3B]) { v.push("->screen".into()); }
                v
            } else {
                s.take_reports(2); s.m.usb.out_queue.push_back((2, p.clone())); s.run_ms(300.0);
                let t: Vec<u8> = s.m.board.uart_tx[1][tx..].to_vec();
                let mut v: Vec<String> = s.take_reports(2).iter().map(|r| r[..8].iter().map(|b| format!("{b:02x}")).collect::<String>()).collect();
                if t.windows(2).any(|w| w == [0xA5, 0x3B]) { v.push("->screen".into()); }
                v
            };
            println!("  {n:<40} {r:?}");
        }
    }
}

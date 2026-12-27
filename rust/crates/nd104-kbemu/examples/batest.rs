//! What does vendor command 0xBA do? Feed variants, watch UART1 and the replies (fake screen answers 3B frames).
use nd104_kbemu::session::Session;
use nd104_kbemu::wireless::Air;
fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ") }
fn frame(cmd: u8, p: &[u8]) -> Vec<u8> { let mut f = vec![0xA5, cmd, 0, p.len() as u8]; f.extend_from_slice(p); let s: u32 = f[1..].iter().map(|&b| b as u32).sum(); f.push(((s ^ 0xFF) & 0xFF) as u8); f }
fn main() {
    let mut s = Session::new(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap());
    s.boot(6000.0).unwrap(); s.run_ms(300.0);
    let q = frame(0x3B, &[11, 0]);
    let mut cases: Vec<(&str, Vec<u8>)> = vec![];
    let mut v = vec![0xBA]; v.extend(&q); cases.push(("BA + A5 frame", v));
    let mut v = vec![0xBA, q.len() as u8]; v.extend(&q); cases.push(("BA len + A5 frame", v));
    let mut v = vec![0xBA, 0x00, q.len() as u8]; v.extend(&q); cases.push(("BA 00 len + frame", v));
    cases.push(("BA 11 22 33", vec![0xBA, 0x11, 0x22, 0x33]));
    cases.push(("BA ff*31", vec![0xBA; 1].into_iter().chain(std::iter::repeat(0xFF).take(31)).collect()));
    for (n, mut pkt) in cases {
        pkt.resize(32, 0);
        let tx0 = s.m.board.uart_tx[1].len();
        s.take_reports(2);
        s.m.usb.out_queue.push_back((2, pkt.clone()));
        let mut replies = vec![];
        let mut answered = false;
        for _ in 0..300 {
            s.run_ms(1.0);
            let tx = s.m.board.uart_tx[1][tx0..].to_vec();
            if !answered && tx.windows(2).any(|w| w == [0xA5, 0x3B]) { s.m.board.uart_rx[1].extend(frame(0x3B, &[0xFE])); answered = true; }
            for r in s.take_reports(2) { replies.push(hex(&r[..16])); }
        }
        let tx: Vec<u8> = s.m.board.uart_tx[1][tx0..].iter().cloned().collect();
        let tx = hex(&tx).replace("a5 35 00 18 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 fd", "[status35]");
        println!("{n}\n   UART1: {tx}\n   replies: {}", if replies.is_empty() { "none".into() } else { replies.join(" | ") });
    }
    // call path
    let mut pkt = vec![0xBA, 0x77]; pkt.resize(32, 0);
    s.m.board.tx_watch = Some((1, vec![0xBA, 0x77])); s.m.board.tx_hit = None;
    s.m.usb.out_queue.push_back((2, pkt));
    for _ in 0..3000 { s.m.run(100); if let Some(pc) = s.m.board.tx_hit.take() { println!("BA written at pc {pc:#x}; calls {}", s.m.recent_calls(12).iter().map(|(f, t)| format!("{f:x}>{t:x}")).collect::<Vec<_>>().join(" ")); break; } }
    let _ = Air::default();
}

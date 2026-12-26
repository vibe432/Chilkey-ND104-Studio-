//! VIA custom-value commands (07 set / 08 get / 09 save) on every channel: what does the stock firmware answer, and does anything change?
use nd104_kbemu::session::Session;
fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ") }
fn main() {
    let mut s = Session::new(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap());
    s.boot(6000.0).unwrap(); s.run_ms(300.0);
    let mut seen = std::collections::BTreeMap::new();
    for ch in 0u8..=255 {
        let mut p = vec![0x08, ch, 0x01, 0xAA, 0xBB, 0xCC]; p.resize(32, 0);
        let ops = s.m.board.flashctl.ops.len(); let tx = s.m.board.uart_tx[1].len();
        let r = s.via(&p).map(|r| { let mut k = r.clone(); if k == p { "echo".to_string() } else { k.truncate(8); hex(&k) } }).unwrap_or("none".into());
        let side = format!("{}{}", if s.m.board.flashctl.ops.len() > ops { " FLASH" } else { "" }, if s.m.board.uart_tx[1][tx..].iter().any(|&b| b != 0) && !s.m.board.uart_tx[1][tx..].starts_with(&[0xa5, 0x35]) { " UART" } else { "" });
        seen.entry(format!("{r}{side}")).or_insert_with(Vec::new).push(ch);
    }
    for (r, chs) in seen { println!("08 get -> {r:<30} channels {:02x?}", if chs.len() > 12 { format!("{} channels ({:02x}..{:02x})", chs.len(), chs[0], chs[chs.len()-1]) } else { format!("{chs:02x?}") }); }
}

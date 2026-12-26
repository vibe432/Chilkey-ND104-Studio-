//! Which "port" number does the screen record for frames that come from the keyboard (0x2000C029)?
use nd104_kbemu::screen::Screen;
use nd104_kbemu::session::Session;
fn main() {
    let h = std::env::var("HOME").unwrap();
    let mcu = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let ui = std::fs::read(format!("{h}/nd104/firmware/official/ND104_SCREEN_UI_320_172_V1.0.0_20251230.bin")).unwrap();
    let mut kb = Session::used(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap(), 80);
    kb.boot(6000.0).unwrap();
    let mut sc = Screen::new(&mcu, &ui);
    sc.board.log_enabled = false;
    let (mut a, mut b) = (0usize, 0usize);
    let mut seen = std::collections::BTreeMap::new();
    for i in 0..6000 {
        kb.run_ms(2.0);
        let tx = &kb.m.board.uart_tx[1]; if tx.len() > a { sc.board.uart_rx[1].extend(tx[a..].iter().copied()); a = tx.len(); }
        let t = sc.board.cycles + 240_000; while sc.board.cycles < t { sc.run(20_000); }
        let tx = &sc.board.uart_tx[1]; if tx.len() > b { kb.m.board.uart_rx[1].extend(tx[b..].iter().copied()); b = tx.len(); }
        if i % 50 == 0 { *seen.entry(sc.peek(0x2000_C029, 1)[0]).or_insert(0) += 1; }
    }
    println!("0x2000C029 values seen over 12 s (keyboard link only): {seen:?}");
}

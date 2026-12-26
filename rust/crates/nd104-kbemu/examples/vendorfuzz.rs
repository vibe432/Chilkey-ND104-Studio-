//! "Break it": send every possible first byte (0x00-0xFF) as a 32-byte vendor packet over USB and record
//! what the stock firmware does: reply, flash operations, bytes to the screen, restart, update mode.
//! Each id runs on a freshly booted keyboard (so one command can't hide another's effect).
use nd104_kbemu::session::Session;

fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ") }

fn main() {
    let img = std::fs::read(std::env::args().nth(1).unwrap_or(nd104_kbemu::fwpaths::stock())).unwrap();
    let fill: u8 = std::env::var("FILL").ok().and_then(|v| u8::from_str_radix(&v, 16).ok()).unwrap_or(0);
    let mut base = Session::new(&img);
    base.boot(6000.0).unwrap();
    base.run_ms(300.0);
    let flash_after_boot = base.m.board.flash.clone();
    for id in 0u16..=255 {
        let id = id as u8;
        let mut s = Session::from_flash(flash_after_boot.clone());
        if s.boot(6000.0).is_err() { println!("{id:02x}: (reboot failed)"); continue; }
        s.run_ms(200.0);
        let ops0 = s.m.board.flashctl.ops.len();
        let tx0 = s.m.board.uart_tx[1].len();
        let rb0 = s.m.reboots;
        let mut pkt = vec![fill; 32];
        pkt[0] = id;
        s.take_reports(2);
        let reply = s.via(&pkt);
        s.run_ms(400.0);
        let ops: Vec<_> = s.m.board.flashctl.ops[ops0..].to_vec();
        let tx = s.m.board.uart_tx[1][tx0..].to_vec();
        let mut notes = vec![];
        if !ops.is_empty() { notes.push(format!("FLASH {} ops at {:x?}", ops.len(), ops.iter().map(|o| o.1).collect::<std::collections::BTreeSet<_>>())); }
        if !tx.is_empty() { notes.push(format!("to screen: {}", hex(&tx[..tx.len().min(16)]))); }
        if s.m.reboots != rb0 { notes.push("RESTARTED".into()); }
        if s.m.entered_dfu { notes.push("UPDATE MODE".into()); }
        if let Some(h) = &s.m.halted { notes.push(format!("HALTED {h}")); }
        let r = match reply { Some(r) => if r == pkt { "echo".to_string() } else { hex(&r[..8]) }, None => "no reply".into() };
        println!("{id:02x}: {r:<26} {}", notes.join("; "));
    }
}

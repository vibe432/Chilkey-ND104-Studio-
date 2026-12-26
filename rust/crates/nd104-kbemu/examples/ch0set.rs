//! What does writing each channel-0 sub-setting (07 00 04 sub value) do? Fresh keyboard per test; reports changes to
//! mode / BT slot / Mac / NKRO / Win lock, the saved-settings bytes, and anything sent to the screen.
use nd104_kbemu::{nd104::kb_state, session::Session};
fn main() {
    let img = std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap();
    let base = { let mut s = Session::used(&img, 80); s.boot(6000.0).unwrap(); s.run_ms(300.0); s.m.board.flash.clone() };
    for sub in 0u8..=20 {
        for val in [0u8, 1, 2, 3, 4, 5] {
            let mut s = Session::from_flash(base.clone()); s.boot(6000.0).unwrap(); s.run_ms(300.0);
            let k0 = kb_state(&s.m.board.ram); let e0 = s.m.board.flash[0x70000..0x70060].to_vec(); let t0 = s.m.board.uart_tx[1].len();
            s.via(&[0x07, 0x00, 0x04, sub, val]); s.run_ms(1500.0);
            let k1 = kb_state(&s.m.board.ram); let e1 = s.m.board.flash[0x70000..0x70060].to_vec();
            let mut d = vec![];
            if k0.mode != k1.mode { d.push(format!("mode {}->{}", k0.mode, k1.mode)); }
            if k0.bt_slot != k1.bt_slot { d.push(format!("slot {}->{}", k0.bt_slot, k1.bt_slot)); }
            if k0.mac != k1.mac { d.push(format!("mac {}", k1.mac)); }
            if k0.nkro != k1.nkro { d.push(format!("nkro {}", k1.nkro)); }
            if k0.win_lock != k1.win_lock { d.push(format!("winlock {}", k1.win_lock)); }
            let ch: Vec<String> = (0..e0.len()).filter(|&i| e0[i] != e1[i]).map(|i| format!("{:#x}:{:02x}->{:02x}", 0x70000 + i, e0[i], e1[i])).collect();
            if !ch.is_empty() { d.push(format!("saved {}", ch.join(","))); }
            if s.m.reboots > 0 { d.push("RESTARTED".into()); }
            let scr: Vec<u8> = s.m.board.uart_tx[1][t0..].to_vec();
            if scr.windows(2).any(|w| w[0] == 0xA5 && w[1] != 0x35) { d.push("screen frames".into()); }
            if !d.is_empty() { println!("sub {sub:>2} = {val}: {}", d.join("; ")); }
        }
    }
}

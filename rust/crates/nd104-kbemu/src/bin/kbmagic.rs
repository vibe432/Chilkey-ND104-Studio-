//! QMK "Command" (Magic) feature: LShift + RShift + <key>. For every key, press it with both
//! Shifts on a fresh boot, then type A and check: does A still arrive, did EEPROM change, did
//! the firmware log anything, did it reboot / enter DFU.
use nd104_kbemu::keycodes::hid_name;
use nd104_kbemu::nd104::{legend, LAYER0};
use nd104_kbemu::session::Session;
fn main() {
    let img = std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")).unwrap();
    for r in 0..8 {
        for c in 0..16 {
            let kc = LAYER0[r][c];
            if kc == 0 || (r, c) == (4, 0) || (r, c) == (4, 11) || (r, c) == (7, 8) || (r, c) == (6, 0) {
                continue;
            }
            let mut s = Session::new(&img);
            s.boot(6000.0).unwrap();
            s.run_ms(800.0);
            for ep in 1..4 { s.take_reports(ep); }
            let ee = s.m.board.flash[0x70000..0x78000].to_vec();
            let u0 = s.m.board.uart_tx[0].len();
            let ops = s.m.board.flashctl.ops.len();
            s.key(4, 0, true); s.run_ms(30.0); s.key(4, 11, true); s.run_ms(30.0);
            s.key(r, c, true); s.run_ms(60.0); s.key(r, c, false); s.run_ms(30.0);
            s.key(4, 11, false); s.run_ms(30.0); s.key(4, 0, false); s.run_ms(400.0);
            let during: Vec<Vec<u8>> = (1..4).flat_map(|ep| s.take_reports(ep)).collect();
            let sent_key = during.iter().any(|rep| rep.len() >= 8 && rep[2..].contains(&(kc as u8)));
            // now type A
            s.tap(3, 1, 40.0); s.run_ms(200.0);
            let a_ok = s.take_reports(1).iter().any(|rep| rep.len() >= 8 && rep[2..].contains(&4)) || s.take_reports(3).iter().any(|rep| rep.len() > 2 && rep[0] == 6 && rep[2] != 0);
            let ee2 = &s.m.board.flash[0x70000..0x78000];
            let changed = (0..ee.len()).filter(|&i| ee[i] != ee2[i]).count();
            let log = String::from_utf8_lossy(&s.m.board.uart_tx[0][u0..]).replace('\n', " | ").replace('\t', " ");
            let interesting = !a_ok || changed > 0 || !log.trim().is_empty() || s.m.entered_dfu || s.m.halted.is_some() || s.m.board.flashctl.ops.len() != ops;
            if interesting {
                println!("== LShift+RShift+{} (r{r}c{c}): key sent {} | A works after {} | eeprom bytes changed {} | dfu {} | halted {:?}", legend(r, c), sent_key, a_ok, changed, s.m.entered_dfu, s.m.halted);
                if !log.trim().is_empty() { println!("   log: {}", log.chars().take(300).collect::<String>()); }
                let _ = hid_name;
            }
        }
    }
}

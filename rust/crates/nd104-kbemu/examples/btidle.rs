//! Bluetooth mode with nothing connected and no cable: do bridge requests and virtual keys still work?
use nd104_kbemu::{nd104::kb_state, session::Session};
fn frame(cmd: u8, p: &[u8]) -> Vec<u8> { let mut f = vec![0xA5, cmd, 0, p.len() as u8]; f.extend_from_slice(p); let s: u32 = f[1..].iter().map(|&b| b as u32).sum(); f.push(((s ^ 0xFF) & 0xFF) as u8); f }
fn ask(s: &mut Session, p: &[u8], ms: f64) -> Option<Vec<u8>> {
    let t0 = s.m.board.uart_tx[1].len(); s.m.board.uart_rx[1].extend(frame(0x3C, p)); s.run_ms(ms);
    let t = s.m.board.uart_tx[1][t0..].to_vec();
    t.windows(4).position(|w| w == [0xA5, 0x3D, 0, 0x20]).filter(|&i| t.len() >= i + 37).map(|i| t[i + 4..i + 36].to_vec())
}
fn main() {
    let mut s = Session::used(&std::fs::read(std::env::args().nth(1).unwrap()).unwrap(), 80);
    s.boot(6000.0).unwrap(); s.run_ms(300.0);
    s.set_cable(false); s.run_ms(1000.0);
    println!("start: {}", kb_state(&s.m.board.ram).mode);
    ask(&mut s, &[0xF1, 2, 5, 10, 4, 1, 3], 2500.0);
    println!("after Fn+Z: {} slot {}", kb_state(&s.m.board.ram).mode, kb_state(&s.m.board.ram).bt_slot);
    println!("bridge VIA 01: {:?}", ask(&mut s, &[0x01], 500.0).map(|r| r[..3].to_vec()));
    println!("Fn+Win answered: {:?}", ask(&mut s, &[0xF1, 2, 5, 10, 5, 1, 3], 1500.0).map(|r| r[0]));
    println!("win lock now {}", kb_state(&s.m.board.ram).win_lock);
    let w = ask(&mut s, &[0x07, 0, 4, 11, 15], 500.0); let sv = ask(&mut s, &[0x09, 0], 1500.0);
    println!("sleep set {:?} save {:?} -> read {:?}", w.map(|r| r[..5].to_vec()), sv.map(|r| r[..2].to_vec()), ask(&mut s, &[0x08, 0, 4, 11], 500.0).map(|r| r[4]));
    println!("Fn+Space (USB, no cable): {:?} -> mode {}", ask(&mut s, &[0xF1, 2, 5, 10, 5, 3, 3], 2500.0).map(|r| r[0]), kb_state(&s.m.board.ram).mode);
    println!("restarts so far {}", s.m.reboots);
    println!("AFTER the refused USB: Fn+Win answered {:?} -> win lock {}", ask(&mut s, &[0xF1, 2, 5, 10, 5, 1, 3], 1500.0).map(|r| r[0]), kb_state(&s.m.board.ram).win_lock);
    let w = ask(&mut s, &[0x07, 0, 4, 11, 20], 500.0); let _ = ask(&mut s, &[0x09, 0], 1500.0);
    println!("AFTER: sleep set {:?} -> read {:?}; restarts {}", w.map(|r| r[4]), ask(&mut s, &[0x08, 0, 4, 11], 500.0).map(|r| r[4]), s.m.reboots);
    let log = String::from_utf8_lossy(&s.m.board.uart_tx[0]).to_string();
    for l in log.lines().rev().take(12).collect::<Vec<_>>().into_iter().rev() { if !l.contains("processed") { println!("   kb: {l}"); } }
}

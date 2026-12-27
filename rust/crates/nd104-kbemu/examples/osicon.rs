//! Clock page OS icon pictures: Linux / Apple, normal and Win-locked, for a screen firmware. Pictures to $OUT.
//! usage: osicon <screen.bin>     (stock keyboard firmware, cable in; Fn+Win toggles the Win lock)
use nd104_kbemu::cpu::Bus;
use nd104_kbemu::screen::Screen;
use nd104_kbemu::session::Session;
fn main() {
    let h = std::env::var("HOME").unwrap();
    let out = std::env::var("OUT").unwrap_or(".".into());
    let mcu = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let ui = std::fs::read(format!("{h}/nd104/firmware/official/ND104_SCREEN_UI_320_172_V1.0.0_20251230.bin")).unwrap();
    let mut kb = Session::used(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap(), 80);
    kb.boot(6000.0).unwrap();
    let mut sc = Screen::new(&mcu, &ui);
    sc.board.log_enabled = false;
    let (mut tk, mut ts) = (0usize, 0usize);
    let mut step = |kb: &mut Session, sc: &mut Screen, ms: f64| {
        let mut t = 0.0;
        while t < ms {
            kb.run_ms(2.0);
            let tx = &kb.m.board.uart_tx[1]; if tx.len() > tk { sc.board.uart_rx[1].extend(tx[tk..].iter().copied()); tk = tx.len(); }
            let target = sc.board.cycles + 240_000;
            while sc.board.cycles < target && sc.halted.is_none() { sc.run(20_000); }
            let tx = &sc.board.uart_tx[1]; if tx.len() > ts { let b = tx[ts..].to_vec(); kb.m.board.uart_rx[1].extend(b); ts = tx.len(); }
            t += 2.0;
        }
    };
    step(&mut kb, &mut sc, 15000.0);
    let shot = |sc: &mut Screen, n: &str| { let rgb = sc.board.panel.visible_rgb(320, 172); std::fs::write(format!("{out}/{n}.png"), nd104_kbemu::panel::png(320, 172, &rgb)).unwrap(); };
    for locked in [false, true] {
        if locked { kb.key(5, 10, true); step(&mut kb, &mut sc, 40.0); kb.key(5, 1, true); step(&mut kb, &mut sc, 60.0); kb.key(5, 1, false); kb.key(5, 10, false); step(&mut kb, &mut sc, 4000.0); }
        for (os, name) in [(1u32, "linux"), (2, "apple"), (0, "windows")] {
            let _ = sc.board.write(0x801F_3745, 1, os);
            step(&mut kb, &mut sc, 3000.0);
            shot(&mut sc, &format!("os_{name}{}", if locked { "_locked" } else { "" }));
        }
    }
    println!("alive {}", sc.halted.is_none());
}

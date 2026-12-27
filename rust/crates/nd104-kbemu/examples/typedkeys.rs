//! The stock typed-keys pop-up on the screen: type a few keys and take pictures. Also dumps the LVGL objects the
//! pop-up made (for recolouring work). usage: typedkeys <screen.bin>   env OUT=dir, ACCENT=hex (writes NW->accent)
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
    if let Ok(a) = std::env::var("ACCENT") { let v = u32::from_str_radix(&a, 16).unwrap(); let _ = sc.board.write(nd104_kbemu::nwoff::addr("accent"), 4, v); step(&mut kb, &mut sc, 500.0); }
    shot(&mut sc, "tk_before");
    let ui0: Vec<u32> = (0..0x100u32).map(|i| sc.board.read(0x2000_2000 + i * 4, 4).unwrap_or(0)).collect();
    // type: row 3 = home row on this matrix (A S D F ...), then row 2 letters
    let keys: [(u8, u8); 6] = [(3, 1), (3, 12), (0, 0), (1, 13), (3, 12), (4, 0)];   // A Enter Esc Backspace Enter LShift
    for (i, (r, c)) in keys.iter().enumerate() {
        kb.key(*r as usize, *c as usize, true); step(&mut kb, &mut sc, 60.0);
        kb.key(*r as usize, *c as usize, false); step(&mut kb, &mut sc, 140.0);
        shot(&mut sc, &format!("tk_{i}"));
        if i == 0 {
            for k in 0..0x100u32 { let v = sc.board.read(0x2000_2000 + k * 4, 4).unwrap_or(0); if v != ui0[k as usize] { println!("lv_ui+{:#05x}: {:#010x} -> {:#010x}", k * 4, ui0[k as usize], v); } }
            for k in (0x110u32..=0x12C).step_by(4) {
                let o = sc.board.read(0x2000_2000 + k, 4).unwrap_or(0);
                let rd = |sc: &mut Screen, a: u32| sc.board.read(a, 4).unwrap_or(0);
                let cls = rd(&mut sc, o); let c1 = rd(&mut sc, o + 16); let c2 = rd(&mut sc, o + 20); let f32_ = rd(&mut sc, o + 32);
                let mut txt = String::new();
                if f32_ > 0x1000 { for j in 0..24 { let b = sc.board.read(f32_ + j, 1).unwrap_or(0) as u8; if b == 0 { break; } txt.push(if (32..127).contains(&b) { b as char } else { '.' }); } }
                println!("+{k:#05x} obj {o:#x} class {cls:#x} x1 {} y1 {} x2 {} y2 {} f32 {f32_:#x} '{txt}'", c1 as i16, (c1 >> 16) as i16, c2 as i16, (c2 >> 16) as i16);
            }
        }
    }
    step(&mut kb, &mut sc, 300.0); shot(&mut sc, "tk_after300");
    step(&mut kb, &mut sc, 3000.0); shot(&mut sc, "tk_after3s");
    println!("alive {}  last key report {:#x}", sc.halted.is_none(), sc.board.read(0x801F_FF30, 4).unwrap_or(0));
}

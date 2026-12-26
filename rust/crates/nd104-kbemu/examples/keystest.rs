//! screen-keys patch: the "screen" asks the keyboard to hold key combinations (A5 3C, F1 n (r,c)*n hold) and every Fn
//! function must behave exactly as if pressed. Safety: factory reset and update mode must NOT be reachable this way.
use nd104_kbemu::{nd104::kb_state, session::Session};

fn frame(cmd: u8, p: &[u8]) -> Vec<u8> { let mut f = vec![0xA5, cmd, 0, p.len() as u8]; f.extend_from_slice(p); let s: u32 = f[1..].iter().map(|&b| b as u32).sum(); f.push(((s ^ 0xFF) & 0xFF) as u8); f }
const FN: (u8, u8) = (5, 10);

fn hold(s: &mut Session, keys: &[(u8, u8)], tenths: u8) -> bool {
    let mut p = vec![0xF1, keys.len() as u8];
    for k in keys { p.push(k.0); p.push(k.1); }
    p.push(tenths);
    let t0 = s.m.board.uart_tx[1].len();
    s.m.board.uart_rx[1].extend(frame(0x3C, &p));
    s.run_ms(tenths as f64 * 100.0 + 400.0);
    let t = &s.m.board.uart_tx[1][t0..];
    t.windows(5).any(|w| w[0] == 0xA5 && w[1] == 0x3D && w[2] == 0 && w[3] == 0x20 && w[4] == 0xF1)
}

fn main() {
    let fw = std::env::args().nth(1).expect("keyboard fw with screen-keys");
    let img = std::fs::read(&fw).unwrap();
    let (mut ok, mut bad) = (0, 0);
    let mut check = |c: bool, w: String| { if c { ok += 1; println!("  PASS  {w}"); } else { bad += 1; println!("  FAIL  {w}"); } };
    let mut s = Session::used(&img, 80);
    s.boot(6000.0).unwrap(); s.run_ms(300.0);
    for ep in 1..=4 { s.take_reports(ep); }

    let ans = hold(&mut s, &[(3, 1)], 3);
    let typed: Vec<u8> = s.take_reports(1).iter().flat_map(|r| r[2..].to_vec()).filter(|&c| c != 0).collect();
    check(ans && typed.contains(&0x04), format!("virtual A: answered {ans}, PC received {typed:02x?}"));
    s.run_ms(300.0); s.take_reports(1);
    s.key(3, 2, true); s.run_ms(40.0); s.key(3, 2, false); s.run_ms(60.0);
    let typed: Vec<u8> = s.take_reports(1).iter().flat_map(|r| r[2..].to_vec()).filter(|&c| c != 0).collect();
    check(typed == vec![0x16], format!("real keys still work afterwards (S -> {typed:02x?}), A released"));

    let cases: Vec<(&str, Vec<(u8, u8)>, u8, Box<dyn Fn(&Session) -> bool>)> = vec![
        ("Fn+Z -> Bluetooth 1", vec![FN, (4, 1)], 2, Box::new(|s: &Session| { let k = kb_state(&s.m.board.ram); k.mode == "Bluetooth" && k.bt_slot == 1 })),
        ("Fn+X -> Bluetooth 2", vec![FN, (4, 2)], 2, Box::new(|s: &Session| { let k = kb_state(&s.m.board.ram); k.mode == "Bluetooth" && k.bt_slot == 2 })),
        ("Fn+C -> Bluetooth 3", vec![FN, (4, 3)], 2, Box::new(|s: &Session| { let k = kb_state(&s.m.board.ram); k.mode == "Bluetooth" && k.bt_slot == 3 })),
        ("Fn+V -> 2.4G", vec![FN, (4, 4)], 2, Box::new(|s: &Session| kb_state(&s.m.board.ram).mode == "2.4G")),
        ("Fn+Space -> USB", vec![FN, (5, 3)], 2, Box::new(|s: &Session| kb_state(&s.m.board.ram).mode.starts_with("USB"))),
        ("Fn+W held 3.5 s -> Mac", vec![FN, (2, 2)], 35, Box::new(|s: &Session| kb_state(&s.m.board.ram).mac)),
        ("Fn+Q held 3.5 s -> Windows", vec![FN, (2, 1)], 35, Box::new(|s: &Session| !kb_state(&s.m.board.ram).mac)),
        ("Fn+Win -> Win key lock on", vec![FN, (5, 1)], 2, Box::new(|s: &Session| kb_state(&s.m.board.ram).win_lock)),
        ("Fn+Win again -> off", vec![FN, (5, 1)], 2, Box::new(|s: &Session| !kb_state(&s.m.board.ram).win_lock)),
        ("Fn+N -> NKRO toggles", vec![FN, (4, 6)], 2, Box::new(|s: &Session| kb_state(&s.m.board.ram).nkro)),
    ];
    for (name, keys, t, test) in cases {
        let ans = hold(&mut s, &keys, t);
        s.run_ms(1500.0);
        check(ans && test(&s), format!("{name} (answered {ans}, mode {}, slot {}, mac {}, winlock {}, nkro {})", kb_state(&s.m.board.ram).mode, kb_state(&s.m.board.ram).bt_slot, kb_state(&s.m.board.ram).mac, kb_state(&s.m.board.ram).win_lock, kb_state(&s.m.board.ram).nkro));
    }
    // pairing: Fn+Z held 3.5 s -> the keyboard's log says it's in pairing mode
    let lp = s.m.board.uart_tx[0].len();
    hold(&mut s, &[FN, (4, 1)], 35); s.run_ms(1000.0);
    let log = String::from_utf8_lossy(&s.m.board.uart_tx[0][lp..]).to_string();
    check(log.contains("pairing_mode") || log.contains("STATE_PAIRING"), "Fn+Z held 3.5 s -> Bluetooth 1 pairing mode".into());
    hold(&mut s, &[FN, (5, 3)], 2); s.run_ms(1500.0);                     // back to USB
    // safety
    let ops0 = s.m.board.flashctl.ops.len(); let lp = s.m.board.uart_tx[0].len(); let rb0 = s.m.reboots;
    hold(&mut s, &[(5, 3), (3, 13)], 65); s.run_ms(2000.0);              // Space + Backspace 6.5 s (factory reset combo)
    let log = String::from_utf8_lossy(&s.m.board.uart_tx[0][lp..]).to_string();
    check(!log.contains("factory all default") && s.m.reboots == rb0, format!("virtual Space+Backspace 6.5 s does NOT factory-reset (restarts {}, flash ops {})", s.m.reboots - rb0, s.m.board.flashctl.ops.len() - ops0));
    hold(&mut s, &[(4, 0), (4, 11), (4, 5)], 5); s.run_ms(1000.0);       // LShift + RShift + B
    check(!s.m.entered_dfu, format!("virtual LShift+RShift+B does NOT enter update mode (update mode: {})", s.m.entered_dfu));
    let r = s.via(&[0x01]);
    check(r.is_some_and(|r| r[..3] == [1, 0, 0x0c]) && s.m.halted.is_none(), "keyboard healthy: VIA answers, not halted".into());
    println!("\n{ok} passed, {bad} failed");
    std::process::exit(if bad == 0 { 0 } else { 1 });
}

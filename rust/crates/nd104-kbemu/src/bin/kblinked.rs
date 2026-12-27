//! Keyboard + screen MCUs linked over their UARTs (like the GUI), press every screen-related Fn
//! combination and report what the screen firmware does.
use nd104_kbemu::screen::Screen;
use nd104_kbemu::session::Session;

struct Rig { kb: Session, sc: Screen, tx_kb: usize, tx_sc: usize }

impl Rig {
    fn step(&mut self, ms: f64) {
        let mut t = 0.0;
        while t < ms {
            self.kb.run_ms(2.0);
            let tx = &self.kb.m.board.uart_tx[1];
            if tx.len() > self.tx_kb { self.sc.board.uart_rx[1].extend(tx[self.tx_kb..].iter()); self.tx_kb = tx.len(); }
            let target = self.sc.board.cycles + 240_000;
            while self.sc.board.cycles < target && self.sc.halted.is_none() { self.sc.run(20_000); }
            let tx = &self.sc.board.uart_tx[1];
            if tx.len() > self.tx_sc { let b: Vec<u8> = tx[self.tx_sc..].to_vec(); self.kb.m.board.uart_rx[1].extend(b); self.tx_sc = tx.len(); }
            t += 2.0;
        }
    }
    fn combo(&mut self, keys: &[(usize, usize)], hold: f64) {
        for k in keys { self.kb.key(k.0, k.1, true); self.step(30.0); }
        self.step(hold);
        for k in keys.iter().rev() { self.kb.key(k.0, k.1, false); self.step(30.0); }
    }
}

fn main() {
    let home = std::env::var("HOME").unwrap();
    let mcu = std::fs::read(std::env::args().nth(1).unwrap_or(format!("{home}/nd104/firmware/build/ND104_SCREEN_custom.bin"))).unwrap();
    let ui = std::fs::read(format!("{home}/nd104/firmware/official/ND104_SCREEN_UI_320_172_V1.0.0_20251230.bin")).unwrap();
    let mut kb = Session::new(&std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")).unwrap());
    kb.boot(6000.0).unwrap();
    let mut r = Rig { kb, sc: Screen::new(&mcu, &ui), tx_kb: 0, tx_sc: 0 };
    r.sc.board.log_enabled = false;
    if let Ok(f) = std::env::var("SCREEN_SETTINGS") { if let Ok(d) = std::fs::read(&f) { r.sc.load_settings(&d); println!("loaded screen settings {f}"); } }
    r.step(9000.0);
    let out = std::env::var("CLAUDE_JOB_DIR").map(|d| format!("{d}/tmp/linked")).unwrap_or("/tmp/linked".into());
    std::fs::create_dir_all(&out).ok();
    const FN: (usize, usize) = (5, 10);
    const RS: (usize, usize) = (4, 11);
    let tests: Vec<(&str, Vec<(usize, usize)>, f64)> = vec![
        ("baseline", vec![], 0.0),
        ("Fn + knob turn +1 (GUI timing)", vec![(99, 1)], 0.0),
        ("Fn + knob turn +1 again", vec![(99, 1)], 0.0),
        ("Fn + knob turn -1", vec![(99, 0)], 0.0),
        ("Fn+PgUp (next page)", vec![FN, (6, 4)], 80.0),
        ("Fn+PgDn (prev page)", vec![FN, (6, 6)], 80.0),
        ("Fn+Enter (menu enter)", vec![FN, (3, 12)], 80.0),
        ("Fn+RS+Enter (menu back)", vec![FN, RS, (3, 12)], 80.0),
        ("Fn+RS+PgUp (screen brighter)", vec![FN, RS, (6, 4)], 80.0),
        ("Fn+RS+PgDn (screen dimmer)", vec![FN, RS, (6, 6)], 80.0),
        ("Fn+Calc (calculator)", vec![FN, (7, 12)], 80.0),
        ("Fn+Calc again", vec![FN, (7, 12)], 80.0),
        ("Fn+Del (screen off)", vec![FN, (2, 12)], 80.0),
        ("Fn+Del (screen on)", vec![FN, (2, 12)], 80.0),
        ("Fn+knob press (screen off)", vec![FN, (6, 9)], 80.0),
        ("Fn+knob press (screen on)", vec![FN, (6, 9)], 80.0),
        ("Fn+F13 (restart screen)", vec![FN, (7, 9)], 80.0),
        ("4 s after restart", vec![], 0.0),
        ("Fn+RS+PgDn x3 (dimmer)", vec![FN, RS, (6, 6)], 80.0),
        ("Fn+RS+PgDn", vec![FN, RS, (6, 6)], 80.0),
        ("Fn+RS+PgUp (brighter)", vec![FN, RS, (6, 4)], 80.0),
    ];
    for (i, (name, keys, hold)) in tests.iter().enumerate() {
        let px0 = r.sc.board.panel.pixels_written;
        let cmds0 = r.sc.board.panel.cmd_stats.clone();
        let log0 = r.sc.log_lines.len();
        let regs0 = r.sc.board.regs.clone();
        if let Some(&(99, dir)) = keys.first() {
            r.kb.key(5, 10, true); r.step(30.0);
            r.kb.knob(if dir == 1 { 1 } else { -1 }, 2.0); r.step(60.0);
            r.kb.key(5, 10, false); r.step(30.0);
        } else if !keys.is_empty() { r.combo(keys, *hold); }
        r.step(2500.0);
        let p = &r.sc.board.panel;
        let newcmds: Vec<String> = p.cmd_stats.iter().filter(|(k, v)| cmds0.get(k).map(|o| o.0) != Some(v.0) && !matches!(**k, 0x2a | 0x2b | 0x2c)).map(|(k, v)| format!("{k:02x}x{}", v.0 - cmds0.get(k).map(|o| o.0).unwrap_or(0))).collect();
        let logs: Vec<&String> = r.sc.log_lines[log0..].iter().filter(|l| !l.contains("eeprom") && !l.contains("FLASH_")).take(6).collect();
        println!("== {name}: pixels drawn {} | backlight {:.0}% | resets {} | panel cmds {:?} | halted {:?}\n   screen log: {:?}", p.pixels_written - px0, r.sc.board.backlight() * 100.0, r.sc.resets, newcmds, r.sc.halted, logs);
        if std::env::var("REGDIFF").is_ok() {
            let mut d: Vec<String> = r.sc.board.regs.iter().filter(|(k, v)| regs0.get(*k) != Some(*v) && !(0x4000_0800..0x4000_0a00).contains(*k) && !(0x4004_4800..0x4004_4900).contains(*k) && !(0x4000_b000..0x4000_c100).contains(*k)).map(|(k, v)| format!("{k:08x}:{:x}>{v:x}", regs0.get(k).unwrap_or(&0))).collect();
            d.sort();
            println!("   reg changes: {}", d.join(" "));
        }
        let png = nd104_kbemu::panel::png(320, 172, &p.visible_rgb(320, 172));
        std::fs::write(format!("{out}/{i:02}.png"), png).ok();
        if r.sc.halted.is_some() { break; }
        if std::env::var("ONLY_KNOB").is_ok() && i >= 3 { break; }
    }
}

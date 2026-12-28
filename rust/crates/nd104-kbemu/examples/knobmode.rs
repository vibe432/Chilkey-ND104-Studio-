//! screen-keys-knob: who gets the knob and Calc. Screen mode (default) -> only 0x3A frames to the screen; Calc + knob
//! press together -> computer mode -> only consumer reports to the computer; survives a power cycle; switches back.
//! usage: knobmode <keyboard.bin>
use nd104_kbemu::session::Session;
fn frames(t: &[u8]) -> Vec<Vec<u8>> { let mut v = vec![]; let mut i = 0;
    while i + 4 < t.len() { if t[i] == 0xA5 && t[i + 1] == 0x3A { let n = t[i + 3] as usize; v.push(t[i..(i + 5 + n).min(t.len())].to_vec()); i += 5 + n; } else { i += 1; } } v }
fn consumer(s: &mut Session) -> Vec<u16> {
    let mut out = vec![];
    for ep in 0..8 { for r in s.take_reports(ep) { if r.len() >= 3 && r[0] == 4 { out.push(r[1] as u16 | (r[2] as u16) << 8); } } }
    out
}
struct T { ok: u32, bad: u32 }
impl T { fn check(&mut self, c: bool, what: &str) { if c { self.ok += 1; println!("  PASS  {what}"); } else { self.bad += 1; println!("  FAIL  {what}"); } } }
fn act(s: &mut Session, f: &dyn Fn(&mut Session)) -> (usize, Vec<u16>) {
    consumer(s); let t0 = s.m.board.uart_tx[1].len();
    f(s); s.run_ms(150.0);
    (frames(&s.m.board.uart_tx[1][t0..]).len(), consumer(s))
}
fn mode(s: &mut Session) -> u16 { let r = s.via(&[4, 5, 7, 0]).unwrap_or_default(); if r.len() >= 6 { (r[4] as u16) << 8 | r[5] as u16 } else { 0xFFFF } }
fn main() {
    let f = std::env::args().nth(1).expect("keyboard .bin");
    let mut s = Session::used(&std::fs::read(&f).unwrap(), 80);
    s.boot(6000.0).unwrap(); s.run_ms(500.0);
    let mut t = T { ok: 0, bad: 0 };
    let turn_r = |s: &mut Session| { s.knob(1, 3.0); s.run_ms(80.0); };
    let turn_l = |s: &mut Session| { s.knob(-1, 3.0); s.run_ms(80.0); };
    let press = |s: &mut Session| { s.key(6, 9, true); s.run_ms(40.0); s.key(6, 9, false); s.run_ms(80.0); };
    let calc = |s: &mut Session| { s.key(7, 12, true); s.run_ms(40.0); s.key(7, 12, false); s.run_ms(80.0); };
    let both = |s: &mut Session| { s.key(7, 12, true); s.run_ms(60.0); s.key(6, 9, true); s.run_ms(60.0); s.key(6, 9, false); s.run_ms(40.0); s.key(7, 12, false); s.run_ms(80.0); };
    let both_rev = |s: &mut Session| { s.key(6, 9, true); s.run_ms(60.0); s.key(7, 12, true); s.run_ms(60.0); s.key(6, 9, false); s.run_ms(40.0); s.key(7, 12, false); s.run_ms(80.0); };
    let letter = |s: &mut Session| { s.key(3, 1, true); s.run_ms(40.0); s.key(3, 1, false); s.run_ms(80.0); };
    let screen_mode = |s: &mut Session, t: &mut T, tag: &str| {
        for (n, a) in [("knob right", &turn_r as &dyn Fn(&mut Session)), ("knob left", &turn_l), ("knob press", &press), ("Calc", &calc)] {
            let (fr, rep) = act(s, a);
            t.check(fr >= 1 && rep.iter().all(|&u| u == 0), &format!("{tag}: {n} -> screen only ({fr} frames, computer got {rep:x?})"));
        }
    };
    let computer_mode = |s: &mut Session, t: &mut T, tag: &str| {
        for (n, a, u) in [("knob right", &turn_r as &dyn Fn(&mut Session), 0xe9u16), ("knob left", &turn_l, 0xea), ("knob press", &press, 0xe2), ("Calc", &calc, 0x192)] {
            let (fr, rep) = act(s, a);
            t.check(fr == 0 && rep.first() == Some(&u) && rep.last() == Some(&0), &format!("{tag}: {n} -> computer only ({fr} frames, computer got {rep:x?})"));
        }
    };
    println!("mode slot at start: {:04x}", mode(&mut s));
    t.check(mode(&mut s) == 0, "a fresh keyboard starts in screen mode");
    screen_mode(&mut s, &mut t, "screen mode");
    // the official "typed keys on screen" setting gates every key to the screen: screen mode must still reach it
    s.key(5, 10, true); s.run_ms(30.0); s.key(4, 11, true); s.run_ms(30.0); s.key(2, 12, true); s.run_ms(60.0);
    s.key(2, 12, false); s.key(4, 11, false); s.key(5, 10, false); s.run_ms(500.0);
    println!("  typed-keys setting now {:02x}", s.m.board.flash[0x70051]);
    screen_mode(&mut s, &mut t, "typed keys switched");
    s.key(5, 10, true); s.run_ms(30.0); s.key(4, 11, true); s.run_ms(30.0); s.key(2, 12, true); s.run_ms(60.0);
    s.key(2, 12, false); s.key(4, 11, false); s.key(5, 10, false); s.run_ms(500.0);
    println!("  typed-keys setting back to {:02x}", s.m.board.flash[0x70051]);
    let (fr, rep) = act(&mut s, &letter);
    t.check(rep.is_empty(), &format!("letter A unchanged ({fr} frames, no consumer report)"));
    let (fr, rep) = act(&mut s, &both);
    t.check(fr == 0 && rep.iter().all(|&u| u == 0), &format!("Calc + knob press: nothing sent ({fr} frames, {rep:x?})"));
    t.check(mode(&mut s) != 0, &format!("... switched to computer mode (slot {:04x})", mode(&mut s)));
    computer_mode(&mut s, &mut t, "computer mode");
    s.run_ms(3000.0);                                     // let the keymap save land in flash
    let flash = s.m.board.flash.clone();
    let mut s = Session::from_flash(flash); s.boot(6000.0).unwrap(); s.run_ms(500.0);
    t.check(mode(&mut s) != 0, "computer mode survives a power cycle");
    computer_mode(&mut s, &mut t, "after power cycle");
    let (fr, rep) = act(&mut s, &both_rev);
    t.check(fr == 0 && rep.iter().all(|&u| u == 0), &format!("knob press + Calc (other order): nothing sent ({fr} frames, {rep:x?})"));
    t.check(mode(&mut s) == 0, "... back to screen mode");
    screen_mode(&mut s, &mut t, "screen mode again");
    // the screen sets the mode over the bridge (VIA 05 on the same slot): the keyboard follows at once
    s.via(&[5, 5, 7, 0, 0, 1]);
    computer_mode(&mut s, &mut t, "set by configurator");
    s.via(&[5, 5, 7, 0, 0, 0]);
    screen_mode(&mut s, &mut t, "cleared by configurator");
    t.check(s.m.halted.is_none(), "keyboard still running");
    println!("{} passed, {} failed", t.ok, t.bad);
}

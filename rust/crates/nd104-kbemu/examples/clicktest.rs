// Click through the emulator's real mouse handling, headless: Fn then each Fn key, one at a time, and check
// the key events the emulated keyboard gets. Also: press-and-hold, and a Shift + Shift + B combination.
use eframe::egui;
use nd104_kbemu::gui::{EmuOptions, EmuPanel};
use nd104_kbemu::nd104::{legend, LAYER0, LAYER1, LAYER2};
use std::time::Duration;

struct H { ctx: egui::Context, t: f64, panel: EmuPanel }
impl H {
    fn frame(&mut self, ev: Vec<egui::Event>) {
        self.t += 0.016;
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1000.0))), events: ev, time: Some(self.t), ..Default::default() };
        let p = &mut self.panel;
        let _ = self.ctx.run(input, |ctx| { egui::CentralPanel::default().show(ctx, |ui| p.ui(ui)); });
        std::thread::sleep(Duration::from_millis(16));
    }
    fn at(&self, rc: (usize, usize)) -> egui::Pos2 { self.panel.key_rects.iter().find(|k| k.0 == rc).map(|k| k.1.center()).expect("key drawn") }
    fn click(&mut self, rc: (usize, usize), hold_ms: u64) {
        let p = self.at(rc);
        let b = |pressed| egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        self.frame(vec![egui::Event::PointerMoved(p)]);
        self.frame(vec![b(true)]);
        for _ in 0..(hold_ms / 16) { self.frame(vec![]); }
        self.frame(vec![b(false)]);
        self.frame(vec![]);
    }
    fn log(&mut self) -> Vec<(usize, usize, bool)> { std::mem::take(self.panel.key_log.as_mut().unwrap()) }
}

fn name(l: &[(usize, usize, bool)]) -> String { l.iter().map(|(r, c, d)| format!("{}{}", legend(*r, *c), if *d { "↓" } else { "↑" })).collect::<Vec<_>>().join(" ") }

fn main() {
    let mut panel = EmuPanel::try_new(EmuOptions { keyboard_fw: None, screen_mcu: None, screen_ui: None, ..Default::default() }).expect("emulator");
    panel.key_log = Some(vec![]);
    let mut h = H { ctx: egui::Context::default(), t: 0.0, panel };
    for _ in 0..20 { h.frame(vec![]); }
    h.log();
    let fnk = (5usize, 10usize);
    let drawn: Vec<(usize, usize)> = h.panel.key_rects.iter().map(|k| k.0).collect();
    let (mut ok, mut bad) = (0, 0);
    for r in 0..8 { for c in 0..16 {
        let k1 = LAYER1[r][c];
        if !(k1 > 1 && k1 != LAYER0[r][c] && !(0x5200..0x5300).contains(&k1)) || (r, c) == fnk || !drawn.contains(&(r, c)) { continue; }
        h.click(fnk, 80);
        h.click((r, c), 80);
        let l = h.log();
        let want = if (r, c) == (6, 9) { vec![(fnk.0, fnk.1, true), (6, 9, true), (fnk.0, fnk.1, false)] }   // the knob: a press event
                   else { vec![(fnk.0, fnk.1, true), (r, c, true), (r, c, false), (fnk.0, fnk.1, false)] };
        if l == want { ok += 1; println!("ok    Fn + {:<8} {}", legend(r, c), name(&l)); } else { bad += 1; println!("WRONG Fn + {:<8} {}", legend(r, c), name(&l)); }
    } }
    // purple: Fn, Right Shift, then the key
    let rs = (4usize, 11usize);
    for r in 0..8 { for c in 0..16 {
        let (k1, k2) = (LAYER1[r][c], LAYER2[r][c]);
        if !(k2 > 1 && k2 != k1) || (r, c) == fnk || (r, c) == rs || !drawn.contains(&(r, c)) { continue; }
        h.click(fnk, 80); h.click(rs, 80); h.click((r, c), 80);
        let l = h.log();
        let want = if (r, c) == (6, 9) { vec![(fnk.0, fnk.1, true), (rs.0, rs.1, true), (6, 9, true), (fnk.0, fnk.1, false), (rs.0, rs.1, false)] }
                   else { vec![(fnk.0, fnk.1, true), (rs.0, rs.1, true), (r, c, true), (r, c, false)] };
        let same = l.len() == want.len() + if (r, c) == (6, 9) { 0 } else { 2 } && l.starts_with(&want) && l.iter().filter(|e| !e.2).count() >= 2;
        if same { ok += 1; println!("ok    Fn + RShift + {:<6} {}", legend(r, c), name(&l)); } else { bad += 1; println!("WRONG Fn + RShift + {:<6} {}", legend(r, c), name(&l)); }
    } }
    // press and hold: Fn, then hold Q 0.7 s -> Q stays held; clicking Q lets go of Q and Fn
    h.click(fnk, 80); h.click((2, 1), 700);
    let held = h.log();
    h.click((2, 1), 80);
    let after = h.log();
    println!("hold  Fn + Q held: {}  | then click Q: {}", name(&held), name(&after));
    // a modifier pressed and held stays held across several keys
    h.click(fnk, 700); h.click((2, 10), 80); h.click((3, 10), 80); h.click(fnk, 80);
    println!("hold  Fn held for P and ; : {}", name(&h.log()));
    // without Fn: Left Shift, Right Shift (clicked once each), then B = update mode
    h.click((4, 0), 80); h.click((4, 11), 80); h.click((1, 5), 80);
    println!("plain LShift + RShift + B: {}", name(&h.log()));
    println!("{ok} Fn keys OK, {bad} wrong");
}

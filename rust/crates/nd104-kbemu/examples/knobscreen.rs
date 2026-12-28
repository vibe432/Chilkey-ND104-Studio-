//! Knob and Calc driving the screen with the computer off: map them (VIA, stored on the keyboard) to the official
//! own screen keys, unplug everything, turn / press, and record what reaches the screen and the PC.
use nd104_kbemu::session::Session;
fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ") }
fn screen_buttons(t: &[u8]) -> Vec<String> {
    let mut v = vec![]; let mut i = 0;
    while i + 4 < t.len() { if t[i] == 0xA5 && t[i + 1] != 0x35 { let n = t[i + 3] as usize; v.push(hex(&t[i..(i + 5 + n).min(t.len())])); i += 5 + n; } else { i += 1; } }
    v
}
fn main() {
    let fw = std::env::args().nth(1).unwrap_or(nd104_kbemu::fwpaths::stock());
    let mut s = Session::new(&std::fs::read(&fw).unwrap());
    s.boot(6000.0).unwrap(); s.run_ms(300.0);
    // stored settings: layer 0 knob = Page-/Page+, knob press (r6c9) = LCD enter, Calc (r7c12) = LCD back
    // Fn layer (1) knob = volume, so volume is still there with Fn
    for (l, cw, ccw) in [(0u8, 0x7E0Fu16, 0x7E10u16), (1, 0x00A9, 0x00AA)] {
        s.via(&[0x15, l, 0, 1, (cw >> 8) as u8, cw as u8]); s.via(&[0x15, l, 0, 0, (ccw >> 8) as u8, ccw as u8]);
    }
    s.via(&[0x05, 0, 6, 9, 0x7E, 0x17]); s.via(&[0x05, 0, 7, 12, 0x7E, 0x16]);
    println!("stored: knob cw {:02x?} ccw {:02x?}", &s.via(&[0x14, 0, 0, 1]).unwrap()[4..6], &s.via(&[0x14, 0, 0, 0]).unwrap()[4..6]);
    // computer off: no cable, no wireless link; keyboard on battery
    s.set_battery(80); s.set_cable(false); s.run_ms(1500.0);
    for ep in 1..=4 { s.take_reports(ep); }
    let acts: Vec<(&str, Box<dyn Fn(&mut Session)>)> = vec![
        ("knob turn right x1", Box::new(|s: &mut Session| { s.knob(1, 3.0); s.run_ms(80.0); })),
        ("knob turn right x1", Box::new(|s: &mut Session| { s.knob(1, 3.0); s.run_ms(80.0); })),
        ("knob turn left x1", Box::new(|s: &mut Session| { s.knob(-1, 3.0); s.run_ms(80.0); })),
        ("knob press", Box::new(|s: &mut Session| { s.key(6, 9, true); s.run_ms(40.0); s.key(6, 9, false); s.run_ms(80.0); })),
        ("Calc key", Box::new(|s: &mut Session| { s.key(7, 12, true); s.run_ms(40.0); s.key(7, 12, false); s.run_ms(80.0); })),
        ("Fn + knob right (volume?)", Box::new(|s: &mut Session| { s.key(5, 10, true); s.run_ms(30.0); s.knob(1, 3.0); s.run_ms(60.0); s.key(5, 10, false); s.run_ms(80.0); })),
    ];
    for (n, a) in acts {
        let t0 = s.m.board.uart_tx[1].len();
        a(&mut s);
        let t = s.m.board.uart_tx[1][t0..].to_vec();
        let host: usize = (1..=4).map(|ep| s.take_reports(ep).len()).sum();
        println!("{n:<28} -> screen {:?}  | to PC: {host} reports", screen_buttons(&t));
    }
    let air = s.m.air_out.len();
    println!("radio messages queued: {air}; still running: {}", s.m.halted.is_none());
}

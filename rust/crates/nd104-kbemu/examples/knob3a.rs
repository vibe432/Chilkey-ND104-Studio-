//! Stock keymap, computer off: what does the screen get from the knob, its press and Calc? With "typed keys on screen" off and on.
use nd104_kbemu::session::Session;
fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ") }
fn frames(t: &[u8]) -> Vec<String> { let mut v = vec![]; let mut i = 0;
    while i + 4 < t.len() { if t[i] == 0xA5 && t[i + 1] != 0x35 { let n = t[i + 3] as usize; v.push(hex(&t[i..(i + 5 + n).min(t.len())])); i += 5 + n; } else { i += 1; } } v }
fn main() {
    for usb in [false, true] {
    for disp in [false, true] {
        let mut s = Session::new(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap());
        s.boot(6000.0).unwrap(); s.run_ms(300.0);
        let st = |s: &mut Session| s.m.board.flash[0x70051] ;
        if disp != (st(&mut s) != 0) { s.key(5, 10, true); s.run_ms(30.0); s.key(4, 11, true); s.run_ms(30.0); s.key(2, 12, true); s.run_ms(60.0); s.key(2, 12, false); s.key(4, 11, false); s.key(5, 10, false); s.run_ms(500.0); }
        if !usb { s.set_battery(80); s.set_cable(false); s.run_ms(1500.0); }
        println!("== {} , typed-keys display {} (setting byte {:02x})", if usb { "PC on (USB)" } else { "PC off" }, if disp { "ON" } else { "off" }, st(&mut s));
        let acts: Vec<(&str, Box<dyn Fn(&mut Session)>)> = vec![
            ("knob right", Box::new(|s: &mut Session| { s.knob(1, 3.0); s.run_ms(80.0); })),
            ("knob left", Box::new(|s: &mut Session| { s.knob(-1, 3.0); s.run_ms(80.0); })),
            ("knob press", Box::new(|s: &mut Session| { s.key(6, 9, true); s.run_ms(40.0); s.key(6, 9, false); s.run_ms(80.0); })),
            ("Calc key", Box::new(|s: &mut Session| { s.key(7, 12, true); s.run_ms(40.0); s.key(7, 12, false); s.run_ms(80.0); })),
            ("letter A", Box::new(|s: &mut Session| { s.key(3, 1, true); s.run_ms(40.0); s.key(3, 1, false); s.run_ms(80.0); })),
        ];
        for (n, a) in acts { let t0 = s.m.board.uart_tx[1].len(); a(&mut s); let t = s.m.board.uart_tx[1][t0..].to_vec(); println!("   {n:<12} -> {:?}", frames(&t)); }
    }}
}

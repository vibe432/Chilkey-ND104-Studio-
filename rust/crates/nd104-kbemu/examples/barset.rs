//! barset: the light bar and the strips underneath follow the underglow's own settings (VIA channel 2), not the keys'
//! (channel 3). Checks what Studio's Keyboard page relies on: the keys' colour leaves them alone, their own colour and
//! brightness reach all 15 LEDs, off is off, and a saved choice survives a power-off.
use nd104_kbemu::session::Session;
fn main() {
    let path = std::env::args().nth(1).unwrap_or(format!("{}/../../../keyboard-firmware/mods/VN001_V3.0.14_screen-keys-knob-bt.bin", env!("CARGO_MANIFEST_DIR")));
    let img = std::fs::read(path).unwrap();
    let mut bad = 0;
    let mut check = |ok: bool, what: String| { if !ok { bad += 1; } println!("{} {what}", if ok { "PASS" } else { "FAIL" }); };
    for charge in [100, 50] {
        let mut s = Session::used(&img, charge);
        s.boot(6000.0).unwrap(); s.run_ms(500.0);
        let bar = |s: &Session| s.m.board.led_frame().unwrap_or_default().get(115..130).map(|f| f.to_vec()).unwrap_or_default();
        println!("== battery {charge} %, underglow effect after start {:?}", s.via(&[8, 2, 2]).map(|r| r[3]));
        s.via(&[7, 2, 2, 7]); s.via(&[7, 2, 1, 255]);
        s.via(&[7, 3, 2, 1]); s.via(&[7, 3, 1, 255]); s.via(&[7, 3, 4, 0, 255]); s.run_ms(500.0);
        let a = bar(&s); s.run_ms(3000.0); let b = bar(&s);
        check(a != b, format!("keys set to solid red: the underglow keeps shifting colours ({:?} -> {:?})", a[0], b[0]));
        for (name, hue, main) in [("red", 0u8, 0usize), ("green", 85, 1), ("blue", 170, 2)] {
            s.via(&[7, 2, 2, 1]); s.via(&[7, 2, 4, hue, 255]); s.run_ms(500.0);
            let a = bar(&s); s.run_ms(3000.0); let b = bar(&s);
            let good = a.len() == 15 && a == b && a.iter().all(|c| c[main] > 10 && (0..3).all(|k| k == main || c[k] <= 3));
            check(good, format!("underglow solid {name}: all 15 LEDs {:?}, steady", a.first()));
        }
        let full = bar(&s)[0][2]; s.via(&[7, 2, 1, 60]); s.run_ms(500.0); let dim = bar(&s)[0][2];
        check(dim > 0 && dim < full, format!("underglow brightness: {full} -> {dim}"));
        s.via(&[7, 2, 2, 0]); s.run_ms(500.0);
        check(bar(&s).iter().all(|c| *c == [0; 3]), "underglow off: all dark".into());
        s.via(&[7, 2, 2, 1]); s.via(&[7, 2, 1, 255]); s.via(&[7, 2, 4, 85, 255]); s.via(&[9, 2]); s.run_ms(1500.0);
        let mut s = Session::from_flash(s.m.board.flash.clone()); s.set_battery(charge); s.boot(6000.0).unwrap(); s.run_ms(800.0);
        let c = bar(&s)[0];
        check(c[1] > 10 && c[0] <= 3 && c[2] <= 3, format!("saved, then power off and on: still green {c:?}"));
    }
    if bad > 0 { eprintln!("{bad} failed"); std::process::exit(1); }
}

//! The user's own lighting designs (~/.config/nd104/lighting_effects.json), built and checked exactly like Studio's
//! Effects page "Install" does it, but without flashing: build on the screen-keys-knob firmware, run the emulator
//! flash simulation from the keyboard's current firmware, then select every custom effect over VIA and compare each
//! LED with the reference renderer. Writes the image to $TMP/fx-user.bin (run kbcheck on it too).
use nd104_kbemu::customfx::{self, Design, Target};
use nd104_kbemu::session::Session;
fn main() {
    let h = std::env::var("HOME").unwrap();
    let designs: Vec<Design> = serde_json::from_str(&std::fs::read_to_string(format!("{h}/.config/nd104/lighting_effects.json")).unwrap()).unwrap();
    let base = std::fs::read(format!("{h}/nd104/keyboard-firmware/mods/VN001_V3.0.14_screen-keys-knob-bt.bin")).unwrap();
    let cur = std::fs::read(format!("{h}/.config/nd104/firmware/keyboard-bridge.bin")).unwrap();
    let keys: Vec<_> = designs.iter().filter(|d| d.target == Target::Keys).map(|d| d.compile()).collect();
    let bar: Vec<_> = designs.iter().filter(|d| d.target == Target::Underglow).map(|d| d.compile()).collect();
    for d in &designs { println!("design {:?}: {:?} {:?}", d.name, d.target, d.pattern); }
    let img = customfx::build(&base, &keys, &bar).expect("build");
    let out = std::env::temp_dir().join("fx-user.bin");
    std::fs::write(&out, &img).unwrap();
    println!("image {} bytes -> {}, effects {:?}, space {} bytes", img.len(), out.display(), customfx::count(&img), customfx::space(&keys, &bar));
    let mut running = Session::new(&cur);
    let (rep, after) = nd104_kbemu::flash::simulate(&mut running, &img, "lighting effects", &mut |l| if l.starts_with("FAIL") || l.starts_with("==") { println!("  {l}") });
    println!("flash simulation: {}", if rep.safe { "SAFE" } else { "NOT SAFE" });
    let _ = after;
    let mut s = Session::used(&img, 100);     // a fresh keyboard on the cable, like cfxtest (the flashed one keeps old saved settings)
    let (mut pass, mut fail) = (0, 0);
    s.boot(6000.0).ok(); s.run_ms(300.0);
    s.via(&[7, 3, 1, 255]); s.via(&[7, 3, 3, 128]); s.via(&[7, 2, 1, 255]); s.via(&[7, 2, 3, 128]); s.via(&[7, 2, 2, 1]);
    let mut check = |s: &mut Session, what: String, fx: &customfx::FxData, first: usize, v: u8, sp: u8, hue: u8| {
        s.run_ms(500.0);
        let frame = s.m.board.led_frame().unwrap_or_default();
        let now = s.m.call(0x2000fa8a, &[], 100_000).unwrap_or(0);
        let mut best = (u32::MAX, 0u32);
        for back in 0..60u32 {
            let r = customfx::render(fx, now.saturating_sub(back), v, sp, hue);
            let err: u32 = r.iter().enumerate().map(|(j, c)| { let w = customfx::on_usb(*c); let f = frame.get(first + j).copied().unwrap_or([0; 3]);
                (0..3).map(|k| (w[k] as i32 - f[k] as i32).unsigned_abs()).max().unwrap() }).max().unwrap();
            if err < best.0 { best = (err, back); }
        }
        let lit = frame.iter().skip(first).take(fx.cplace.len()).filter(|c| c.iter().any(|&x| x > 3)).count();
        let ok = best.0 <= 1 && lit > 0;
        if ok { pass += 1 } else { fail += 1 }
        println!("  {} {what}: max LED error {} (frame {} ms before), {lit}/{} lit", if ok { "PASS" } else { "FAIL" }, best.0, best.1, fx.cplace.len());
    };
    let names: Vec<&str> = designs.iter().filter(|d| d.target == Target::Keys).map(|d| d.name.as_str()).collect();
    for (i, fx) in keys.iter().enumerate() {
        s.via(&[7, 3, 2, 51 + i as u8]);
        check(&mut s, format!("key effect {} '{}'", 51 + i, names[i]), fx, 0, 255, 128, 0);
    }
    let bnames: Vec<&str> = designs.iter().filter(|d| d.target == Target::Underglow).map(|d| d.name.as_str()).collect();
    for (i, fx) in bar.iter().enumerate() {
        s.via(&[7, 2, 2, 44 + i as u8]);
        check(&mut s, format!("underglow effect {} '{}'", 44 + i, bnames[i]), fx, 115, 180, 128, 0);   // (the light bar tops out at 180, as in cfxtest)
    }
    println!("{pass} passed, {fail} failed");
    if !rep.safe || fail > 0 { std::process::exit(1) }
}

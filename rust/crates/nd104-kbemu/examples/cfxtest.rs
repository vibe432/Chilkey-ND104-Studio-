//! custom-fx end-to-end in the emulator: build screen-keys-knob + player + the presets (+ a painted key effect), then
//! every custom key and underglow effect is selected over VIA and each LED is compared with the reference renderer
//! (customfx::render at the firmware's own ms), Fn + ] steps into / out of them, bar stepping, battery dimming.
use nd104_kbemu::customfx::{self, Design, Pattern, Target};
use nd104_kbemu::session::Session;
fn mark(pf: &std::cell::Cell<(u32, u32)>, ok: bool) -> &'static str { let (p, f) = pf.get(); pf.set(if ok { (p + 1, f) } else { (p, f + 1) }); if ok { "PASS" } else { "FAIL" } }
fn main() {
    let base = std::fs::read(std::env::args().nth(1).unwrap_or(format!("{}/nd104/keyboard-firmware/mods/VN001_V3.0.14_screen-keys-knob-bt.bin", std::env::var("HOME").unwrap()))).unwrap();
    let mut ds: Vec<Design> = customfx::presets();
    let mut paint = Design { name: "paint".into(), pattern: Pattern::Paint, ..Design::default() };
    paint.paint = (0..115).map(|i| [(i * 37 % 256) as u8, (i * 91 % 256) as u8, (255 - i * 13 % 256) as u8]).collect();
    ds.insert(0, paint);
    let keys: Vec<_> = ds.iter().filter(|d| d.target == Target::Keys).map(|d| d.compile()).collect();
    let bar: Vec<_> = ds.iter().filter(|d| d.target == Target::Underglow).map(|d| d.compile()).collect();
    let img = customfx::build(&base, &keys, &bar).expect("build");
    let img2 = customfx::build(&img, &keys[..3], &bar[..1]).expect("rebuild from a custom build");
    assert_eq!(customfx::count(&img2), Some((3, 1)));
    std::fs::write(std::env::temp_dir().join("cfx-test.bin"), &img).unwrap();
    println!("image {} bytes, effects {:?}, space {} bytes", img.len(), customfx::count(&img), customfx::space(&keys, &bar));
    let mut s = Session::used(&img, 100);
    s.boot(6000.0).unwrap(); s.run_ms(300.0);
    s.via(&[7, 3, 1, 255]); s.via(&[7, 3, 3, 128]); s.via(&[7, 2, 1, 255]); s.via(&[7, 2, 3, 128]); s.via(&[7, 2, 2, 1]);
        let pf = std::cell::Cell::new((0u32, 0u32));
    let check = |s: &mut Session, what: String, fx: &customfx::FxData, first: usize, v: u8, sp: u8, hue: u8| {
        s.run_ms(500.0);
        let frame = s.m.board.led_frame().unwrap_or_default();
        let now = s.m.call(0x2000fa8a, &[], 100_000).unwrap_or(0);
        // the frame on the LEDs was rendered a little earlier than "now": best match within 60 ms
        let mut best = (u32::MAX, 0u32);
        for back in 0..60u32 {
            let r = customfx::render(fx, now.saturating_sub(back), v, sp, hue);
            let err: u32 = r.iter().enumerate().map(|(j, c)| { let w = customfx::on_usb(*c); let f = frame.get(first + j).copied().unwrap_or([0; 3]);
                (0..3).map(|k| (w[k] as i32 - f[k] as i32).unsigned_abs()).max().unwrap() }).max().unwrap();
            if err < best.0 { best = (err, back); }
        }
        let lit = frame.iter().skip(first).take(fx.cplace.len()).filter(|c| c.iter().any(|&x| x > 3)).count();
        let ok = best.0 <= 1 && lit > 0;
        let (p, f) = pf.get(); pf.set(if ok { (p + 1, f) } else { (p, f + 1) });
        println!("{} {what}: max LED error {} (frame {} ms before), {lit}/{} lit", if ok { "PASS" } else { "FAIL" }, best.0, best.1, fx.cplace.len());
    };
    for (k, fx) in keys.iter().enumerate() {
        let n = customfx::KEYS_FIRST + k as u8;
        s.via(&[7, 3, 2, n]);
        let got = s.via(&[8, 3, 2]).unwrap()[3];
        let name = &ds.iter().filter(|d| d.target == Target::Keys).nth(k).unwrap().name;
        if got != n { println!("FAIL key effect {n} not kept (got {got})"); { let (p, f) = pf.get(); pf.set((p, f + 1)); } continue; }
        check(&mut s, format!("key effect {n} {name}"), fx, 0, 254, 128, 0);
    }
    // brightness + speed + hue settings apply
    s.via(&[7, 3, 2, customfx::KEYS_FIRST + 1]); s.via(&[7, 3, 1, 128]); s.via(&[7, 3, 3, 30]);
    check(&mut s, "key effect 52 at brightness 128 speed 30".into(), &keys[1], 0, 127, 30, 0);
    s.via(&[7, 3, 1, 255]); s.via(&[7, 3, 3, 128]);
    // one past the last: the keyboard keeps its last effect (VIA set is clamped like the stock ones)
    let last = customfx::KEYS_FIRST - 1 + keys.len() as u8;
    s.via(&[7, 3, 2, last + 1]); let got = s.via(&[8, 3, 2]).unwrap()[3];
    println!("{} set {} -> {got} (clamped to the last, {last})", mark(&pf, got == last), last + 1);
    // Fn + ] (Fn r5c10, ] r6c10) and Fn + RShift (r4c11) + ] for the underglow: into ours after the official ones, and wrapping
    let step = |s: &mut Session, shift: bool| {
        s.key(5, 10, true); s.run_ms(20.0); if shift { s.key(4, 11, true); s.run_ms(20.0); }
        s.key(6, 10, true); s.run_ms(40.0); s.key(6, 10, false); s.run_ms(20.0);
        if shift { s.key(4, 11, false); } s.key(5, 10, false); s.run_ms(80.0);
    };
    let lastbar = customfx::BAR_FIRST - 1 + bar.len() as u8;
    for (ch, shift, from, want) in [(3u8, false, 50u8, 51u8), (3, false, last, 1), (2, true, 43, 44), (2, true, lastbar, 1)] {
        s.via(&[7, ch, 2, from]); s.run_ms(100.0);
        step(&mut s, shift);
        let got = s.via(&[8, ch, 2]).unwrap()[3];
        println!("{} {} from {from} -> {got} (want {want})", mark(&pf, got == want), if shift { "Fn+RShift+]" } else { "Fn+]" });
    }
    s.via(&[7, 3, 2, 13]);
    for (k, fx) in bar.iter().enumerate() {
        let n = customfx::BAR_FIRST + k as u8;
        s.via(&[7, 2, 2, n]);
        let got = s.via(&[8, 2, 2]).unwrap()[3];
        if got != n { println!("FAIL underglow effect {n} not kept (got {got})"); { let (p, f) = pf.get(); pf.set((p, f + 1)); } continue; }
        check(&mut s, format!("underglow effect {n}"), fx, 115, 180, 128, 0);
    }
    // key lights off (rgb matrix disabled): the underglow effect keeps running
    s.via(&[7, 2, 2, customfx::BAR_FIRST]); s.via(&[7, 3, 2, 0]);
    check(&mut s, "underglow with the key lights off".into(), &bar[0], 115, 180, 128, 0);
    // battery: the official dimming still applies (values = /8 instead of /3)
    s.via(&[7, 3, 2, customfx::KEYS_FIRST]); s.set_cable(false); s.run_ms(1500.0);
    let f = s.m.board.led_frame().unwrap_or_default();
    let mx = f.iter().take(115).flat_map(|c| c.iter()).copied().max().unwrap_or(0);
    println!("{} on battery: brightest key LED {mx} (USB max 85)", mark(&pf, mx > 0 && mx < 40));
    s.set_cable(true); s.run_ms(3000.0);
    // saved + power-off: the custom effect is still chosen after a restart
    s.via(&[7, 3, 2, customfx::KEYS_FIRST + 4]); s.via(&[7, 2, 2, customfx::BAR_FIRST + 2]); s.via(&[9, 3]); s.via(&[9, 2]); s.run_ms(1500.0);
    let mut s2 = Session::from_flash(s.m.board.flash.clone()); s2.set_battery(100); s2.boot(6000.0).unwrap(); s2.run_ms(800.0);
    let (k, b) = (s2.via(&[8, 3, 2]).unwrap()[3], s2.via(&[8, 2, 2]).unwrap()[3]);
    println!("{} after power-off: key effect {k} (want {}), underglow {b} (want {})", mark(&pf, k == customfx::KEYS_FIRST + 4 && b == customfx::BAR_FIRST + 2), customfx::KEYS_FIRST + 4, customfx::BAR_FIRST + 2);
    check(&mut s2, "after power-off, key effect plays".into(), &keys[4], 0, 254, 128, 0);
    println!("halted: {:?}", s.m.halted);
    let (pass, fail) = pf.get(); println!("== {pass} passed, {fail} failed");
}

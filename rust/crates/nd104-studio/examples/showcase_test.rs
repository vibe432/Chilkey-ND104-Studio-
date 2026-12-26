//! End-to-end test of Studio's Showcase page, without the window: the second emulator (profile "showcase", port
//! 47105) on the latest no-limits build, the running engine pointed at it (live data), every screen visited through
//! the engine, clock faces stepped, a recording made while navigating, pause, and the target put back.
//! usage: showcase_test <out dir>
use nd104_core::{config::{self, Config, FirmwareOptions}, device, firmware, remote};
use std::time::{Duration, Instant};
fn shot(p: &nd104_kbemu::gui::EmuPanel, dir: &std::path::Path, name: &str) {
    // a 1-frame recording is the panel's own picture path: use the screen log instead? simpler: the handle's PNG
    let f = p.handle().screen_png();
    std::fs::write(dir.join(format!("{name}.png")), f).unwrap();
}
fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    let (mut pass, mut fail) = (0, 0);
    let mut check = |ok: bool, what: &str| { println!("  {} {what}", if ok { "PASS" } else { "FAIL" }); if ok { pass += 1 } else { fail += 1 } };
    // 1. the latest no-limits build
    let mut o = FirmwareOptions::from_config(&Config::load());
    for (k, v) in o.features.iter_mut() { if k != "storage" { *v = true; } }
    for k in config::ORDER_CODES.iter().map(|c| c.0.to_string()) { if !o.order.contains(&k) { o.order.push(k); } }
    let fw = std::env::temp_dir().join("showcase-test.bin");
    let t = Instant::now();
    let b = firmware::build_unlimited(&firmware::official_path().unwrap(), &o, &fw, &mut |_| {});
    check(b.is_ok(), &format!("no-limits build with everything on ({:.0} s)", t.elapsed().as_secs_f32()));
    // 2. the flash guard: this file must never go to the real screen (refused before any update mode)
    let r = firmware::flash(&fw, false, &mut |_| {}, &mut |_| {}, &|| true);
    check(matches!(&r, Err(firmware::FlashError::Layout(m)) if m.contains("bigger")), &format!("real-screen install refuses it: {:?}", r.err().map(|e| e.to_string())));
    // 3. the second emulator, its own settings and port (a brand-new profile, like a first start)
    let _ = std::fs::remove_dir_all(nd104_kbemu::gui::profile_dir(Some("showcase-test")));
    let opts = nd104_kbemu::gui::EmuOptions {
        screen_mcu: Some(fw.display().to_string()), screen_ui: firmware::official_ui_path().ok().map(|p| p.display().to_string()),
        profile: Some("showcase-test".into()), port: Some(device::emu::SHOWCASE_PORT), ..Default::default() };
    let p = nd104_kbemu::gui::EmuPanel::try_new(opts).expect("showcase emulator");
    check(p.bridge.as_ref().map(|b| b.port) == Some(device::emu::SHOWCASE_PORT), "listens on the showcase port 47105");
    check(nd104_kbemu::gui::profile_dir(Some("showcase-test")).is_dir(), "has its own settings folder");
    std::thread::sleep(Duration::from_secs(14));
    check(p.screen_status().0.is_none() && p.screen_status().1 > 3, "the screen boots and draws");
    // 4. live data: point the running engine at it
    device::emu::set_target_showcase(true).unwrap();
    let t = Instant::now();
    let mut dated = false;
    while t.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_secs(3));
        let log = std::fs::read_to_string(nd104_core::paths::config_dir().join("engine.log")).unwrap_or_default();
        let tail: Vec<&str> = log.lines().rev().take(30).collect();
        if tail.iter().any(|l| l.contains("keyboard connected (emulator)")) && tail.iter().any(|l| l.contains("time synced")) { dated = true; break; }
    }
    check(dated, &format!("the engine found the showcase and synced the time ({:.0} s)", t.elapsed().as_secs_f32()));
    std::thread::sleep(Duration::from_secs(5));
    shot(&p, &dir, "00_clock_live");
    // 5. warm-up (the engine sends the pictures: pet, fish, album art, map), then record while visiting every screen
    let screens = ["clock", "weather", "radar", "nowplaying", "system", "drives", "wifi", "pomodoro", "notes", "pet", "tank",
                   "app_moon", "app_crypto", "app_agenda", "app_typing", "app_clipboard", "app_dice", "app_visualizer", "app_notify", "dvd", "settings", "image", "gif"];
    for s in screens.iter() { let _ = remote::send(&format!("goto {s}")); std::thread::sleep(Duration::from_millis(2500)); }
    std::thread::sleep(Duration::from_secs(60));
    let vid = dir.join("tour.mp4");
    p.record_start(vid.clone());
    let mut ok_goto = 0;
    for (i, s) in screens.iter().enumerate() {
        let r = remote::send(&format!("goto {s}")).unwrap_or_else(|e| format!("err {e}"));
        if r.starts_with("ok") { ok_goto += 1; } else { println!("     goto {s}: {r}"); }
        std::thread::sleep(Duration::from_millis(3500));
        shot(&p, &dir, &format!("{:02}_{s}", i + 1));
    }
    check(ok_goto == screens.len(), &format!("every screen reached through the engine ({ok_goto} of {})", screens.len()));
    // 6. clock faces through the link (as "Next clock face" does)
    let _ = remote::send("goto clock");
    std::thread::sleep(Duration::from_secs(2));
    let mut faces_ok = 0;
    for (n, (key, _, _)) in [("nixie", 0, 0), ("ufo", 0, 0), ("lava", 0, 0), ("skywriter", 0, 0)].iter().enumerate() {
        let idx = config::CLOCK_STYLES.iter().position(|k| k == key).unwrap() as u8;
        let r = device::Device::keyboard().ok().and_then(|kb| kb.np(&[30, idx, 0, 0, 0, 0]).ok().flatten());
        if r == Some(0xFE) { faces_ok += 1; }
        std::thread::sleep(Duration::from_secs(3));
        shot(&p, &dir, &format!("face_{n}_{key}"));
    }
    check(faces_ok == 4, &format!("clock faces switched over the link ({faces_ok} of 4)"));
    p.record_stop();
    let t = Instant::now();
    let mut res = None;
    while t.elapsed() < Duration::from_secs(120) && res.is_none() { std::thread::sleep(Duration::from_millis(300)); res = p.record_result(); }
    check(matches!(&res, Some(Ok(_))), &format!("recording finished: {res:?}"));
    // 7. pause: no frames while paused, and it comes back
    p.set_paused(true);
    std::thread::sleep(Duration::from_millis(500));
    let f0 = p.screen_status().1;
    std::thread::sleep(Duration::from_secs(3));
    check(p.screen_status().1 == f0, "paused: the screen stops");
    p.set_paused(false);
    std::thread::sleep(Duration::from_secs(3));
    check(p.screen_status().1 > f0, "resumed: the screen runs again");
    // 8. back to the real keyboard
    device::emu::set_target_showcase(false).unwrap();
    check(!device::emu::target_is_showcase(), "target back on the real keyboard");
    println!("== {pass} passed, {fail} failed");
    std::process::exit(if fail == 0 { 0 } else { 1 });
}

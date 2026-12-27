//! Can the showcase be navigated? Drives it exactly like the Showcase page buttons (EmuPanel calls) and checks that
//! the screen reacts: page keys (Fn + PgUp / PgDn), knob turn / press, Calc. usage: showcase_nav <screen.bin> <out dir>
use nd104_core::{device, firmware, protocol as p};
use std::time::Duration;
fn png(panel: &nd104_kbemu::gui::EmuPanel) -> Vec<u8> { panel.handle().screen_png() }
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dir = std::path::PathBuf::from(&a[2]);
    std::fs::create_dir_all(&dir).unwrap();
    let _ = std::fs::remove_dir_all(nd104_kbemu::gui::profile_dir(Some("navtest")));
    let opts = nd104_kbemu::gui::EmuOptions { screen_mcu: Some(a[1].clone()), screen_ui: firmware::official_ui_path().ok().map(|p| p.display().to_string()),
        profile: Some("navtest".into()), port: Some(device::emu::SHOWCASE_PORT), ..Default::default() };
    let mut panel = nd104_kbemu::gui::EmuPanel::try_new(opts).unwrap();
    device::emu::set_target_showcase(true).unwrap();      // live data, like the page
    std::thread::sleep(Duration::from_secs(18));
    // (asked up to 5 times: right after a switch the screen is busy drawing and may not answer)
    let page = || (0..5).find_map(|_| { let r = device::Device::keyboard().ok().and_then(|kb| p::current_page(&kb).ok().flatten()); if r.is_none() { std::thread::sleep(Duration::from_millis(400)); } r });
    let (mut pass, mut fail) = (0, 0);
    let mut step = |name: &str, ok: bool, info: String| { println!("  {} {name}: {info}", if ok { "PASS" } else { "FAIL" }); if ok { pass += 1 } else { fail += 1 } };
    let mut n = 0;
    let mut save = |panel: &nd104_kbemu::gui::EmuPanel, what: &str| { n += 1; std::fs::write(dir.join(format!("{n:02}_{what}.png")), png(panel)).unwrap(); };
    save(&panel, "start");
    // only the parts of the picture that don't move by themselves (rows y0..y1, all 320 columns)
    let crop = |png: &[u8], y0: usize, y1: usize| -> Vec<u8> { let im = image::load_from_memory(png).unwrap().to_rgb8(); let mut v = Vec::new(); for y in y0..y1 { for x in 0..320u32 { v.extend_from_slice(&im.get_pixel(x, y as u32).0); } } v };
    // 1. next / previous screen, as the page's Screen buttons and the arrow keys do (through the engine)
    let start_rows = crop(&png(&panel), 120, 172);
    let p0 = page();
    let r = nd104_core::remote::send("next"); std::thread::sleep(Duration::from_secs(3));
    let p1 = page(); save(&panel, "next");
    step("Screen ▶", p1.is_some() && p1 != p0, format!("{r:?}: page {p0:x?} -> {p1:x?}"));
    let r = nd104_core::remote::send("prev"); std::thread::sleep(Duration::from_secs(3));
    let p2 = page(); save(&panel, "prev");
    step("◀ Screen", p2 == p0, format!("{r:?}: page {p1:x?} -> {p2:x?} (back to {p0:x?})"));
    for _ in 0..3 { let _ = nd104_core::remote::send("next"); std::thread::sleep(Duration::from_millis(2500)); }
    // (clock and weather are both stock pages, 0xE0: compare the pictures' still bottom rows instead)
    let after3 = crop(&png(&panel), 120, 172); save(&panel, "next3");
    step("Screen ▶ three times moves on (clock -> weather)", after3 != start_rows, String::new());
    // 2. Settings (drawn by the screen): turn moves the highlight in the list, press edits the Accent row, Calc ends it
    let _ = nd104_core::remote::send("goto settings");
    std::thread::sleep(Duration::from_secs(4));
    let s0 = crop(&png(&panel), 86, 172); save(&panel, "settings");
    panel.knob_turn(1); std::thread::sleep(Duration::from_secs(2));
    let s1 = crop(&png(&panel), 86, 172); save(&panel, "settings_down");
    step("Turn moves the Settings highlight", s1 != s0, String::new());
    panel.knob_turn(-1); std::thread::sleep(Duration::from_secs(2));
    let s2 = crop(&png(&panel), 86, 172); save(&panel, "settings_up");
    step("Turn back returns it to Accent colour", s2 == s0, String::new());
    let h0 = crop(&png(&panel), 0, 14);
    panel.knob_click_now(); std::thread::sleep(Duration::from_secs(2));
    let h1 = crop(&png(&panel), 0, 14); save(&panel, "settings_edit");
    step("Press opens the Accent row (the header changes)", h1 != h0, String::new());
    panel.knob_turn(1); std::thread::sleep(Duration::from_secs(2));
    save(&panel, "settings_accent_next");
    panel.calc_tap(); std::thread::sleep(Duration::from_secs(2));
    let h2 = crop(&png(&panel), 0, 14); save(&panel, "settings_calc");
    step("Calc finishes editing (the header changes back)", h2 != h1, String::new());
    // 3. DVD (drawn by the screen): turn moves the menu choice (its box only)
    let _ = nd104_core::remote::send("goto dvd");
    std::thread::sleep(Duration::from_secs(4));
    let d0 = crop(&png(&panel), 60, 112); save(&panel, "dvd");
    panel.knob_turn(1); std::thread::sleep(Duration::from_secs(2));
    let d1 = crop(&png(&panel), 60, 112); save(&panel, "dvd_turned");
    step("Turn moves the DVD menu choice", d1 != d0, String::new());
    device::emu::set_target_showcase(false).unwrap();
    println!("== {pass} passed, {fail} failed");
}

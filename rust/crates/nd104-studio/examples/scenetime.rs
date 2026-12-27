//! How long a page's drawing takes to reach the showcase emulator, one piece at a time vs batched.
use nd104_core::{device::Device, firmware};
fn main() {
    std::env::set_var("ND104_TARGET", "emulator");
    std::env::set_var("ND104_EMU_PORT", "47106");
    let fw = std::env::args().nth(1).unwrap();
    let opts = nd104_kbemu::gui::EmuOptions { screen_mcu: Some(fw), screen_ui: firmware::official_ui_path().ok().map(|p| p.display().to_string()),
        profile: Some("showcase-probe".into()), port: Some(47106), ..Default::default() };
    let p = nd104_kbemu::gui::EmuPanel::try_new(opts).unwrap();
    std::thread::sleep(std::time::Duration::from_secs(14));
    let kb = Device::keyboard().unwrap();
    let _ = kb.np(&[28, 0, 2]);                          // System
    std::thread::sleep(std::time::Duration::from_secs(2));
    let mut sc = nd104_core::scene::Scene::new();
    sc.fill(0, 0, 320, 172, 0x101418);
    for i in 0..12 { sc.card(8 + (i % 4) * 78, 8 + (i / 4) * 54, 70, 46, 6, 0x22C55E); sc.text(14 + (i % 4) * 78, 20 + (i / 4) * 54, 60, 1, 0, 0xFFFFFF, &format!("TEST {i}")); }
    let t = std::time::Instant::now();
    let r = nd104_core::scene::send(&kb, 2, &sc);
    println!("scene: {:?} in {} ms", r, t.elapsed().as_millis());
    std::thread::sleep(std::time::Duration::from_secs(2));
    std::fs::write(std::env::temp_dir().join("scenetime.png"), p.handle().screen_png()).unwrap();
}

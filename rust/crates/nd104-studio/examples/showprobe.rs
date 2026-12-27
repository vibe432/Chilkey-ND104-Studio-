//! Probe the showcase emulator directly: start it on a firmware, then ask "go to screen" for every code.
use nd104_core::{device::Device, firmware};
fn main() {
    std::env::set_var("ND104_TARGET", "emulator");
    std::env::set_var("ND104_EMU_PORT", "47106");
    let fw = std::env::args().nth(1).unwrap();
    let opts = nd104_kbemu::gui::EmuOptions { screen_mcu: Some(fw), screen_ui: firmware::official_ui_path().ok().map(|p| p.display().to_string()),
        profile: Some("showcase-probe".into()), port: Some(47106), ..Default::default() };
    let _p = nd104_kbemu::gui::EmuPanel::try_new(opts).unwrap();
    std::thread::sleep(std::time::Duration::from_secs(14));
    let kb = Device::keyboard().unwrap();
    if std::env::var("LAT").is_ok() {
        for n in [1usize, 10, 30] {
            let t = std::time::Instant::now();
            let mut ok = 0;
            for _ in 0..n { if nd104_core::protocol::query(&kb, 0x40).ok().flatten().is_some() { ok += 1; } }
            println!("{n} questions: {:.0} ms each, {ok} answered", t.elapsed().as_secs_f64() * 1000.0 / n as f64);
        }
        let pieces: Vec<Vec<u8>> = (0..20).map(|_| vec![11u8, 0x40]).collect();
        let t = std::time::Instant::now();
        let r = kb.np_batch(&pieces).unwrap();
        println!("np_batch 20: {:.0} ms total, {} answered", t.elapsed().as_secs_f64() * 1000.0, r.iter().filter(|x| x.is_some()).count());
        return;
    }
    for code in [16u8, 17, 13, 1, 2, 6, 4, 3, 5, 7, 12, 32, 33, 38, 14, 8, 18, 19] {
        let r = kb.np(&[28, 0, code]);
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let page = nd104_core::protocol::current_page(&kb);
        println!("goto {code:3}: {:?}  page now {:?}", r, page);
    }
}

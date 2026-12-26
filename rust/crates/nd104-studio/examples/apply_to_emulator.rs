//! What Studio's "Apply to keyboard" does when Target = Emulator, without the window:
//! build the custom screen firmware from the saved options, install it on the emulated screen.
use nd104_core::{config::Config, firmware};
fn main() {
    let out = std::path::PathBuf::from(std::env::args().nth(1).expect("output .bin path"));
    let cfg = Config::load();
    let opts = nd104_core::config::FirmwareOptions::from_config(&cfg);
    let off = firmware::official_path().expect("official screen firmware");
    let t = std::time::Instant::now();
    let b = firmware::build(&off, &opts, &out, &mut |s| println!("  build: {s}")).expect("build");
    println!("built {} ({} KB of new code) in {:.1} s", b.file.display(), b.patch_bytes / 1024, t.elapsed().as_secs_f32());
    let panel = nd104_kbemu::gui::EmuPanel::new(None);
    let h = panel.handle();
    std::thread::sleep(std::time::Duration::from_secs(8));
    let bytes = std::fs::read(&b.file).unwrap();
    let r = h.install_screen_firmware(&bytes, &mut |s| println!("  emu: {s}"));
    println!("install on the emulated screen: {r:?}");
    std::thread::sleep(std::time::Duration::from_secs(6));
    for l in h.screen_log(10) { println!("  screen: {l}"); }
    std::process::exit(0);
}

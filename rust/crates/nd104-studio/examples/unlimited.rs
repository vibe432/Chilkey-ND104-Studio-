//! EMULATOR-ONLY "no limits" build with every screen and clock face switched on. usage: unlimited <out.bin>
use nd104_core::{config::{Config, FirmwareOptions}, firmware};
fn main() {
    let out = std::path::PathBuf::from(std::env::args().nth(1).unwrap());
    let mut o = FirmwareOptions::from_config(&Config::load());
    for (k, v) in o.features.iter_mut() { if k != "gif_page" { *v = true; } }
    let b = firmware::build_unlimited(&firmware::official_path().unwrap(), &o, &out, &mut |_| {}).expect("build");
    println!("no-limits build: {} KB of code ({} KB more than the real screen holds), file {} bytes",
             b.patch_bytes / 1024, (b.patch_bytes as i64 - firmware::CODE_BUDGET as i64) / 1024, b.size);
}

use nd104_core::{config::{Config, FirmwareOptions}, firmware};
fn main() {
    let o = FirmwareOptions::from_config(&Config::load());
    let off_s = format!("{}/nd104/firmware/official/ND104_SCREEN_MCU_CF_320_172_V1.0.0_20260305.bin", std::env::var("HOME").unwrap()); let off = std::path::Path::new(&off_s);
    let out = std::env::temp_dir().join("nd104-rust-build.bin");
    let b = firmware::build(off, &o, &out, &mut |_| {}).expect("build");
    println!("rust build: {} bytes patch, {} total, sha {}", b.patch_bytes, b.size, &b.sha256[..16]);
    println!("dfu-util: {:?}  gcc: {:?}  url: {:?}", firmware::find_dfu_util(), firmware::find_gcc(), firmware::toolchain_url());
}

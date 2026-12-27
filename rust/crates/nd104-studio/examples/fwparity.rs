//! Build the screen firmware like Studio's Apply (options from config) and save those options as JSON,
//! so the Python builder can build exactly the same thing for a byte-for-byte comparison.
use nd104_core::{config::{Config, FirmwareOptions}, firmware};
fn main() {
    let out = std::path::PathBuf::from(std::env::args().nth(1).unwrap());
    // INSTALLED=1: the options of the firmware on the screen now (installed_firmware.json), else Studio's config
    let o = if std::env::var("INSTALLED").is_ok() {
        let j: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(nd104_core::paths::installed_firmware_file()).unwrap()).unwrap();
        let opts = &j["options"];
        let mut o = FirmwareOptions::from_config(&Config::load());
        for (k, v) in opts.as_object().unwrap() { if let Some(b) = v.as_bool() { o.features.insert(k.clone(), b); } }
        o.theme = opts["theme"].as_str().unwrap_or("dark").into(); o.units = opts["units"].as_str().unwrap_or("F").into();
        o.clock = opts["clock"].as_str().unwrap_or("12").into(); o.clock_style = opts["clock_style"].as_str().unwrap_or("classic").into();
        o.order = opts["order"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect();
        o
    } else { FirmwareOptions::from_config(&Config::load()) };
    std::fs::write(out.with_extension("json"), serde_json::to_string(&o.as_json()).unwrap()).unwrap();
    if let Ok(f) = std::env::var("RECORD") {           // record an installed file with these options, as Apply does
        firmware::record_installed(&o, std::path::Path::new(&f));
        println!("recorded {f} as installed (fw_version {})", firmware::source_version());
        return;
    }
    let off = firmware::official_path().unwrap();
    let b = firmware::build(&off, &o, &out, &mut |_s| {}).unwrap();
    println!("rust build: {} bytes of patch -> {}", b.patch_bytes, out.display());
}

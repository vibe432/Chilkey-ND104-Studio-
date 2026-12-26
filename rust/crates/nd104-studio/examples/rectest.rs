//! Record the emulated screen for a few seconds (no window) and report the file. usage: rectest [seconds] [out.mp4]
fn main() {
    std::env::set_var("ND104_EMU_PORT", "47197");
    let secs: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(6);
    let out = std::env::args().nth(2).map(std::path::PathBuf::from).unwrap_or(std::env::temp_dir().join("rectest.mp4"));
    let panel = nd104_kbemu::gui::EmuPanel::try_new(nd104_kbemu::gui::EmuOptions { profile: Some("tests".into()), port: Some(47197), ..Default::default() }).unwrap();
    std::thread::sleep(std::time::Duration::from_secs(12));        // boot
    if let Ok(fw) = std::env::var("FW") {                           // install this screen firmware first, as Studio does
        let r = panel.handle().install_screen_firmware(&std::fs::read(&fw).unwrap(), &mut |l| println!("  {l}"));
        println!("install: {r:?}");
        std::thread::sleep(std::time::Duration::from_secs(8));
    }
    panel.record_start(out.clone());
    std::thread::sleep(std::time::Duration::from_secs(secs));
    println!("while recording: {:?}", panel.record_now());
    panel.record_stop();
    for _ in 0..120 { if let Some(r) = panel.record_result() { println!("{r:?}"); std::process::exit(0); } std::thread::sleep(std::time::Duration::from_millis(250)); }
    println!("no result");
}

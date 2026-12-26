//! Screenshot + GIF from the emulated screen (no window). usage: shottest <screen.bin> <out dir>
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dir = std::path::PathBuf::from(&a[2]); std::fs::create_dir_all(&dir).unwrap();
    let panel = nd104_kbemu::gui::EmuPanel::try_new(nd104_kbemu::gui::EmuOptions { screen_mcu: Some(a[1].clone()),
        screen_ui: nd104_core::firmware::official_ui_path().ok().map(|p| p.display().to_string()),
        profile: Some("tests".into()), port: Some(47197), ..Default::default() }).unwrap();
    std::thread::sleep(std::time::Duration::from_secs(15));
    println!("{:?}", panel.screenshot(&dir.join("shot.png"), 4));
    panel.record_start(dir.join("clip.gif"));
    std::thread::sleep(std::time::Duration::from_secs(5));
    panel.record_stop();
    for _ in 0..240 { if let Some(r) = panel.record_result() { println!("{r:?}"); return; } std::thread::sleep(std::time::Duration::from_millis(250)); }
    println!("no result");
}

//! Put an emulator profile's keyboard back in wired USB mode (Fn + Space), saved. usage: emu_wired [profile]
fn main() {
    std::env::set_var("ND104_EMU_PORT", "47107");
    let profile = std::env::args().nth(1);
    let p = nd104_kbemu::gui::EmuPanel::try_new(nd104_kbemu::gui::EmuOptions { profile: profile.clone(), port: Some(47107), ..Default::default() }).unwrap();
    std::thread::sleep(std::time::Duration::from_secs(10));
    println!("before: {}", p.air_status());
    p.combo(&[(5, 10), (5, 3)], 120.0);
    std::thread::sleep(std::time::Duration::from_secs(6));
    println!("after:  {}", p.air_status());
}

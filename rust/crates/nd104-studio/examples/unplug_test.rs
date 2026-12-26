//! The emulator's USB cable, end to end through the same link Studio and the engine use: talk to the keyboard,
//! pull the virtual cable (open connections must break and the keyboard must vanish), plug it back in (it must
//! come back and answer again).
use nd104_core::{device::{self, Device}, protocol as p};
use std::time::{Duration, Instant};
fn main() {
    std::env::set_var("ND104_TARGET", "emulator");
    std::env::set_var("ND104_EMU_PORT", "47199");                 // not the port of an emulator you have open
    let panel = { let _ = std::fs::remove_dir_all(nd104_kbemu::gui::profile_dir(Some("tests"))); nd104_kbemu::gui::EmuPanel::try_new(nd104_kbemu::gui::EmuOptions { profile: Some("tests".into()), ..Default::default() }).unwrap() };   // (its own throwaway saved state: never the main emulator's)
    let t = Instant::now();
    while !device::keyboard_present() && t.elapsed() < Duration::from_secs(30) { std::thread::sleep(Duration::from_millis(200)); }
    println!("1. keyboard found after {:.1} s: {}", t.elapsed().as_secs_f32(), device::keyboard_present());
    let kb = Device::keyboard().expect("open");
    println!("2. VIA protocol version: {:?}", kb.via(&[0x01], 1).map(|r| r.and_then(|r| r.get(1..3).map(|v| v.to_vec()))));
    panel.set_cable(false);
    std::thread::sleep(Duration::from_millis(1500));
    println!("3. cable pulled: keyboard present = {}", device::keyboard_present());
    let r1 = kb.via(&[0x01], 1);
    let r2 = kb.via(&[0x01], 1);
    println!("4. the connection opened before the unplug: {:?} / {:?}", r1.as_ref().err().map(|e| e.to_string()), r2.as_ref().err().map(|e| e.to_string()));
    println!("5. opening it again: {}", match Device::keyboard() { Ok(_) => "opened (WRONG)".to_string(), Err(e) => format!("not found ({e})") });
    panel.set_cable(true);
    let t = Instant::now();
    while !device::keyboard_present() && t.elapsed() < Duration::from_secs(30) { std::thread::sleep(Duration::from_millis(200)); }
    println!("6. cable back in: present again after {:.1} s: {}", t.elapsed().as_secs_f32(), device::keyboard_present());
    let kb2 = Device::keyboard().expect("reopen");
    println!("7. VIA protocol version: {:?}", kb2.via(&[0x01], 1).map(|r| r.and_then(|r| r.get(1..3).map(|v| v.to_vec()))));
    let _ = p::query;
    std::process::exit(0);
}

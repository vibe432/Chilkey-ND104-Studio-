//! Bluetooth / 2.4G end to end through the same link Studio and the engine use.
use nd104_core::device::{self, Device};
use std::time::{Duration, Instant};
fn wait(what: &str, want: bool, panel: &nd104_kbemu::gui::EmuPanel) {
    let t = Instant::now();
    while device::keyboard_present() != want && t.elapsed() < Duration::from_secs(20) { std::thread::sleep(Duration::from_millis(100)); }
    println!("{what:<46} keyboard present: {:<5} after {:.1} s   [{}]", device::keyboard_present(), t.elapsed().as_secs_f32(), panel.air_status());
}
fn via(kb: &Device) -> String { match kb.via(&[0x01], 1) { Ok(Some(r)) => format!("answers VIA (protocol {:02x?})", &r[1..3]), Ok(None) => "no answer".into(), Err(e) => format!("error: {e}") } }
fn main() {
    std::env::set_var("ND104_TARGET", "emulator");
    std::env::set_var("ND104_EMU_PORT", "47198");
    
    let panel = { let _ = std::fs::remove_dir_all(nd104_kbemu::gui::profile_dir(Some("tests"))); nd104_kbemu::gui::EmuPanel::try_new(nd104_kbemu::gui::EmuOptions { profile: Some("tests".into()), ..Default::default() }).unwrap() };   // (its own throwaway saved state: never the main emulator's)
    wait("1. start (USB)", true, &panel);
    let usb = Device::keyboard().unwrap();
    println!("   over USB: {}", via(&usb));
    panel.set_cable(false);
    wait("2. cable out", false, &panel);
    println!("   the USB connection: {}", via(&usb));
    // Fn + Z held 4 s: Bluetooth 1 in pairing mode (a tap only reconnects to a PC it already knows, and the emulator's
    // saved keyboard may have a bond from earlier use while this test has just made the PC forget it)
    panel.combo(&[(5, 10), (4, 1)], 4000.0);
    std::thread::sleep(Duration::from_secs(6));
    wait("3. Fn + Z held (Bluetooth 1, pairing mode)", false, &panel);
    panel.air_pair();
    wait("4. PC: Pair", true, &panel);
    let bt = Device::keyboard().unwrap();
    println!("   over Bluetooth: {}", via(&bt));
    panel.air_host_bt(false);
    wait("5. PC Bluetooth off", false, &panel);
    println!("   the Bluetooth connection: {}", via(&bt));
    panel.air_host_bt(true);
    wait("6. PC Bluetooth on", true, &panel);
    println!("   over Bluetooth again: {}", via(&Device::keyboard().unwrap()));
    let bt2 = Device::keyboard().unwrap();
    panel.set_cable(true);
    std::thread::sleep(Duration::from_secs(2));
    println!("7. cable back in (still Bluetooth mode): old Bluetooth connection: {}  [{}]", via(&bt2), panel.air_status());
    wait("   reopened", true, &panel);
    println!("   now: {}", via(&Device::keyboard().unwrap()));
    std::process::exit(0);
}

//! Real screen: drive the on-device Settings page with the same frames the keyboard sends for the knob
//! (A5 3A 00 03 00 01 E9 = turn right, EA left, E2 press), over the screen's USB link. Changes the accent one step,
//! saves, checks, then turns it back and saves again, so the user's settings end up as they were. Screenshots to $OUT.
use nd104_core::{device::Device, frames::ctrl, protocol as p};
use std::time::Duration;

fn knob(scr: &Device, code: u8) {
    let mut f = vec![0xA5, 0x3A, 0x00, 0x03, 0x00, 0x01, code];
    let s: u32 = f[1..].iter().map(|&b| b as u32).sum();
    f.push(((s ^ 0xFF) & 0xFF) as u8);
    let _ = scr.write(&f);
    std::thread::sleep(Duration::from_millis(700));
}
fn q(scr: &Device, w: u8) -> Option<u8> { p::query(scr, w).ok().flatten() }
fn word(scr: &Device, base: u8) -> u32 { (0..4u8).map(|i| q(scr, base + i).unwrap_or(0) as u32).enumerate().fold(0, |a, (i, b)| a | b << (8 * i)) }
fn shot(scr: &Device, name: &str) {
    let dir = std::env::var("OUT").unwrap_or(".".into());
    match p::capture(scr) { Ok(img) => { let _ = img.save(format!("{dir}/{name}.png")); p::capture_done(scr); } Err(e) => println!("   (screenshot failed: {e})") }
}
fn main() {
    let scr = Device::screen().expect("the screen's USB link (cable in)");
    println!("Settings on the screen: {:?}", q(&scr, 0x49));
    let acc0 = q(&scr, 0x4A);
    let saves0 = word(&scr, 0x80 + 68);
    println!("start: page {:?} accent {:?} saves {saves0}", q(&scr, 0), acc0);
    println!("go to Settings: {:?}", scr.np(&ctrl(&[28, 0, 8])).ok().flatten());
    std::thread::sleep(Duration::from_secs(3));
    println!("page now {:?} (0xE8 = Settings)", q(&scr, 0));
    shot(&scr, "real_1_settings");
    // row 0 is Accent: press = edit, right = next colour, press = save
    knob(&scr, 0xE2); knob(&scr, 0xE9);
    shot(&scr, "real_2_editing");
    knob(&scr, 0xE2);
    std::thread::sleep(Duration::from_secs(1));
    let acc1 = q(&scr, 0x4A);
    let saves1 = word(&scr, 0x80 + 68);
    println!("after press/right/press: accent {:?} saves {saves1} refused {}", acc1, word(&scr, 0x80 + 64));
    shot(&scr, "real_3_saved");
    // a lighting row (stock keyboard firmware: should say the keyboard needs the update)
    for _ in 0..5 { knob(&scr, 0xE9); }
    shot(&scr, "real_4_lighting_row");
    for _ in 0..5 { knob(&scr, 0xEA); }
    // put the accent back: press, left, press
    knob(&scr, 0xE2); knob(&scr, 0xEA); knob(&scr, 0xE2);
    std::thread::sleep(Duration::from_secs(1));
    let acc2 = q(&scr, 0x4A);
    println!("restored: accent {:?} (was {:?}) saves {} refused {}", acc2, acc0, word(&scr, 0x80 + 68), word(&scr, 0x80 + 64));
    println!("back to the clock: {:?}", scr.np(&ctrl(&[28, 0, 16])).ok().flatten());
    std::thread::sleep(Duration::from_secs(2));
    println!("page now {:?}; screen starts counter {}", q(&scr, 0), word(&scr, 0x84));
}

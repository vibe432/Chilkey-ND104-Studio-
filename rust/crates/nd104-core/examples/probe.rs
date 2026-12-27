//! Read-only hardware check: `cargo run -p nd104-core --example probe`
use nd104_core::{device::{self, Device}, protocol as p};

fn main() -> anyhow::Result<()> {
    println!("keyboard present: {}  screen present: {}", device::keyboard_present(), device::screen_present());
    let kb = Device::keyboard()?;
    println!("VIA protocol: {:?}", p::via_protocol(&kb)?);
    println!("current page: {:?}", p::current_page(&kb)?.map(|v| format!("{v:#04x}")));
    println!("lighting: {:?}", p::lighting_get(&kb)?);
    println!("sleep after: {:?} min, polling: {:?} kHz", p::kb_setting_get(&kb, 11)?, p::kb_setting_get(&kb, 0)?);
    println!("pomodoro: {:?}", p::pomodoro_status(&kb)?);
    println!("blocks state: {:?}", p::blocks(&kb, 4, None)?);
    let scr = Device::screen()?;
    println!("screen link page query: {:?}", scr.np(&[11, 0])?.map(|v| format!("{v:#04x}")));
    Ok(())
}

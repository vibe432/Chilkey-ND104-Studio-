//! Typed-keys pop-up on the REAL screen: send key-report frames (command 0x3A, as the keyboard does when you type) to
//! the screen over its own USB, then take a picture. usage: typedreal <out.png> [hid code, default 0x16 = S]
use nd104_core::device::Device;
fn main() {
    let out = std::env::args().nth(1).unwrap_or("typed.png".into());
    let code = std::env::args().nth(2).and_then(|c| u8::from_str_radix(c.trim_start_matches("0x"), 16).ok()).unwrap_or(0x16);
    let scr = Device::screen().expect("screen USB");
    let send = |payload: [u8; 3]| {
        let mut f = vec![0xA5u8, 0x3A, 0, 3]; f.extend_from_slice(&payload);
        let s: u32 = f[1..].iter().map(|&b| b as u32).sum(); f.push(((s ^ 0xFF) & 0xFF) as u8);
        let mut rep = vec![0u8; 64]; rep[..f.len()].copy_from_slice(&f);
        let _ = scr.write(&rep);
        std::thread::sleep(std::time::Duration::from_millis(80));
    };
    for _ in 0..2 { send([0, 0, code]); send([0, 0, 0]); }     // press + release, twice (the first only wakes it)
    std::thread::sleep(std::time::Duration::from_millis(300));
    let img = nd104_core::protocol::capture(&scr).expect("capture");
    nd104_core::protocol::capture_done(&scr);
    img.save(&out).unwrap();
    println!("saved {out}");
}

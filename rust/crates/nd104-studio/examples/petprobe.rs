//! Upload pet sprite 0 step by step and print every answer. (diagnostics)
use nd104_core::{device::Device, frames::{ctrl, screen_chunks}};
fn main() {
    let scr = Device::screen_or_keyboard().unwrap();
    println!("link {:?} max_payload {}", scr.link, scr.max_payload());
    println!("scales? {:?}", scr.np(&[11, 0x41]));
    let img = nd104_core::sprites::cutout(nd104_core::sprites::frame("blob", "baby", 0, "green"));
    println!("img {}x{}", img.width(), img.height());
    let begin = vec![21u8, 0, 0, (img.width()/4) as u8, (img.height()/4) as u8, 4];
    for i in 0..5 { let r = scr.np(&ctrl(&begin)); println!("begin try {i}: {r:?}"); if matches!(r, Ok(Some(0xFE))) { break; } std::thread::sleep(std::time::Duration::from_millis(50)); }
    let small = image::imageops::resize(&img, img.width() / 4, img.height() / 4, image::imageops::FilterType::Nearest);
    let mut data = Vec::new(); for p in small.pixels() { let v = nd104_core::frames::to565(p[0], p[1], p[2]); data.extend(v); }
    let pieces = screen_chunks(&mut data, scr.max_payload() - 5, 2, |off| { let b = (off as u16).to_be_bytes(); vec![21, 1, 0, b[0], b[1]] });
    let mut bad = 0;
    for (i, f) in pieces.iter().enumerate() { let r = scr.np(f); if !matches!(r, Ok(Some(0xFE))) { bad += 1; if bad < 6 { println!("piece {i}/{}: {r:?}", pieces.len()); } } }
    println!("{} pieces, {bad} bad; end: {:?}", pieces.len(), scr.np(&ctrl(&[21, 2, 0])));
}

//! Upload a folder of 320x172 PNG frames to the screen's stock GIF page. usage: uploadclip <dir> <ms per frame> [max frames]
fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).unwrap());
    let ms: u32 = std::env::args().nth(2).unwrap().parse().unwrap();
    let max: usize = std::env::args().nth(3).and_then(|v| v.parse().ok()).unwrap_or(10_000);
    let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|e| e == "png")).collect();
    files.sort();
    files.truncate(max);
    let frames: Vec<image::RgbImage> = files.iter().map(|p| image::open(p).unwrap().to_rgb8()).collect();
    let delays = vec![ms; frames.len()];
    let t = std::time::Instant::now();
    let r = nd104_core::protocol::upload_frames(&frames, &delays, |i, n| if i % 25 == 0 || i == n { println!("page {i}/{n}  {:.0?}", t.elapsed()) });
    println!("{} frames: {:?} in {:.0?}", frames.len(), r, t.elapsed());
}

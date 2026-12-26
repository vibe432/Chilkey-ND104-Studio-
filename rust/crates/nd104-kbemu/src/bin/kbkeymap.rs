//! Dump the VIA dynamic keymap (6 layers x 8 rows x 16 cols) from the emulated keyboard.
use nd104_kbemu::session::Session;
fn main() {
    let img = std::fs::read(std::env::args().nth(1).unwrap_or(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin").into())).unwrap();
    let mut s = Session::new(&img);
    s.boot(5000.0).unwrap();
    let layers = s.via(&[0x11]).map(|r| r[1]).unwrap_or(0);
    eprintln!("layer count {layers}");
    let total = layers as usize * 8 * 16 * 2;
    let mut buf = vec![];
    while buf.len() < total {
        let off = buf.len() as u16;
        let n = 28.min(total - buf.len()) as u8;
        let r = s.via(&[0x12, (off >> 8) as u8, off as u8, n]).expect("via reply");
        buf.extend_from_slice(&r[4..4 + n as usize]);
    }
    for l in 0..layers as usize {
        println!("layer {l}:");
        for r in 0..8 {
            let row: Vec<String> = (0..16).map(|c| { let i = (l * 128 + r * 16 + c) * 2; format!("{:04x}", u16::from_be_bytes([buf[i], buf[i + 1]])) }).collect();
            println!("  r{r}: {}", row.join(" "));
        }
    }
}

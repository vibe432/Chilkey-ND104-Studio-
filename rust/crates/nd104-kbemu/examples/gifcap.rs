//! Screen GIF/picture upload region: base (0x2000396C) and size (0x20003974) as the stock firmware sets them.
use nd104_kbemu::screen::Screen;
fn main() {
    let h = std::env::var("HOME").unwrap();
    let mcu = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let ui = std::fs::read(format!("{h}/nd104/firmware/official/ND104_SCREEN_UI_320_172_V1.0.0_20251230.bin")).unwrap();
    let mut sc = Screen::new(&mcu, &ui);
    sc.board.log_enabled = false;
    for t in [2000u64, 6000] {
        let target = sc.board.cycles + t * 120_000;
        while sc.board.cycles < target && sc.halted.is_none() { sc.run(20_000); }
        let r = |sc: &mut Screen, a: u32| { let v = sc.peek(a, 4); u32::from_le_bytes([v[0], v[1], v[2], v[3]]) };
        println!("flash size var 0x2000c034 = {:#x}", r(&mut sc, 0x2000c034));
        println!("after {t} ms: +0x18 {:#x} base {:#x} +0x20 {:#x} size {:#x} ({} KB)", r(&mut sc, 0x20003968), r(&mut sc, 0x2000396C), r(&mut sc, 0x20003970), r(&mut sc, 0x20003974), r(&mut sc, 0x20003974) / 1024);
    }
}

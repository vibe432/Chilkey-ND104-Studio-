//! Boot a screen firmware alone and dump the task watchdog's list (0x20003918) with each task's name.
use nd104_kbemu::screen::Screen;
fn main() {
    let h = std::env::var("HOME").unwrap();
    let mcu = std::fs::read(std::env::args().nth(1).expect("screen .bin")).unwrap();
    let ui = std::fs::read(format!("{h}/nd104/firmware/official/ND104_SCREEN_UI_320_172_V1.0.0_20251230.bin")).unwrap();
    let mut sc = Screen::new(&mcu, &ui);
    sc.board.log_enabled = false;
    let target = sc.board.cycles + 120_000_000 * 6;
    while sc.board.cycles < target && sc.halted.is_none() { sc.run(20_000); }
    let w = |sc: &mut Screen, a: u32| { let v = sc.peek(a, 4); u32::from_le_bytes([v[0], v[1], v[2], v[3]]) };
    let head = w(&mut sc, 0x20003918);
    println!("list head {head:#x}");
    let mut e = head; let mut n = 0;
    while e != 0 && n < 20 {
        let raw = sc.peek(e, 32);
        let t = w(&mut sc, e);
        let mut name = String::new();
        // find a printable run in the first 0x80 bytes of the task block, and in what t points to
        for base in [t, e] { let b = sc.peek(base, 0x80); let s: String = b.iter().map(|&c| if (32..127).contains(&c) { c as char } else { '.' }).collect(); name += &format!(" [{base:#x}: {s}]"); }
        println!("entry {e:#x} raw {:02x?}\n   {name}", raw);
        let nx = w(&mut sc, e + 24); if nx == e { break; } e = nx; n += 1;
    }
    println!("GUI thread self = {:#x}", w(&mut sc, 0x801FFF48));
    let b = sc.peek(0x20009634, 0x80); println!("0x20009634: {}", b.iter().map(|&c| if (32..127).contains(&c) { c as char } else { '.' }).collect::<String>());
}

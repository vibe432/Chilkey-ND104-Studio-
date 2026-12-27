//! How does the stock screen firmware save its settings? Make it save (brightness up from the keyboard) and
//! record every mask-ROM call with its caller and arguments.
use nd104_kbemu::screen::Screen;
fn frame(cmd: u8, p: &[u8]) -> Vec<u8> { let mut f = vec![0xA5, cmd, 0, p.len() as u8]; f.extend_from_slice(p); let s: u32 = f[1..].iter().map(|&b| b as u32).sum(); f.push(((s ^ 0xFF) & 0xFF) as u8); f }
fn main() {
    let h = std::env::var("HOME").unwrap();
    let mcu = std::fs::read(std::env::args().nth(1).unwrap_or(format!("{h}/nd104/firmware/official/ND104_SCREEN_MCU_CF_320_172_V1.0.0_20260305.bin"))).unwrap();
    let ui = std::fs::read(format!("{h}/nd104/firmware/official/ND104_SCREEN_UI_320_172_V1.0.0_20251230.bin")).unwrap();
    let mut sc = Screen::new(&mcu, &ui);
    sc.board.log_enabled = false;
    let run = |sc: &mut Screen, ms: u64| { let t = sc.board.cycles + ms * 120_000; while sc.board.cycles < t && sc.halted.is_none() { sc.run(20_000); } };
    sc.breakpoints = vec![0x1100_0470, 0x1100_04c0, 0x1100_0471, 0x1100_04c1];
    let mut hits = 0;
    let end = sc.board.cycles + 6000 * 120_000;
    while sc.board.cycles < end && hits < 12 {
        sc.run(20_000);
        if sc.halted.take().is_some() {
            hits += 1;
            let r = &sc.cpu.r;
            println!("BOOT rom {:#x} from lr {:#x}  r0={:#x} r1={:#x} r2={:#x} r3={:#x}", r[15], r[14], r[0], r[1], r[2], r[3]);
            let bp = std::mem::take(&mut sc.breakpoints); sc.run(1); sc.breakpoints = bp;
        }
    }
    sc.breakpoints.clear();
    let n0 = sc.rom_calls.len();
    // trace callers: single-step and note lr when entering mask ROM
    sc.board.uart_rx[1].extend(frame(0x39, &[0x00, 0xA1]));
    let t = sc.board.cycles + 3000 * 120_000;
    let mut seen = vec![];
    while sc.board.cycles < t && sc.halted.is_none() {
        let pc = sc.cpu.r[15];
        if (0x1100_0000..0x1200_0000).contains(&pc) && seen.len() < 40 { seen.push((pc, sc.cpu.r[14], sc.cpu.r[0], sc.cpu.r[1], sc.cpu.r[2])); }
        sc.run(1);
    }
    for (pc, lr, a, b, c) in &seen { println!("rom {pc:#x} from {lr:#x}  r0={a:#x} r1={b:#x} r2={c:#x}"); }
    println!("calls recorded: {}", sc.rom_calls.len() - n0);
    println!("sectors written: {:x?}", sc.board.written);
}

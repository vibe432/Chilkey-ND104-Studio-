//! The "syncing" card: the PC is there (it sends commands) but a page's drawing hasn't arrived; shots over time.
//! args: <screen.bin> ; OUT=dir
use nd104_kbemu::screen::Screen;
fn frame(cmd: u8, p: &[u8]) -> Vec<u8> { let mut f = vec![0xA5, cmd, 0, p.len() as u8]; f.extend_from_slice(p); let s: u32 = f[1..].iter().map(|&b| b as u32).sum(); f.push(((s ^ 0xFF) & 0xFF) as u8); f }
fn main() {
    let h = std::env::var("HOME").unwrap();
    let out = std::env::var("OUT").unwrap_or(".".into());
    let mcu = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let ui = std::fs::read(format!("{h}/nd104/firmware/official/ND104_SCREEN_UI_320_172_V1.0.0_20251230.bin")).unwrap();
    let mut sc = Screen::new(&mcu, &ui);
    sc.board.log_enabled = false;
    let run = |sc: &mut Screen, secs: f64| { let t = sc.board.cycles + (secs * 120e6) as u64; while sc.board.cycles < t && sc.halted.is_none() { sc.run(20_000); } };
    let shot = |sc: &mut Screen, n: &str| { let rgb = sc.board.panel.visible_rgb(320, 172); std::fs::write(format!("{out}/{n}.png"), nd104_kbemu::panel::png(320, 172, &rgb)).unwrap(); };
    run(&mut sc, 18.0);
    for (code, name) in [(2u8, "system"), (33, "crypto"), (13, "radar")] {
        sc.board.uart_rx[1].extend(frame(0x3B, &[0, 0]));          // a query: the PC is there
        sc.board.uart_rx[1].extend(frame(0x3B, &[28, 0, code]));
        run(&mut sc, 1.0); shot(&mut sc, &format!("sync_{name}_a"));
        run(&mut sc, 0.5); shot(&mut sc, &format!("sync_{name}_b"));
    }
    run(&mut sc, 21.0); shot(&mut sc, "offline_radar");          // the PC went quiet: waiting for your computer
    sc.board.uart_rx[1].extend(frame(0x3B, &[28, 0, 2])); run(&mut sc, 21.0); shot(&mut sc, "offline_system");
    println!("halted: {:?}", sc.halted);
}

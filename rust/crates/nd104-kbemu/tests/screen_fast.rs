//! The screen MCU's fast paths (decode cache, native library shortcuts, idle skipping) must
//! not change what the firmware does: run the stock screen firmware with the decode cache on
//! and off and require identical state.
use nd104_kbemu::screen::Screen;

fn load() -> Option<(Vec<u8>, Vec<u8>)> {
    let home = std::env::var("HOME").ok()?;
    let m = std::fs::read(format!("{home}/nd104/firmware/official/ND104_SCREEN_MCU_CF_320_172_V1.0.0_20260305.bin")).ok()?;
    let u = std::fs::read(format!("{home}/nd104/firmware/official/ND104_SCREEN_UI_320_172_V1.0.0_20251230.bin")).ok()?;
    Some((m, u))
}

#[test]
fn decode_cache_matches_exact_decoder() {
    let Some((m, u)) = load() else {
        eprintln!("screen firmware not found, skipping");
        return;
    };
    let run = |cache: bool| {
        let mut s = Screen::new(&m, &u);
        s.use_dcache = cache;
        let mut done = 0;
        while done < 60_000_000 && s.halted.is_none() {
            done += s.run(1_000_000);
        }
        (s.cpu.r, s.cpu.instret, s.board.cycles, s.board.panel.frames, s.board.panel.visible_rgb(320, 172), s.halted.clone())
    };
    let a = run(false);
    let b = run(true);
    assert!(a.5.is_none(), "screen firmware stopped: {:?}", a.5);
    assert_eq!(a.0, b.0, "registers differ");
    assert_eq!(a.1, b.1, "instruction count differs");
    assert_eq!(a.2, b.2, "cycle count differs");
    assert_eq!(a.3, b.3, "frame count differs");
    assert!(a.4 == b.4, "screen image differs");
    assert!(a.3 > 0, "nothing drawn");
}

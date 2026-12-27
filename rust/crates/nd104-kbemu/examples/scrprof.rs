//! Sampling profiler for the screen firmware alone: boot, then for each page code in PAGES (env, e.g. "17,16,13"):
//! send np op 28 (go to screen), sample the PC for SECS emulated seconds, print the hottest functions.
//! args: <screen.bin> <syms file from buildsyms.sh>
use nd104_kbemu::screen::Screen;
use std::collections::HashMap;
fn frame(cmd: u8, p: &[u8]) -> Vec<u8> { let mut f = vec![0xA5, cmd, 0, p.len() as u8]; f.extend_from_slice(p); let s: u32 = f[1..].iter().map(|&b| b as u32).sum(); f.push(((s ^ 0xFF) & 0xFF) as u8); f }
fn main() {
    let h = std::env::var("HOME").unwrap();
    let a: Vec<String> = std::env::args().collect();
    let mcu = std::fs::read(&a[1]).unwrap();
    let ui = std::fs::read(format!("{h}/nd104/firmware/official/ND104_SCREEN_UI_320_172_V1.0.0_20251230.bin")).unwrap();
    let mut syms: Vec<(u32, String)> = std::fs::read_to_string(&a[2]).unwrap().lines().filter_map(|l| { let mut p = l.split(' '); Some((u32::from_str_radix(p.next()?, 16).ok()?, p.next()?.to_string())) }).collect();
    syms.sort();
    let patch_lo = syms.first().map(|s| s.0).unwrap_or(0x56000);
    let name = |pc: u32| -> String {
        if pc >= patch_lo { match syms.iter().rposition(|s| s.0 <= pc) { Some(i) => syms[i].1.clone(), None => format!("{pc:#x}") } }
        else { format!("stock {:#x}", pc & !0xFF) }
    };
    let mut sc = Screen::new(&mcu, &ui);
    sc.board.log_enabled = false;
    let hz = 120_000_000u64;
    let run = |sc: &mut Screen, secs: f64| { let t = sc.board.cycles + (secs * hz as f64) as u64; while sc.board.cycles < t && sc.halted.is_none() { sc.run(20_000); } };
    run(&mut sc, std::env::var("BOOT").ok().and_then(|v| v.parse().ok()).unwrap_or(30.0));
    let secs: f64 = std::env::var("SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(3.0);
    for code in std::env::var("PAGES").unwrap_or("17,16".into()).split(',') {
        let code: u8 = code.parse().unwrap();
        sc.board.uart_rx[1].extend(frame(0x3B, &[28, 0, code]));
        let mut flat: HashMap<String, u32> = HashMap::new();
        let mut incl: HashMap<String, u32> = HashMap::new();
        let mut n = 0u32;
        let end = sc.board.cycles + (secs * hz as f64) as u64;
        while sc.board.cycles < end && sc.halted.is_none() {
            sc.run(3_000);
            let pc = sc.cpu.r[15];
            *flat.entry(name(pc)).or_default() += 1;
            // patch functions on the stack (return addresses), each counted once per sample
            let sp = sc.cpu.r[13];
            let st = sc.peek(sp, 1024);
            let mut seen = std::collections::HashSet::new();
            if pc >= patch_lo { seen.insert(name(pc)); }
            for w in st.chunks(4) { let v = u32::from_le_bytes([w[0], w[1], w[2], w[3]]); if v & 1 == 1 && (v & !1) >= patch_lo && (v & !1) < patch_lo + 0x30000 { seen.insert(name(v & !1)); } }
            for s in seen { *incl.entry(s).or_default() += 1; }
            n += 1;
        }
        let mut f: Vec<_> = flat.into_iter().collect(); f.sort_by(|a, b| b.1.cmp(&a.1));
        let mut i: Vec<_> = incl.into_iter().collect(); i.sort_by(|a, b| b.1.cmp(&a.1));
        println!("== page {code}: {n} samples over {secs} s");
        println!("  where the CPU is:   {}", f.iter().take(14).map(|(k, v)| format!("{k} {:.0}%", *v as f64 * 100.0 / n as f64)).collect::<Vec<_>>().join(", "));
        println!("  inside (inclusive): {}", i.iter().take(14).map(|(k, v)| format!("{k} {:.0}%", *v as f64 * 100.0 / n as f64)).collect::<Vec<_>>().join(", "));
    }
}

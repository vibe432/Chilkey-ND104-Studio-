//! Which QMK features are compiled into the official firmware? Assign keycodes over VIA (what any remap tool does),
//! press the key on the emulated keyboard, and record what reaches the PC. Also tests on-keyboard macro recording
//! and VIA macros (stored on the keyboard, work with no software running).
use nd104_kbemu::session::Session;

const A: (usize, usize) = (3, 1);
const S: (usize, usize) = (3, 2);
const D: (usize, usize) = (3, 3);
const H: (usize, usize) = (3, 6);
const I: (usize, usize) = (2, 8);

fn reports(s: &mut Session) -> Vec<String> {
    let mut v = vec![];
    for ep in 1..=4u8 { for r in s.take_reports(ep) { if r.iter().any(|&b| b != 0) || ep == 1 { v.push(format!("ep{ep}:{}", r.iter().take(10).map(|b| format!("{b:02x}")).collect::<String>())); } } }
    v.dedup();
    v
}
fn set(s: &mut Session, layer: u8, k: (usize, usize), kc: u16) { s.via(&[0x05, layer, k.0 as u8, k.1 as u8, (kc >> 8) as u8, kc as u8]); }
fn get(s: &mut Session, layer: u8, k: (usize, usize)) -> u16 { s.via(&[0x04, layer, k.0 as u8, k.1 as u8]).map(|r| (r[4] as u16) << 8 | r[5] as u16).unwrap_or(0xFFFF) }
fn tap(s: &mut Session, k: (usize, usize), hold: f64) { s.key(k.0, k.1, true); s.run_ms(hold); s.key(k.0, k.1, false); s.run_ms(40.0); }

/// Decode boot-keyboard style reports to letters, for readability.
fn typed(r: &[String]) -> String {
    let mut out = String::new();
    for x in r {
        if let Some(h) = x.strip_prefix("ep1:") {
            let b: Vec<u8> = (0..h.len() / 2).map(|i| u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).unwrap()).collect();
            let mods = b[0];
            for &k in &b[2..] { if (4..=29).contains(&k) { let c = (b'a' + k - 4) as char; out.push(if mods & 0x22 != 0 { c.to_ascii_uppercase() } else { c }); } }
            if mods & 0x11 != 0 { out.push_str("[ctrl]"); }
        }
    }
    out
}

fn main() {
    let mut s = Session::new(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap());
    s.boot(6000.0).unwrap(); s.run_ms(300.0);
    reports(&mut s);
    let tests: Vec<(&str, u16, f64)> = vec![
        ("plain B", 0x0005, 30.0),
        ("Ctrl+C in one key  LCTL(KC_C)", 0x0106, 30.0),
        ("Shift+1  (!)", 0x021E, 30.0),
        ("Mod-tap: tap=A hold=Ctrl  (tap)", 0x2104, 30.0),
        ("Mod-tap: tap=A hold=Ctrl  (hold 400ms)", 0x2104, 400.0),
        ("Layer-tap LT(3,A) (tap)", 0x4304, 30.0),
        ("Mouse up  KC_MS_U", 0x00CD, 60.0),
        ("Mouse button 1  KC_BTN1", 0x00D1, 30.0),
        ("Media play/pause", 0x00AE, 30.0),
        ("Volume up", 0x00A9, 30.0),
        ("Calculator", 0x00B2, 30.0),
        ("Caps Word toggle", 0x7C73, 30.0),
        ("Key Lock", 0x7C57, 30.0),
        ("Leader key", 0x7C58, 30.0),
        ("Swap Ctrl/Caps (magic)", 0x7000, 30.0),
        ("Grave-Esc", 0x7C16, 30.0),
        ("Space-cadet LSPO", 0x7C1A, 30.0),
        ("One-shot Shift OSM(LSFT)", 0x52A2, 30.0),
    ];
    for (name, kc, hold) in tests {
        set(&mut s, 0, A, kc);
        let back = get(&mut s, 0, A);
        reports(&mut s);
        tap(&mut s, A, hold);
        if name.starts_with("One-shot") { tap(&mut s, H, 30.0); }
        s.run_ms(300.0);
        let r = reports(&mut s);
        let t = typed(&r);
        println!("{name:<40} kc {kc:04x} stored {:<5} -> {}", if back == kc { "yes" } else { "NO" }, if r.iter().all(|x| x.starts_with("ep1:00000000")) || r.is_empty() { "nothing".into() } else { format!("{} {}", if t.is_empty() { String::new() } else { format!("types \"{t}\"") }, r.iter().filter(|x| !x.starts_with("ep1:00000000000000")).take(4).cloned().collect::<Vec<_>>().join(" ")) });
        if name.starts_with("Caps Word") || name.starts_with("Swap") || name.starts_with("Key Lock") {
            tap(&mut s, H, 30.0); tap(&mut s, I, 30.0); s.run_ms(100.0);
            let r = reports(&mut s);
            println!("{:<40}   then h,i -> types \"{}\"", "", typed(&r));
            tap(&mut s, A, 30.0); s.run_ms(200.0); reports(&mut s);              // toggle back
        }
    }
    // Layer 3 as a user layer: MO(3) on A, layer 3 puts arrows on H/I
    set(&mut s, 0, A, 0x5223); set(&mut s, 3, H, 0x0050); set(&mut s, 3, I, 0x004F);
    reports(&mut s);
    s.key(A.0, A.1, true); s.run_ms(30.0); tap(&mut s, H, 30.0); tap(&mut s, I, 30.0); s.key(A.0, A.1, false); s.run_ms(100.0);
    println!("{:<40} -> {}", "custom layer 3 (hold A: H=Left, I=Right)", reports(&mut s).iter().filter(|x| !x.starts_with("ep1:00000000000000")).cloned().collect::<Vec<_>>().join(" "));

    // On-keyboard macro recording (QMK dynamic macros): A = record 1, S = stop, D = play 1
    println!("\n-- record a macro on the keyboard itself (no PC software) --");
    for (cand_rec, cand_stop, cand_play) in [(0x7C53u16, 0x7C57u16, 0x7C55u16), (0x7C53, 0x7C55, 0x7C54)] {
        set(&mut s, 0, A, cand_rec); set(&mut s, 0, S, cand_stop); set(&mut s, 0, D, cand_play);
        reports(&mut s);
        tap(&mut s, A, 30.0); tap(&mut s, H, 30.0); tap(&mut s, I, 30.0); tap(&mut s, S, 30.0); s.run_ms(100.0);
        let during = typed(&reports(&mut s));
        tap(&mut s, D, 30.0); s.run_ms(500.0);
        let play = typed(&reports(&mut s));
        println!("rec {cand_rec:04x} stop {cand_stop:04x} play {cand_play:04x}: while recording typed \"{during}\", playback typed \"{play}\"");
    }

    // VIA macros: text stored in the keyboard's macro buffer, MACRO_0 on A
    println!("\n-- VIA macro stored on the keyboard --");
    let text = b"hi\0";
    let mut p = vec![0x0F, 0x00, 0x00, text.len() as u8]; p.extend_from_slice(text);
    s.via(&p);
    let rb = s.via(&[0x0E, 0x00, 0x00, 0x08]).unwrap();
    set(&mut s, 0, A, 0x7700);
    reports(&mut s);
    tap(&mut s, A, 30.0); s.run_ms(500.0);
    println!("buffer reads back {:02x?}; MACRO_0 typed \"{}\"", &rb[4..10], typed(&reports(&mut s)));
    let ops: Vec<_> = s.m.board.flashctl.ops.iter().map(|o| o.1).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    println!("flash areas written during all this: {ops:x?} (all must be settings, 0x70000+)");
}

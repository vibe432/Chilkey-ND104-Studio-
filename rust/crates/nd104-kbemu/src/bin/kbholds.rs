//! Map every "held longer than N ms" check in the stock firmware to the button combination that uses it.
use nd104_kbemu::session::Session;
pub const SITES: [(u32, u32); 17] = [(0xa998, 4999), (0x1555c, 2999), (0x15592, 2999), (0x155c8, 2999), (0x155fe, 2999), (0x1563c, 2999), (0x1566e, 2999), (0x156a2, 2999), (0x156d8, 2999), (0x1572e, 2999), (0x15784, 2999), (0x157b6, 2999), (0x161ee, 2999), (0x16318, 2999), (0x24006, 1999), (0x25084, 2999), (0x29338, 4999)];
fn rt(a: u32) -> u32 { if (0x65ec..0x12958).contains(&a) { 0x2000_bc00 + (a - 0x65ec) } else { a } }
fn main() {
    let img = std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")).unwrap();
    const FN: (usize, usize) = (5, 10);
    let combos: Vec<(&str, Vec<(usize, usize)>, bool)> = vec![
        ("(nothing held)", vec![], true),
        ("Fn+Z", vec![FN, (4, 1)], false), ("Fn+X", vec![FN, (4, 2)], false), ("Fn+C", vec![FN, (4, 3)], false), ("Fn+V", vec![FN, (4, 4)], false),
        ("Fn+Q", vec![FN, (2, 1)], true), ("Fn+W", vec![FN, (2, 2)], true), ("Fn+Caps (battery)", vec![FN, (3, 0)], false),
        ("Fn+F13", vec![FN, (7, 9)], true), ("Fn+/", vec![FN, (4, 10)], true), ("Fn+Space", vec![FN, (5, 3)], true),
        ("Fn+Bksp (battery)", vec![FN, (7, 10)], false), ("Space+Bksp", vec![(5, 3), (7, 10)], true), ("Fn+Esc", vec![FN, (0, 0)], true),
        ("Fn+RShift+F13", vec![FN, (4, 11), (7, 9)], true), ("Fn+Calc", vec![FN, (7, 12)], true), ("Fn+Del", vec![FN, (2, 12)], true),
        ("Fn+M", vec![FN, (4, 7)], true), ("Fn+N", vec![FN, (4, 6)], true), ("Fn+Win", vec![FN, (5, 1)], true),
    ];
    for (name, keys, cable) in combos {
        let mut s = Session::new(&img);
        s.boot(6000.0).unwrap(); s.set_cable(cable); s.run_ms(800.0);
        s.m.breakpoints = SITES.iter().map(|x| rt(x.0)).collect();
        for k in &keys { s.key(k.0, k.1, true); s.run_ms(20.0); }
        let t0 = s.ms();
        let mut hit = vec![];
        while s.ms() - t0 < 6000.0 {
            s.run_ms(10.0);
            if let Some(h) = s.m.halted.take() {
                if let Some(x) = h.strip_prefix("breakpoint at ") {
                    let pc = u32::from_str_radix(x.trim_start_matches("0x"), 16).unwrap();
                    let site = SITES.iter().find(|x| rt(x.0) == pc).unwrap();
                    hit.push(format!("{:#x}({}ms) at {:.1}s", site.0, site.1 + 1, (s.ms() - t0) / 1000.0));
                    s.m.breakpoints.retain(|&b| b != pc);
                } else { hit.push(format!("[{h}]")); break; }
            }
        }
        println!("{name:18} -> {}", if hit.is_empty() { "-".into() } else { hit.join(", ") });
    }
}

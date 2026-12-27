//! Which time-constant sites run during a given combination (breakpoints on the lui).
use nd104_kbemu::session::Session;
fn rt(a: u32) -> u32 { if (0x65ec..0x12958).contains(&a) { 0x2000_bc00 + (a - 0x65ec) } else { a } }
fn run(name: &str, keys: &[(usize, usize)], hold: f64, cable: bool) {
    let sites = [(0x9550u32, 3000), (0x979e, 3000), (0x158c2, 3000), (0xb33c, 5000), (0xb394, 5000), (0x1537a, 5000), (0x2002e, 5000)];
    let mut s = Session::new(&std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")).unwrap());
    s.boot(6000.0).unwrap(); s.set_cable(cable); s.run_ms(1000.0);
    // baseline: what runs without the combo
    let mut base = std::collections::BTreeMap::new();
    let mut hits = std::collections::BTreeMap::new();
    for pass in 0..2 {
        s.m.breakpoints = sites.iter().map(|x| rt(x.0)).collect();
        if pass == 1 { for k in keys { s.key(k.0, k.1, true); s.run_ms(20.0); } }
        let t0 = s.ms();
        while s.ms() - t0 < hold {
            s.run_ms(10.0);
            if let Some(h) = s.m.halted.take() {
                if let Some(x) = h.strip_prefix("breakpoint at ") {
                    let pc = u32::from_str_radix(x.trim_start_matches("0x"), 16).unwrap();
                    let map = if pass == 0 { &mut base } else { &mut hits };
                    *map.entry(pc).or_insert(0) += 1;
                    s.m.breakpoints.retain(|&b| b != pc);
                } else { println!("halted {h}"); break; }
            }
        }
        if pass == 1 { for k in keys.iter().rev() { s.key(k.0, k.1, false); s.run_ms(20.0); } }
    }
    let name_of = |pc: u32| sites.iter().find(|x| rt(x.0) == pc).map(|x| format!("{:#x}({}ms)", x.0, x.1)).unwrap();
    println!("{name}: idle {:?} | during combo {:?}", base.keys().map(|&p| name_of(p)).collect::<Vec<_>>(), hits.keys().filter(|p| !base.contains_key(p)).map(|&p| name_of(p)).collect::<Vec<_>>());
}
fn main() {
    run("Space+Backspace", &[(5, 3), (7, 10)], 5500.0, true);
    run("Fn+Caps (battery)", &[(5, 10), (3, 0)], 3500.0, false);
    run("Fn+W", &[(5, 10), (2, 2)], 3500.0, true);
    run("Fn+Z", &[(5, 10), (4, 1)], 3500.0, false);
    run("Fn+F13", &[(5, 10), (7, 9)], 3500.0, true);
    run("Fn+/ (lamp test)", &[(5, 10), (4, 10)], 3500.0, true);
}

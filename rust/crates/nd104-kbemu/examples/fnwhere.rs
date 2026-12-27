//! Where does each Fn function keep its state? Press it physically, list changed saved-settings bytes (0x70000..0x70100)
//! and changed RAM bytes in the firmware's data area, then the same press again.
use nd104_kbemu::session::Session;
fn main() {
    let f = std::env::args().nth(1).unwrap_or(nd104_kbemu::fwpaths::stock());
    let mut s = Session::used(&std::fs::read(&f).unwrap(), 80);
    s.boot(6000.0).unwrap(); s.run_ms(500.0);
    let combos: [(&str, &[(usize, usize)], f64); 6] = [("Fn+M charging light", &[(5, 10), (4, 7)], 100.0), ("Fn+Calc calculator mode", &[(5, 10), (7, 12)], 100.0),
        ("Fn+\\ lights on/off", &[(5, 10), (6, 11)], 100.0), ("Fn+RS+H full light on battery", &[(5, 10), (4, 11), (3, 6)], 100.0),
        ("Fn+RS+L dynamic lighting", &[(5, 10), (4, 11), (3, 9)], 100.0), ("Fn+RS+Del typed keys", &[(5, 10), (4, 11), (2, 12)], 100.0)];
    for (name, keys, hold) in combos {
        for round in 0..2 {
            let fl0 = s.m.board.flash[0x70000..0x70100].to_vec(); let ram0 = s.m.board.ram[..0xC000].to_vec();
            for &(r, c) in keys { s.key(r, c, true); s.run_ms(30.0); }
            s.run_ms(hold);
            for &(r, c) in keys.iter().rev() { s.key(r, c, false); s.run_ms(20.0); }
            s.run_ms(3000.0);
            let fl: Vec<String> = (0..0x100).filter(|&i| fl0[i] != s.m.board.flash[0x70000 + i]).map(|i| format!("{:#x}:{:02x}->{:02x}", 0x70000 + i, fl0[i], s.m.board.flash[0x70000 + i])).collect();
            let rm: Vec<String> = (0..0xC000).filter(|&i| ram0[i] != s.m.board.ram[i] && i >= 0x1000 && i < 0x2400).map(|i| format!("{:#x}:{:02x}->{:02x}", 0x2000_0000 + i, ram0[i], s.m.board.ram[i])).collect();
            println!("{name} #{round}: flash {:?}\n      ram(0x20001000-0x20002400) {:?}", fl, &rm[..rm.len().min(12)]);
        }
    }
}

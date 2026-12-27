//! Call the firmware's own battery conversion (0x1822A) for several emulated battery levels; show the reset-reason register.
use nd104_kbemu::session::Session;
fn main() {
    let mut s = Session::new(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap());
    s.boot(6000.0).unwrap();
    s.set_cable(false); s.run_ms(500.0);
    let rr = nd104_kbemu::cpu::Bus::read(&mut s.m.board, 0x4000_1044, 1).unwrap_or(0xEE);
    println!("reset-reason register 0x40001044 = {rr:#x} (low 3 bits {})", rr & 7);
    for pct in [100u8, 80, 50, 20, 5, 1] {
        s.set_battery(pct); s.run_ms(50.0);
        let r = s.m.call(0x1822a, &[0], 20_000_000);
        println!("emulated {pct:>3}% (adc {}) -> firmware's conversion returns {:?}", nd104_kbemu::nd104::battery_adc(pct), r);
    }
}

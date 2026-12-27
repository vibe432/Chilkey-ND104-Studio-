use nd104_kbemu::session::Session;
fn main() {
    let img = std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap();
    let mut s = Session::new(&img);
    s.boot(6000.0).unwrap(); s.run_ms(1500.0);
    let mut s2 = Session::from_flash(s.m.board.flash.clone());
    s2.m.breakpoints = vec![0x1858c, 0x185ca];
    for _ in 0..4000 {
        s2.m.run(2000);
        if let Some(h) = s2.m.halted.take() {
            let pc = s2.m.cpu.pc;
            let ram = &s2.m.board.ram[0x2264..0x2264 + 0x5b];
            println!("{h}: buffer {}", nd104_kbemu::usb::hex(&ram[..24]));
            println!("   sum {:#x} stored {:#x}", ram[..0x5a].iter().fold(0u8, |a, b| a.wrapping_add(*b)), ram[0x5a]);
            println!("   flash 0x76000 {}", nd104_kbemu::usb::hex(&s2.m.board.flash[0x76000..0x76018]));
            println!("   flash 0x76000 byte 0x5a: {:#x}", s2.m.board.flash[0x7605a]);
            let ops: Vec<String> = s2.m.board.flashctl.ops.iter().rev().take(6).map(|(k, a)| format!("{k}@{a:x}")).collect();
            println!("   recent flash ops {:?} reads {:?}", ops, s2.m.board.flashctl.reads.iter().rev().take(4).collect::<Vec<_>>());
            s2.m.breakpoints.retain(|&b| b != pc);
        }
        if s2.m.breakpoints.is_empty() { break; }
    }
}

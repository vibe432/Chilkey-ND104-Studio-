//! custom-fx RE probe 3: raise the key (50) / bar (43) effect caps by 8 in memory, select the new numbers, see if the firmware copes.
use nd104_kbemu::session::Session;
fn setimm(img: &mut [u8], addr: u32, old: u32, new: u32) {
    let o = (addr - 0x6000) as usize; let w = u32::from_le_bytes(img[o..o + 4].try_into().unwrap());
    assert_eq!(w >> 20, old, "at {addr:#x}"); let w = (w & 0xfffff) | (new << 20); img[o..o + 4].copy_from_slice(&w.to_le_bytes());
}
fn main() {
    let mut img = std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap();
    for a in [0x1c28e, 0x1c32a, 0x1c34c] { setimm(&mut img, a, 50, 58); }
    for a in [0x19866, 0x19904, 0x19928, 0x18b90] { setimm(&mut img, a, 43, 51); }
    nd104_kbemu::patch::fix_dfu_crc(&mut img);
    let mut s = Session::used(&img, 80);
    s.boot(6000.0).unwrap(); s.run_ms(300.0);
    s.via(&[7, 3, 1, 255]); s.via(&[7, 3, 4, 0, 255]);
    { let mut pkt = vec![7u8, 3, 2, 55]; pkt.resize(32, 0); s.m.usb.out_queue.push_back((2, pkt)); s.m.breakpoints = vec![0x1c27e];
      let st = s.m.board.cycles; while s.m.halted.is_none() && s.m.board.cycles < st + 20_000_000 { s.m.run(2000); }
      println!("helper hit: {:?} a0 {} a1 {} ra {:#x} calls {:x?}", s.m.halted, s.m.cpu.x[10], s.m.cpu.x[11], s.m.cpu.x[1], s.m.recent_calls(12));
      s.m.breakpoints.clear(); s.m.halted = None;
      s.m.breakpoints = vec![0x1a740]; { let st = s.m.board.cycles; while s.m.halted.is_none() && s.m.board.cycles < st + 20_000_000 { s.m.run(2000); } println!("reset hit {:?} ra {:#x} calls {:x?}", s.m.halted, s.m.cpu.x[1], s.m.recent_calls(30)); s.m.breakpoints.clear(); s.m.halted = None; } for _ in 0..40 { s.run_ms(0.05); print!("{} ", s.m.board.ram[0x10a9]); } println!();
      let mut prevpc = 0; for _ in 0..5_000_000 { prevpc = s.m.cpu.pc; s.m.run(1); if s.m.board.ram[0x10a9] != 55 { println!("changed: prev pc {prevpc:#x} pc {:#x} wfi {} recent {:x?} calls {:x?}", s.m.cpu.pc, s.m.cpu.wfi, s.m.recent_pcs(), s.m.recent_calls(256).iter().filter(|c| c.0 < 0x2000f700 || c.0 > 0x2000f900).collect::<Vec<_>>()); println!("ra {:#x} sp {:#x} stack {:x?}", s.m.cpu.x[1], s.m.cpu.x[2], (0..24).map(|i| { let a = (s.m.cpu.x[2] - 0x20000000) as usize + i * 4; u32::from_le_bytes(s.m.board.ram[a..a + 4].try_into().unwrap()) }).collect::<Vec<_>>()); break; } } }
    for v in [13u8, 51, 55, 58] {
        s.via(&[7, 3, 2, v]); s.run_ms(800.0);
        let f0 = s.m.board.led_frame().unwrap_or_default(); s.run_ms(300.0); let f1 = s.m.board.led_frame().unwrap_or_default();
        println!("key {v}: get {:?} halted {:?} keys0..4 {:?} -> {:?} bar {:?}", &s.via(&[8, 3, 2]).unwrap()[..4], s.m.halted, &f0[..4], &f1[..4], &f1[115..122]);
    }
    for v in [5u8, 44, 48, 51] {
        s.via(&[7, 2, 2, v]); s.run_ms(800.0);
        let f1 = s.m.board.led_frame().unwrap_or_default();
        println!("bar {v}: get {:?} halted {:?} bar {:?} bottom {:?}", &s.via(&[8, 2, 2]).unwrap()[..4], s.m.halted, &f1[115..120], &f1[120..130]);
    }
    s.run_ms(5000.0); println!("after 5s halted {:?}", s.m.halted);
}

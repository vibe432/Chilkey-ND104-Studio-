use nd104_kbemu::customfx::{self, Design, Pattern};
use nd104_kbemu::session::Session;
fn main() {
    let img = std::fs::read(std::env::temp_dir().join("cfx-test.bin")).unwrap();
    let mut paint = Design { name: "paint".into(), pattern: Pattern::Paint, ..Design::default() };
    paint.paint = (0..115).map(|i| [(i * 37 % 256) as u8, (i * 91 % 256) as u8, (255 - i * 13 % 256) as u8]).collect();
    let fx = paint.compile();
    let mut s = Session::used(&img, 80);
    s.boot(6000.0).unwrap(); s.run_ms(300.0);
    s.via(&[7, 3, 1, 255]); s.via(&[7, 3, 2, 51]); s.run_ms(500.0);
    let f = s.m.board.led_frame().unwrap();
    let r = customfx::render(&fx, 0, 254, 128, 0);
    for i in 0..12 { println!("{i}: frame {:?} buf {:?} want {:?}", f[i], &s.m.board.ram[0x193c + 3 * i..0x193c + 3 * i + 3], customfx::on_usb(r[i])); }
    for i in 0..115 { let w = customfx::on_usb(r[i]); if (0..3).any(|k| (w[k] as i32 - f[i][k] as i32).abs() > 1) { println!("DIFF led {i}: frame {:?} want {:?}", f[i], w); } }
    println!("cfg {:02x?}", &s.m.board.ram[0x10a8..0x10af]);
    s.m.breakpoints = vec![0x53ccc, 0x53e04];
    for _ in 0..3 { s.m.halted = None; let st = s.m.board.cycles; while s.m.halted.is_none() && s.m.board.cycles < st + 5_000_000 { s.m.run(2000); }
        println!("{:?} ra {:#x}", s.m.halted, s.m.cpu.x[1]); s.m.breakpoints.retain(|&b| b != s.m.cpu.pc); }
}

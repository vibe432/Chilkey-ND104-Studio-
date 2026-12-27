//! custom-fx RE probe 4: brightness cap for keys and bar, who writes the LED array (0x2000193c), bar config bytes.
use nd104_kbemu::session::Session;
fn main() {
    let mut s = Session::used(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap(), 80);
    s.boot(6000.0).unwrap(); s.run_ms(300.0);
    s.via(&[7, 3, 2, 1]); s.via(&[7, 3, 4, 0, 0]);
    for v in [255u8, 200, 128, 64] { s.via(&[7, 3, 1, v]); s.run_ms(400.0); let f = s.m.board.led_frame().unwrap(); println!("key solid white v{v}: {:?} buf {:?} cfg {:02x?}", f[40], &s.m.board.ram[0x193c + 40 * 3..0x193c + 40 * 3 + 3], &s.m.board.ram[0x10a8..0x10af]); }
    s.via(&[7, 2, 2, 1]); s.via(&[7, 2, 4, 0, 0]);
    for v in [255u8, 128] { s.via(&[7, 2, 1, v]); s.run_ms(400.0); let f = s.m.board.led_frame().unwrap(); println!("bar static white v{v}: {:?} {:?} buf {:?} cfg {:02x?}", f[116], f[125], &s.m.board.ram[0x193c + 116 * 3..0x193c + 116 * 3 + 3], &s.m.board.ram[0x1080..0x1088]); }
    for sp in [0u8, 128, 255] { s.via(&[7, 3, 3, sp]); s.via(&[7, 2, 3, sp]); s.run_ms(100.0); println!("speed {sp}: keycfg {:02x?} barcfg {:02x?}", &s.m.board.ram[0x10a8..0x10af], &s.m.board.ram[0x1080..0x1088]); }
    s.via(&[7, 3, 1, 255]); s.run_ms(100.0);
    s.m.board.watch = vec![(0x2000193c + 40 * 3, 0x2000193c + 40 * 3 + 1), (0x2000193c + 116 * 3, 0x2000193c + 116 * 3 + 1)];
    s.via(&[7, 3, 4, 85, 255]); s.via(&[7, 2, 4, 85, 255]); s.run_ms(60.0);
    s.m.board.watch.clear();
    println!("keys lit on battery? cable test:"); s.set_cable(false); s.run_ms(1500.0); let f = s.m.board.led_frame().unwrap_or_default(); println!("unplugged key40 {:?} bar {:?}", f.get(40), f.get(116));
}

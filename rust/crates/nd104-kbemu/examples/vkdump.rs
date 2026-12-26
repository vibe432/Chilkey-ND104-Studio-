use nd104_kbemu::session::Session;
fn main() {
    let mut s = Session::used(&std::fs::read(std::env::args().nth(1).unwrap()).unwrap(), 80);
    s.boot(6000.0).unwrap(); s.run_ms(300.0);
    let d = |s: &Session| s.m.board.ram[0xB1B0..0xB1E0].iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ");
    println!("after boot   0x2000B1B0: {}", d(&s));
    s.run_ms(2000.0);
    println!("2 s later    0x2000B1B0: {}", d(&s));
    let sp = s.m.cpu.x[2]; println!("sp {sp:#x}");
}

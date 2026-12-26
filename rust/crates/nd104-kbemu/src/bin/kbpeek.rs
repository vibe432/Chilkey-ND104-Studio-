use nd104_kbemu::session::{parse_pin, Session};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let img = std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")).unwrap();
    let mut s = Session::new(&img);
    s.boot(5000.0).unwrap();
    let mut i = 1;
    let mut presses = vec![];
    while i < a.len() && a[i].contains('-') {
        let (p, q) = a[i].split_once('-').unwrap();
        presses.push((parse_pin(p).unwrap(), parse_pin(q).unwrap()));
        i += 1;
    }
    for &(p, q) in &presses { s.press(p, q); }
    s.run_ms(60.0);
    for x in &a[i..] {
        let (ad, n) = x.split_once('+').unwrap_or((x, "16"));
        let ad = u32::from_str_radix(ad.trim_start_matches("0x"), 16).unwrap();
        let n: usize = n.parse().unwrap();
        let o = (ad - 0x2000_0000) as usize;
        println!("{ad:#x}: {}", nd104_kbemu::usb::hex(&s.m.board.ram[o..o + n]));
    }
    println!("kbd reports: {:?}", s.take_reports(1).iter().map(|d| nd104_kbemu::usb::hex(d)).collect::<Vec<_>>());
}

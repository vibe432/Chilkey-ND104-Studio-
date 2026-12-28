//! VIA channel 0 (the official keyboard settings, 08 00 04 <sub>): which sub-settings answer, and with what value?
use nd104_kbemu::session::Session;
fn main() {
    let mut s = Session::used(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap(), 80);
    s.boot(6000.0).unwrap(); s.run_ms(300.0);
    for id in [4u8, 1, 2, 3, 5, 6] {
        let mut line = vec![];
        for sub in 0u8..=40 {
            if let Some(r) = s.via(&[0x08, 0x00, id, sub]) { if r[0] != 0xFF { line.push(format!("{sub}={:02x?}", &r[4..7])); } }
        }
        println!("08 00 {id:02x} <sub>: {}", if line.is_empty() { "nothing".into() } else { line.join(" ") });
    }
}

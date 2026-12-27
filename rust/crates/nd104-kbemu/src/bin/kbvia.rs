use nd104_kbemu::session::Session;
fn main() {
    let mut s = Session::new(&std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin")).unwrap());
    s.boot(6000.0).unwrap();
    for ch in 0..8u8 {
        for id in 1..8u8 {
            let r = s.via(&[0x08, ch, id]);
            println!("ch{ch} id{id}: {:?}", r.map(|r| nd104_kbemu::usb::hex(&r[..8])));
        }
    }
}

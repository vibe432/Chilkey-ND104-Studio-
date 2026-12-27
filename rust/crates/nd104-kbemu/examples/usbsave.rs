//! Same lighting commands over plain USB on stock firmware: brightness rounding and what 'save' writes.
use nd104_kbemu::session::Session;
fn main() {
    let mut s = Session::used(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap(), 80);
    s.boot(6000.0).unwrap(); s.run_ms(500.0);
    s.via(&[0x07, 0x03, 0x01, 60]);
    println!("USB: set 60 -> reads {:?}", s.via(&[0x08, 0x03, 0x01]).map(|r| r[3]));
    for save in [vec![0x09u8, 0x03], vec![0x09, 0x03, 0x01], vec![0x09, 0x00]] {
        let o = s.m.board.flashctl.ops.len();
        s.via(&save); s.run_ms(1500.0);
        println!("USB save {:02x?}: {} flash ops {:x?}", save, s.m.board.flashctl.ops.len() - o, s.m.board.flashctl.ops[o..].iter().map(|x| x.1).collect::<std::collections::BTreeSet<_>>());
    }
}

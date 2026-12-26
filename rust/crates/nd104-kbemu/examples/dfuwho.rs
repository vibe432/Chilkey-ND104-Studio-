//! Who writes the update-mode marker? LShift+RShift+B, stop at the first flash operation, print the call chain.
use nd104_kbemu::session::Session;
fn main() {
    let mut s = Session::used(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap(), 80);
    s.boot(6000.0).unwrap(); s.run_ms(300.0);
    let n0 = s.m.board.flashctl.ops.len();
    s.key(4, 0, true); s.run_ms(10.0); s.key(4, 11, true); s.run_ms(10.0); s.key(4, 5, true);
    for _ in 0..200000 {
        s.m.run(200);
        if s.m.board.flashctl.ops.len() > n0 {
            println!("flash op {:x?} at pc {:#x}", s.m.board.flashctl.ops[n0], s.m.cpu.pc);
            println!("calls (from, to): {:x?}", s.m.calls);
            println!("recent pcs: {:x?}", &s.m.recent[..16]);
            return;
        }
    }
    println!("no flash op seen");
}

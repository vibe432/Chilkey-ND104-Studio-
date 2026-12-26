//! Which lighting effect numbers does the keyboard accept? Keys (VIA channel 3) and light bar (channel 2).
use nd104_kbemu::session::Session;
fn main() {
    let mut s = Session::used(&std::fs::read(nd104_kbemu::fwpaths::stock()).unwrap(), 80);
    s.boot(6000.0).unwrap(); s.run_ms(300.0);
    for ch in [3u8, 2] {
        let mut acc = vec![];
        for n in 0u8..50 { s.via(&[7, ch, 2, n]); s.run_ms(30.0); let r = s.via(&[8, ch, 2]).map(|v| v[3]); acc.push((n, r)); }
        println!("channel {ch}: {}", acc.iter().map(|(n, r)| format!("{n}->{}", r.map(|x| x.to_string()).unwrap_or("?".into()))).collect::<Vec<_>>().join(" "));
    }
}

//! Print the screen space report for the saved selection (what Studio's meter shows).
fn main() {
    let o = nd104_core::config::FirmwareOptions::from_config(&nd104_core::config::Config::load());
    let t = std::time::Instant::now();
    let s = nd104_core::firmware::space(&o, &|_, _| {}, &|| false).unwrap();
    println!("used {} of {} bytes ({:.0}%) in {:.0?}", s.used, s.budget, s.used as f64 * 100.0 / s.budget as f64, t.elapsed());
    let mut v: Vec<_> = s.cost.iter().filter(|c| *c.1 > 0).collect(); v.sort_by(|a, b| b.1.cmp(a.1));
    for (k, c) in v { println!("{:>7}  {k}{}", c, if o.on(k) { "" } else { "  (off: would add)" }); }
    let (u, b) = nd104_core::kbfirmware::Which::Bridge.space();
    println!("keyboard chip: {u} of {b}");
}

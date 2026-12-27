//! kbcheck: "is this firmware safe to flash onto my ND104?"  Exit code 0 = safe.
//!   kbcheck my.bin                      check on a blank (factory) keyboard
//!   kbcheck my.bin --from current.bin   simulate the real flash from a keyboard running current.bin
use nd104_kbemu::session::Session;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let Some(path) = args.get(1).filter(|a| !a.starts_with("--")) else {
        eprintln!("usage: kbcheck <firmware.bin> [--from <currently-installed.bin>]");
        std::process::exit(2);
    };
    let img = std::fs::read(path).expect("read firmware");
    let from = args.iter().position(|a| a == "--from").and_then(|i| args.get(i + 1)).cloned()
        .unwrap_or_else(|| nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin").into());
    let cur = std::fs::read(&from).expect("read currently installed firmware");
    let mut running = Session::new(&cur);
    let (rep, _) = nd104_kbemu::flash::simulate(&mut running, &img, path, &mut |l| println!("{l}"));
    std::process::exit(if rep.safe { 0 } else { 1 });
}

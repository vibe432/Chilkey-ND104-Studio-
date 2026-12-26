//! kbpatch <in.bin> <out.bin> <patch> [<patch>...]   apply named patches (then run kbcheck on out.bin)
//! kbpatch --list                                    show the patches
use nd104_kbemu::patch::{apply, dfu_crc_ok, PATCHES};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.is_empty() || a[0] == "--list" {
        for p in PATCHES { println!("{:18} {}", p.name, p.why); }
        return;
    }
    if a.len() < 3 { eprintln!("usage: kbpatch <in.bin> <out.bin> <patch>..."); std::process::exit(2); }
    let img = std::fs::read(&a[0]).expect("read input");
    if !dfu_crc_ok(&img) { eprintln!("input file's DFU suffix CRC is already wrong - refusing"); std::process::exit(1); }
    let names: Vec<&str> = a[2..].iter().map(|s| s.as_str()).collect();
    match apply(&img, &names) {
        Ok(out) => {
            std::fs::write(&a[1], &out).expect("write output");
            let changed = img.iter().zip(&out).filter(|(x, y)| x != y).count();
            println!("wrote {} ({} bytes changed incl. the DFU CRC; CRC ok: {}). Now run: kbcheck {}", a[1], changed, dfu_crc_ok(&out), a[1]);
        }
        Err(e) => { eprintln!("refused: {e}"); std::process::exit(1); }
    }
}

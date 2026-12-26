//! kbprobe: map the ND104 switch matrix by closing pin pairs and asking the firmware (VIA)
//! which matrix position is pressed, and which HID keycode it sends.
use nd104_kbemu::session::{pin_name, Session};
use nd104_kbemu::usb::hex;

const DRIVE: [&str; 16] = ["PA12", "PB7", "PB16", "PB17", "PB6", "PB5", "PB4", "PB3", "PB2", "PB18", "PB19", "PB20", "PB21", "PB22", "PB0", "PB1"];

fn main() {
    let fw = std::env::args().nth(1).unwrap_or_else(|| nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin").into());
    let mut s = Session::new(&std::fs::read(fw).unwrap());
    s.boot(5000.0).expect("boot");
    eprintln!("booted at {:.0} ms", s.ms());
    // VIA switch-matrix-state sanity check with nothing pressed
    let r = s.via(&[0x02, 0x03]);
    eprintln!("matrix state idle: {:?}", r.as_ref().map(|d| hex(d)));
    let drive: Vec<u8> = DRIVE.iter().map(|p| nd104_kbemu::session::parse_pin(p).unwrap()).collect();
    let sense: Vec<u8> = ["PA4", "PA5", "PA6", "PA0", "PA1", "PA2", "PA3", "PB8"].iter().map(|p| nd104_kbemu::session::parse_pin(p).unwrap()).collect();
    let only = std::env::args().nth(2);
    for &d in &drive {
        if only.as_deref().is_some_and(|o| o != pin_name(d)) { continue; }
        for &sn in &sense {
            s.press(d, sn);
            s.run_ms(40.0);
            let o = (0x2000_5cb8u32 - 0x2000_0000) as usize;
            let st: Vec<u8> = [0u8, 0].iter().copied().chain(s.m.board.ram[o..o + 16].chunks(2).flat_map(|c| [c[1], c[0]])).collect();
            let kb = s.take_reports(1);
            let nk = s.take_reports(3);
            s.release(d, sn);
            s.run_ms(40.0);
            s.take_reports(1);
            s.take_reports(3);
            let mut pos = vec![];
            for row in 0..14 {
                let v = u16::from_be_bytes([st.get(2 + 2 * row).copied().unwrap_or(0), st.get(3 + 2 * row).copied().unwrap_or(0)]);
                for c in 0..16 {
                    if v >> c & 1 != 0 { pos.push(format!("r{row}c{c}")); }
                }
            }
            let kbs: Vec<String> = kb.iter().map(|d| hex(d)).collect();
            let nks: Vec<String> = nk.iter().map(|d| hex(&d[..d.len().min(12)])).collect();
            if !pos.is_empty() || !kbs.is_empty() || !nks.is_empty() {
                println!("{} x {}: matrix {:?} kbd {:?} ep3 {:?}", pin_name(d), pin_name(sn), pos, kbs, nks);
            }
        }
    }
}

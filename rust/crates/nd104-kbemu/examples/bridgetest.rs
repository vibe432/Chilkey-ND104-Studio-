//! Screen bridge patch: the screen sends configurator (VIA) commands over UART1 (A5 3C 00 len pkt chk) and gets the
//! answer back (A5 3C 00 20 reply chk). Acts as the screen, checks every answer and its real effect.
use nd104_kbemu::session::Session;

fn frame(cmd: u8, p: &[u8]) -> Vec<u8> { let mut f = vec![0xA5, cmd, 0, p.len() as u8]; f.extend_from_slice(p); let s: u32 = f[1..].iter().map(|&b| b as u32).sum(); f.push(((s ^ 0xFF) & 0xFF) as u8); f }
fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ") }

/// Send one bridge command from the "screen"; return the keyboard's 32-byte reply (checksum verified).
fn bridge(s: &mut Session, pkt: &[u8]) -> Option<Vec<u8>> {
    let t0 = s.m.board.uart_tx[1].len();
    s.m.board.uart_rx[1].extend(frame(0x3C, pkt));
    for _ in 0..300 {
        s.run_ms(1.0);
        let t = &s.m.board.uart_tx[1][t0..];
        if let Some(i) = t.windows(4).position(|w| w == [0xA5, 0x3D, 0x00, 0x20]) {
            if t.len() >= i + 37 {
                let f = &t[i..i + 37];
                let sum: u32 = f[1..36].iter().map(|&b| b as u32).sum();
                if ((sum ^ 0xFF) & 0xFF) as u8 != f[36] { println!("   BAD CHECKSUM in {}", hex(f)); return None; }
                return Some(f[4..36].to_vec());
            }
        }
    }
    None
}

fn main() {
    let fw = std::env::args().nth(1).expect("patched keyboard firmware");
    let mut s = Session::used(&std::fs::read(&fw).unwrap(), 80);
    s.boot(6000.0).unwrap(); s.run_ms(500.0);
    let (mut ok, mut bad) = (0, 0);
    let mut check = |c: bool, what: String| { if c { ok += 1; println!("  PASS  {what}"); } else { bad += 1; println!("  FAIL  {what}"); } };
    for ep in 1..=4 { s.take_reports(ep); }

    let r = bridge(&mut s, &[0x01]);
    check(r.as_ref().is_some_and(|r| r[..3] == [0x01, 0x00, 0x0c]), format!("protocol version over the bridge: {}", r.map(|r| hex(&r[..4])).unwrap_or("no answer".into())));
    let host: usize = (1..=4).map(|ep| s.take_reports(ep).len()).sum();
    check(host == 0, format!("nothing sent to the computer for a bridge command ({host} reports)"));

    let b0 = bridge(&mut s, &[0x08, 0x03, 0x01]).map(|r| r[3]);
    let newb = b0.map(|b| if b > 100 { 60 } else { 200 }).unwrap_or(200);
    let set = bridge(&mut s, &[0x07, 0x03, 0x01, newb]);
    let b1 = bridge(&mut s, &[0x08, 0x03, 0x01]).map(|r| r[3]);
    check(set.is_some() && b1.is_some_and(|b| (b as i32 - newb as i32).abs() <= 1), format!("lighting brightness {:?} -> set {newb} -> reads back {:?}", b0, b1));
    let usb = s.via(&[0x08, 0x03, 0x01]).map(|r| r[3]);
    check(usb == b1, format!("the same brightness seen over USB: {usb:?}"));
    let ops0 = s.m.board.flashctl.ops.len();
    let _ = bridge(&mut s, &[0x09, 0x03]);
    s.run_ms(1500.0);                                   // the firmware writes its settings ~1 s later (same over USB)
    check(s.m.board.flashctl.ops.len() > ops0 && s.m.board.flashctl.ops[ops0..].iter().all(|o| o.1 >= 0x70000), "save lighting: written to the settings area only".into());

    // remap A (layer 0, r3c1) to B and check the key really types B
    let k0 = bridge(&mut s, &[0x04, 0, 3, 1]).map(|r| (r[4] as u16) << 8 | r[5] as u16);
    let _ = bridge(&mut s, &[0x05, 0, 3, 1, 0x00, 0x05]);
    let k1 = bridge(&mut s, &[0x04, 0, 3, 1]).map(|r| (r[4] as u16) << 8 | r[5] as u16);
    for ep in 1..=4 { s.take_reports(ep); }
    s.key(3, 1, true); s.run_ms(40.0); s.key(3, 1, false); s.run_ms(60.0);
    let typed: Vec<u8> = s.take_reports(1).iter().flat_map(|r| r[2..].to_vec()).filter(|&c| c != 0).collect();
    check(k0 == Some(0x0004) && k1 == Some(0x0005) && typed.contains(&0x05), format!("remap A -> B from the screen: was {k0:04x?}, now {k1:04x?}, key types {typed:02x?}"));
    let _ = bridge(&mut s, &[0x05, 0, 3, 1, 0x00, 0x04]);     // put A back

    // knob on layer 0 (encoder 0): read it
    let enc = bridge(&mut s, &[0x14, 0, 0, 1]).map(|r| hex(&r[..6]));
    check(enc.is_some(), format!("knob mapping readable: {enc:?}"));

    // dangerous command refused
    let r = bridge(&mut s, &[0x0B]);
    s.run_ms(500.0);
    check(r.as_ref().is_some_and(|r| r[0] == 0xFF) && !s.m.entered_dfu && s.m.reboots == 0, format!("'jump to update mode' refused (reply {:?}, update mode {})", r.map(|r| r[0]), s.m.entered_dfu));

    // a longer-than-32 packet is cut, not overrun
    let long: Vec<u8> = std::iter::once(0x01u8).chain(std::iter::repeat(0xEE).take(50)).collect();
    let r = bridge(&mut s, &long);
    check(r.is_some() && s.m.halted.is_none(), format!("over-long packet handled: {}", r.map(|r| hex(&r[..3])).unwrap_or("no answer".into())));

    // old paths still work: 0xB0 from the screen still goes up to the computer as 0xBA; USB VIA fine
    for ep in 1..=4 { s.take_reports(ep); }
    s.m.board.uart_rx[1].extend(frame(0xB0, &[1, 2, 3]));
    s.run_ms(100.0);
    let up = s.take_reports(2);
    check(up.iter().any(|r| r[0] == 0xBA), format!("screen 0xB0 frame still forwarded to the computer as 0xBA ({} reports)", up.len()));
    check(s.via(&[0x01]).is_some_and(|r| r[..3] == [0x01, 0x00, 0x0c]), "VIA over USB still answers".into());

    // stress: 200 bridge commands back to back
    let mut answered = 0;
    for i in 0..200u32 { if bridge(&mut s, &[0x08, 0x03, (i % 4 + 1) as u8]).is_some() { answered += 1; } }
    check(answered == 200 && s.m.halted.is_none() && s.m.reboots == 0, format!("200 commands in a row: {answered} answered, no crash/restart"));
    println!("\n{ok} passed, {bad} failed");
    std::process::exit(if bad == 0 { 0 } else { 1 });
}

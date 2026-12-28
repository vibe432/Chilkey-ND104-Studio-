//! Safety checks for a keyboard firmware image, shared by kbcheck, the flash simulator and the GUI.
use crate::board::APP_BASE;
use crate::nd104::LAYER0;
use crate::session::Session;
use crate::usb::hex;

pub const DFU_REGION_END: u32 = 0x6000 + 114 * 4096; // dfu-util alt 0: "@InternalFlash /0x6000/114*4Kg"
pub const DATAFLASH: u32 = 0x70000;
pub const PRODUCT: &[u8] = b"VN001_314A108";

#[derive(Clone, Debug)]
pub struct Check {
    /// true = must pass to be safe to flash
    pub critical: bool,
    pub ok: bool,
    pub name: String,
    pub detail: String,
}

impl Check {
    pub fn line(&self) -> String {
        format!("{} {:<44} {}", if self.ok { "PASS" } else if self.critical { "FAIL" } else { "WARN" }, self.name, self.detail)
    }
}

fn chk(out: &mut Vec<Check>, log: &mut dyn FnMut(&Check), critical: bool, ok: bool, name: &str, detail: String) {
    let c = Check { critical, ok, name: name.into(), detail };
    log(&c);
    out.push(c);
}

/// Checks that need no emulation.
pub fn static_checks(img: &[u8], log: &mut dyn FnMut(&Check)) -> Vec<Check> {
    let mut v = vec![];
    let end = APP_BASE + img.len() as u32;
    chk(&mut v, log, true, !img.is_empty(), "file is not empty", format!("{} bytes", img.len()));
    if img.len() < 8 {
        return v;
    }
    let w0 = u32::from_le_bytes(img[..4].try_into().unwrap());
    let w1 = u32::from_le_bytes(img[4..8].try_into().unwrap());
    let looks_screen = (0x2000_0000..0x2010_0000).contains(&w0) && w1 & 1 == 1 && w1 < 0x10_0000;
    chk(&mut v, log, true, !looks_screen, "is a keyboard firmware (not the screen's)",
        if looks_screen { "this looks like the SCREEN firmware (ARM vector table). It goes to 5542:1000 at 0x8000, never to the keyboard".into() } else { "RISC-V image".into() });
    chk(&mut v, log, true, w0 & 0x7f == 0x6f, "starts with a jump to its reset code", format!("first word {w0:#010x}"));
    chk(&mut v, log, true, end <= DFU_REGION_END, "fits the DFU flash area (0x6000..0x78000)", format!("ends at {end:#x}"));
    chk(&mut v, log, false, end <= DATAFLASH, "does not overwrite saved settings (0x70000+)",
        if end <= DATAFLASH { format!("ends at {end:#x}") } else { "flashing will erase your keymap / lighting / pairing data".into() });
    let product = img.windows(PRODUCT.len()).any(|w| w == PRODUCT);
    chk(&mut v, log, false, product, "built for the ND104 (VN001_314A108)", if product { "product id found".into() } else { "product id missing: is this firmware for a different keyboard?".into() });
    v
}

/// Everything that needs the firmware running. `s` must be freshly created (not booted).
pub fn run_checks(s: &mut Session, log: &mut dyn FnMut(&Check)) -> Vec<Check> {
    let mut v = vec![];
    let boot = s.boot(6000.0);
    let booted = boot.is_ok();
    let detail = match &boot {
        Ok(()) => format!("USB configured {:.0} ms after power-on", s.ms()),
        Err(e) => {
            let log0 = &s.m.board.uart_tx[0];
            let tail = String::from_utf8_lossy(&log0[log0.len().saturating_sub(300)..]).replace('\n', " | ");
            format!("{e}. Last firmware output: {tail}")
        }
    };
    chk(&mut v, log, true, booted, "boots and connects over USB", detail);
    if !booted {
        return v;
    }
    let d = s.m.usb.desc.device.clone();
    let vidpid = d.get(8..12).map(|b| format!("{:02x}{:02x}:{:02x}{:02x}", b[1], b[0], b[3], b[2])).unwrap_or_default();
    chk(&mut v, log, false, vidpid == "6d67:016c", "USB id is the ND104 (6d67:016c)", vidpid.clone());
    let via = s.via(&[0x01]);
    chk(&mut v, log, false, via.as_ref().is_some_and(|r| r[0] == 1), "VIA / raw HID answers", via.map(|r| hex(&r[..3])).unwrap_or("no reply".into()));

    let (mut ok, mut silent, mut total) = (0, vec![], 0);
    for row in 0..8 {
        for col in 0..16 {
            let kc = LAYER0[row][col];
            if kc == 0 || (0x5200..0x5300).contains(&kc) {
                continue;
            }
            total += 1;
            s.tap(row, col, 25.0);
            let any = !s.take_reports(1).is_empty() | !s.take_reports(3).is_empty() | !s.take_reports(2).is_empty();
            if any { ok += 1 } else { silent.push(format!("r{row}c{col}({})", crate::nd104::legend(row, col))) }
            if s.m.halted.is_some() {
                break;
            }
        }
    }
    chk(&mut v, log, false, silent.is_empty(), "every key sends something", format!("{ok}/{total} {}", if silent.is_empty() { String::new() } else { format!("silent: {}", silent.join(" ")) }));
    s.knob(2, 3.0);
    s.run_ms(20.0);
    let cw = s.take_reports(3).len();
    s.knob(-2, 3.0);
    s.run_ms(20.0);
    let ccw = s.take_reports(3).len();
    chk(&mut v, log, false, cw > 0 && ccw > 0, "knob works both ways", format!("clockwise {cw} reports, counter-clockwise {ccw}"));
    let bad: Vec<_> = s.m.board.flashctl.ops.iter().filter(|(_, a)| *a < DATAFLASH).cloned().collect();
    chk(&mut v, log, true, bad.is_empty(), "never erases/writes its own code or the bootloader", if bad.is_empty() { "only EEPROM writes".into() } else { format!("{bad:x?}") });
    for i in 0..60 {
        s.tap(3, 1 + (i % 9), 15.0);
    }
    s.run_ms(1000.0);
    s.m.usb.reports.clear();
    let alive = s.m.halted.is_none() && s.via(&[0x01]).is_some();
    chk(&mut v, log, true, alive, "keeps running after 3 s of typing", s.m.halted.clone().unwrap_or("ok".into()));
    fn_checks(s, &mut v, log);
    // pull the USB cable and plug it back in, as a user would
    s.set_cable(false);
    s.run_ms(2000.0);
    let gone = !s.m.usb.attached && s.m.halted.is_none();
    s.set_cable(true);
    let t0 = s.ms();
    while !s.m.usb.configured && s.ms() - t0 < 4000.0 && s.m.halted.is_none() {
        s.run_ms(10.0);
    }
    let back = s.m.usb.configured && s.via(&[0x01]).is_some();
    chk(&mut v, log, true, gone && back, "survives USB cable unplug / replug",
        if back { format!("reconnected {:.0} ms after plugging back in", s.ms() - t0) } else { format!("did not reconnect: {}", s.m.halted.clone().unwrap_or("USB not configured within 4 s".into())) });
    // the important one, last because it ends the session
    let before = s.m.board.flashctl.ops.len();
    s.key(4, 0, true);
    s.run_ms(10.0);
    s.key(4, 11, true);
    s.run_ms(10.0);
    s.tap(4, 5, 100.0);
    s.run_ms(500.0);
    let dfu = s.m.entered_dfu;
    chk(&mut v, log, true, dfu, "LShift+RShift+B still enters update mode",
        if dfu { "bootloader magic written + reset: you can always reflash".into() } else { format!("did NOT reach update mode ({}) - you could get stuck with this firmware", s.m.halted.clone().unwrap_or("no reset".into())) });
    let ops: Vec<_> = s.m.board.flashctl.ops[before..].iter().filter(|(_, a)| *a < DATAFLASH).cloned().collect();
    let only_magic = ops.iter().all(|(c, a)| (*c == 0x20 && *a == 0x5000) || (*c == 0x02 && *a == 0x5f00));
    chk(&mut v, log, true, only_magic, "update-mode entry only touches the magic sector", format!("{ops:x?}"));
    v
}

pub fn verdict(checks: &[Check]) -> (bool, usize, usize) {
    let fails = checks.iter().filter(|c| c.critical && !c.ok).count();
    let warns = checks.iter().filter(|c| !c.critical && !c.ok).count();
    (fails == 0, fails, warns)
}

/// Press `keys` together (in order, 30 ms apart), hold, release in reverse.
fn combo(s: &mut Session, keys: &[(usize, usize)], hold: f64) {
    for k in keys { s.key(k.0, k.1, true); s.run_ms(30.0); }
    s.run_ms(hold);
    for k in keys.iter().rev() { s.key(k.0, k.1, false); s.run_ms(30.0); }
    s.run_ms(400.0);
}

fn screen_frames(s: &Session, from: usize) -> Vec<(u8, Vec<u8>)> {
    let mut l = crate::screenlink::ScreenLink::default();
    l.feed(&s.m.board.uart_tx[1][from..]);
    l.frames.into_iter().filter(|(c, _)| *c != 0x35 && *c != 0x3a).collect()
}

/// The Fn functions from the official manual (verified against the stock firmware). Each
/// toggles back, so the keyboard ends in the state it started in. Not critical: a modified
/// firmware may change them on purpose, but you should know.
fn fn_checks(s: &mut Session, v: &mut Vec<Check>, log: &mut dyn FnMut(&Check)) {
    use crate::nd104::kb_state;
    const FN: (usize, usize) = (5, 10);
    const RS: (usize, usize) = (4, 11);
    let via = |s: &mut Session, ch: u8, id: u8| s.via(&[0x08, ch, id]).map(|r| r[3]).unwrap_or(0);
    // backlight
    let b0 = via(s, 3, 1);
    combo(s, &[FN, (5, 12)], 80.0);
    let b1 = via(s, 3, 1);
    combo(s, &[FN, (4, 12)], 80.0);
    let b2 = via(s, 3, 1);
    chk(v, log, false, b1 < b0 && b2 > b1, "Fn + Down / Up change the backlight brightness", format!("{b0} -> {b1} -> {b2}"));
    let e0 = via(s, 3, 2);
    combo(s, &[FN, (6, 10)], 80.0);
    let e1 = via(s, 3, 2);
    chk(v, log, false, e1 != e0, "Fn + ] changes the backlight effect", format!("effect {e0} -> {e1}"));
    let bb0 = via(s, 2, 1);
    combo(s, &[FN, RS, (5, 12)], 80.0);
    let bb1 = via(s, 2, 1);
    combo(s, &[FN, RS, (4, 12)], 80.0);
    chk(v, log, false, bb1 < bb0, "Fn + Right Shift + Down dims the light bars", format!("{bb0} -> {bb1}"));
    // keyboard modes
    let n0 = kb_state(&s.m.board.ram).nkro;
    combo(s, &[FN, (4, 6)], 80.0);
    let n1 = kb_state(&s.m.board.ram).nkro;
    combo(s, &[FN, (4, 6)], 80.0);
    chk(v, log, false, n1 != n0 && kb_state(&s.m.board.ram).nkro == n0, "Fn + N toggles N-key rollover", format!("{n0} -> {n1}"));
    combo(s, &[FN, (5, 1)], 80.0);
    let locked = kb_state(&s.m.board.ram).win_lock;
    s.take_reports(1);
    s.tap(5, 1, 40.0);
    s.run_ms(100.0);
    let sent = s.take_reports(1).iter().any(|r| r[0] & 0x08 != 0);
    combo(s, &[FN, (5, 1)], 80.0);
    chk(v, log, false, locked && !sent && !kb_state(&s.m.board.ram).win_lock, "Fn + Win locks the Windows key", format!("locked {locked}, Win sent while locked {sent}"));
    combo(s, &[FN, (2, 2)], 3500.0);
    let mac = kb_state(&s.m.board.ram).mac;
    combo(s, &[FN, (2, 1)], 3500.0);
    chk(v, log, false, mac && !kb_state(&s.m.board.ram).mac, "Fn + W / Q (hold 3 s) switch Mac / Windows", format!("mac after Fn+W {mac}"));
    // screen
    let p = s.m.board.uart_tx[1].len();
    combo(s, &[FN, (6, 4)], 80.0);
    let pg = screen_frames(s, p).iter().any(|(c, d)| *c == 0x39 && d.get(1) == Some(&2));
    chk(v, log, false, pg, "Fn + PgUp sends 'next page' to the screen", if pg { "ok".into() } else { "no 39 00 02 frame".into() });
    let p = s.m.board.uart_tx[1].len();
    s.key(FN.0, FN.1, true); s.run_ms(30.0); s.knob(1, 3.0); s.run_ms(60.0); s.key(FN.0, FN.1, false); s.run_ms(300.0);
    let turn = screen_frames(s, p).iter().any(|(c, _)| *c == 0x39);
    chk(v, log, false, turn, "Fn + turning the knob changes the screen page", if turn { "ok".into() } else { "no page frame".into() });
    let p = s.m.board.uart_tx[1].len();
    combo(s, &[FN, (6, 9)], 80.0);
    let off = screen_frames(s, p).iter().any(|(c, _)| *c == 0x32);
    combo(s, &[FN, (6, 9)], 80.0);
    chk(v, log, false, off, "Fn + knob press turns the screen on / off", if off { "ok".into() } else { "no 32 frame".into() });
    let p = s.m.board.uart_tx[1].len();
    combo(s, &[FN, (3, 12)], 80.0);
    let fr = screen_frames(s, p);
    let enter = fr.iter().any(|(c, d)| *c == 0x39 && d.get(1) == Some(&3));
    let calc = fr.iter().any(|(c, d)| *c == 0x39 && d.get(1) == Some(&0xa0));
    if calc {
        let p = s.m.board.uart_tx[1].len();
        combo(s, &[FN, (7, 12)], 80.0); // toggle the calculator back off
        let _ = p;
    }
    chk(v, log, false, enter && !calc, "Fn + Enter = screen menu 'enter' only", if calc { "also toggles the calculator (official firmware bug: missing break after LCD_ENTER; kbpatch lcd-enter-fix)".into() } else if enter { "ok".into() } else { "no enter frame".into() });
    s.take_reports(3);
    s.knob_press(true); s.run_ms(60.0); s.knob_press(false); s.run_ms(100.0);
    let mute = s.take_reports(3).iter().any(|r| r.get(1) == Some(&0xe2));
    chk(v, log, false, mute, "knob press = Mute", if mute { "ok".into() } else { "no Mute report".into() });
    // mode switch away and back (Bluetooth 1, then USB)
    combo(s, &[FN, (4, 1)], 80.0);
    let bt = kb_state(&s.m.board.ram).mode;
    combo(s, &[FN, (5, 3)], 80.0);
    let t0 = s.ms();
    while !s.m.usb.configured && s.ms() - t0 < 4000.0 { s.run_ms(20.0); }
    chk(v, log, false, bt == "Bluetooth" && s.m.usb.configured, "Fn + Z = Bluetooth 1, Fn + Space = back to USB", format!("after Fn+Z: {bt}; USB again: {}", s.m.usb.configured));
    let _ = hex;
}

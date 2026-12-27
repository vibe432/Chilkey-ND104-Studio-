//! Simulate flashing a new keyboard firmware the way it happens on the real ND104:
//! enter update mode from the firmware that is running, DFU-write the image at 0x6000
//! (keeping everything else in flash, e.g. your saved settings), reboot, and check it.
use crate::board::APP_BASE;
use crate::check::{self, Check, DATAFLASH, DFU_REGION_END};
use crate::session::Session;

pub struct FlashReport {
    pub lines: Vec<String>,
    pub checks: Vec<Check>,
    pub safe: bool,
}

/// `running` = the emulated keyboard as it is now (its flash/EEPROM state is used).
/// Returns the report and the new session running the flashed firmware (if it got that far).
pub fn simulate(running: &mut Session, image: &[u8], path: &str, progress: &mut dyn FnMut(&str)) -> (FlashReport, Option<Session>) {
    let mut lines = vec![];
    let mut checks = vec![];
    let say = |lines: &mut Vec<String>, s: String, progress: &mut dyn FnMut(&str)| {
        progress(&s);
        lines.push(s);
    };
    say(&mut lines, format!("== Simulated flash of {path} ({} bytes)", image.len()), progress);
    say(&mut lines, "-- 1. checking the file".into(), progress);
    let st = check::static_checks(image, &mut |c| progress(&c.line()));
    for c in &st {
        lines.push(c.line());
    }
    let static_ok = st.iter().all(|c| c.ok || !c.critical);
    checks.extend(st);
    if !static_ok {
        say(&mut lines, "STOP: the file itself is wrong; flashing it would fail or brick the keyboard.".into(), progress);
        return (FlashReport { lines, checks, safe: false }, None);
    }

    say(&mut lines, "-- 2. putting the keyboard in update mode (LShift+RShift+B on the CURRENT firmware)".into(), progress);
    if !running.m.entered_dfu {
        if !running.m.usb.configured && running.m.halted.is_none() {
            let _ = running.boot(6000.0);
        }
        running.key(4, 0, true);
        running.run_ms(10.0);
        running.key(4, 11, true);
        running.run_ms(10.0);
        running.tap(4, 5, 100.0);
        running.run_ms(500.0);
    }
    let in_dfu = running.m.entered_dfu;
    let c = Check {
        critical: true,
        ok: in_dfu,
        name: "current firmware enters update mode".into(),
        detail: if in_dfu { "DFU 5542:0104 \"@InternalFlash /0x6000/114*4Kg\"".into() } else { format!("it did not ({:?}); on a real keyboard you'd need another way into the bootloader", running.m.halted) },
    };
    say(&mut lines, c.line(), progress);
    checks.push(c);
    if !in_dfu {
        return (FlashReport { lines, checks, safe: false }, None);
    }

    say(&mut lines, "-- 3. dfu-util download (erase + write 4 KB pages from 0x6000)".into(), progress);
    let mut flash = running.m.board.flash.clone();
    let end = APP_BASE as usize + image.len();
    let pages = image.len().div_ceil(4096);
    if end as u32 > DFU_REGION_END {
        say(&mut lines, format!("FAIL dfu-util would stop: image ends at {end:#x}, past the 0x78000 limit"), progress);
        return (FlashReport { lines, checks, safe: false }, None);
    }
    let erase_end = APP_BASE as usize + pages * 4096;
    flash[APP_BASE as usize..erase_end].fill(0xff);
    flash[APP_BASE as usize..end].copy_from_slice(image);
    if erase_end as u32 > DATAFLASH {
        say(&mut lines, format!("WARN pages up to {erase_end:#x} overlap saved settings at 0x70000: keymap/lighting/pairing get wiped"), progress);
    }
    // the bootloader clears its "stay in DFU" magic after a good download and starts the app
    flash[0x5000..0x6000].fill(0xff);
    say(&mut lines, format!("ok   erased + wrote {pages} pages (0x6000..{erase_end:#x}); bootloader, 0x70000+ settings and factory info kept"), progress);

    say(&mut lines, "-- 4. reboot into the new firmware (your existing settings are kept) and test it".into(), progress);
    let mut s = Session::from_flash(flash.clone());
    let rc = check::run_checks(&mut s, &mut |c| progress(&c.line()));
    for c in &rc {
        lines.push(c.line());
    }
    checks.extend(rc);
    let (safe, fails, warns) = check::verdict(&checks);
    if safe {
        say(&mut lines, format!("== SAFE TO FLASH ({warns} warning(s)). On the real keyboard:"), progress);
        say(&mut lines, "   1. press LShift+RShift+B (keyboard on USB)".into(), progress);
        say(&mut lines, format!("   2. dfu-util -a 0 -d 5542:0104 -s 0x6000:leave -D \"{path}\""), progress);
        say(&mut lines, "   undo: same command with official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin".into(), progress);
    } else {
        say(&mut lines, format!("== DO NOT FLASH: {fails} critical problem(s) above."), progress);
    }
    // hand back a fresh session running the new firmware so it can be tried interactively
    let fresh = Session::from_flash(flash);
    (FlashReport { lines, checks, safe }, Some(fresh))
}

/// What the keyboard's bootloader does for `dfu-util -a 0 -d 5542:0104 -s 0x6000:leave -D file`:
/// erase + write 4 KB pages from 0x6000 (everything else in flash, e.g. saved settings, is kept),
/// clear the "stay in DFU" magic and start the application. Returns dfu-util-like log lines, or
/// an error if dfu-util itself would refuse the download.
pub fn dfu_download(flash: &mut [u8], image: &[u8]) -> Result<Vec<String>, String> {
    let mut log = vec![];
    if image.is_empty() {
        return Err("dfu-util: file is empty".into());
    }
    let end = APP_BASE as usize + image.len();
    if end as u32 > DFU_REGION_END {
        return Err(format!("dfu-util: Last page at 0x{:08x} is not writeable (image ends at {end:#x}, alt 0 is \"@InternalFlash /0x6000/114*4Kg\")", end - 1));
    }
    let pages = image.len().div_ceil(4096);
    log.push("Opening DFU capable USB device... ID 5542:0104".into());
    log.push("Device DFU version 011a, alt 0 name \"@InternalFlash /0x6000/114*4Kg\"".into());
    log.push(format!("Downloading element to address = 0x00006000, size = {}", image.len()));
    let erase_end = APP_BASE as usize + pages * 4096;
    flash[APP_BASE as usize..erase_end].fill(0xff);
    flash[APP_BASE as usize..end].copy_from_slice(image);
    log.push(format!("Erase   [=========================] 100%  ({pages} pages, 0x6000..{erase_end:#x})"));
    log.push(format!("Download[=========================] 100%  {} bytes", image.len()));
    if erase_end as u32 > DATAFLASH {
        log.push("WARNING: the image reached 0x70000 - saved settings (keymap, lighting, pairing) were erased".into());
    }
    flash[0x5000..0x6000].fill(0xff); // bootloader clears its "stay in DFU" flag
    log.push("Download done. Submitting leave request... the keyboard restarts on the new firmware".into());
    Ok(log)
}

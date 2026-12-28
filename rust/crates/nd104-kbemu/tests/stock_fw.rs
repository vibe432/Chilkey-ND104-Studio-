//! End-to-end tests against the official V3.0.14 firmware (skipped if the image is missing).
use nd104_kbemu::session::Session;

fn FW() -> String { nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin") }

fn boot() -> Option<Session> {
    let img = std::fs::read(FW()).ok()?;
    let mut s = Session::new(&img);
    s.boot(5000.0).expect("boot");
    Some(s)
}

#[test]
fn stock_firmware_end_to_end() {
    let Some(mut s) = boot() else { eprintln!("firmware image not found, skipping"); return };
    // enumeration matches the real device
    let d = &s.m.usb.desc;
    assert_eq!(&d.device[8..12], &[0x67, 0x6d, 0x6c, 0x01], "VID/PID 6D67:016C");
    assert!(d.strings.iter().any(|(_, t)| t == "vial:f64c2b3c"));
    assert_eq!(d.hid_ifaces.len(), 6);
    // VIA protocol version and official version string
    assert_eq!(&s.via(&[0x01]).unwrap()[..3], &[0x01, 0x00, 0x0c]);
    let v = s.via(&[0x11, 0x02, 0, 0, 0, 0, 0xbc, 0x60]).unwrap();
    assert_eq!(&v[8..15], b"V3.0.14");
    // a key: A (r3c1)
    s.tap(3, 1, 30.0);
    let r = s.take_reports(1);
    assert!(r.iter().any(|x| x[2] == 0x04), "A pressed: {r:?}");
    assert_eq!(r.last().unwrap()[2], 0, "A released");
    // knob: clockwise = volume up (0xE9), counter-clockwise = volume down (0xEA)
    s.knob(2, 3.0);
    s.run_ms(20.0);
    let up: Vec<_> = s.take_reports(3).into_iter().filter(|x| x[0] == 4 && x[1] == 0xe9).collect();
    assert_eq!(up.len(), 2);
    s.knob(-1, 3.0);
    s.run_ms(20.0);
    assert!(s.take_reports(3).iter().any(|x| x[0] == 4 && x[1] == 0xea));
    // knob press = mute, Calc button = Calculator (0x192)
    s.knob_press(true);
    s.run_ms(30.0);
    s.knob_press(false);
    s.run_ms(30.0);
    assert!(s.take_reports(3).iter().any(|x| x[0] == 4 && x[1] == 0xe2));
    s.tap(7, 12, 30.0);
    assert!(s.take_reports(3).iter().any(|x| x[0] == 4 && u16::from_le_bytes([x[1], x[2]]) == 0x192));
}

#[test]
fn dfu_update_round_trip() {
    let Some(mut s) = boot() else { return };
    // enter update mode the real way
    s.key(4, 0, true);
    s.run_ms(10.0);
    s.key(4, 11, true);
    s.run_ms(10.0);
    s.tap(4, 5, 100.0);
    s.run_ms(500.0);
    assert!(s.m.entered_dfu, "LShift+RShift+B must reach DFU");
    let eeprom_before = s.m.board.flash[0x70000..0x78000].to_vec();
    // dfu-util download of the V3.0.12 image, then leave -> it must boot and enumerate
    let img = std::fs::read(nd104_kbemu::fwpaths::p("official/VN001_314A108_1V0_RGB_TYPE1_20260526.bin")).unwrap();
    let mut flash = s.m.board.flash.clone();
    let log = nd104_kbemu::flash::dfu_download(&mut flash, &img).expect("download");
    assert!(log.iter().any(|l| l.contains("Download done")));
    assert_eq!(&flash[0x70000..0x78000], &eeprom_before[..], "saved settings kept");
    let mut n = nd104_kbemu::session::Session::from_flash(flash);
    n.boot(6000.0).expect("new firmware boots");
    let v = n.via(&[0x11, 0x02, 0, 0, 0, 0, 0xbc, 0x60]).unwrap();
    assert_eq!(&v[8..15], b"V3.0.12", "the downloaded firmware is the one running");
    // too-big image is refused like dfu-util
    let mut f2 = n.m.board.flash.clone();
    assert!(nd104_kbemu::flash::dfu_download(&mut f2, &vec![0u8; 0x80000]).is_err());
    // a corrupt image gets written but does not boot (brick detection)
    let mut bad = std::fs::read(FW()).unwrap();
    bad[0x20000..0x21000].fill(0);
    let mut f3 = n.m.board.flash.clone();
    nd104_kbemu::flash::dfu_download(&mut f3, &bad).unwrap();
    let mut b = nd104_kbemu::session::Session::from_flash(f3);
    assert!(b.boot(6000.0).is_err(), "corrupt firmware must not boot");
}

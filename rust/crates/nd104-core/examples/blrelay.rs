//! Send a screen command (np) over Bluetooth and listen for the answer on Bluetooth AND on the USB vendor channel.
use hidapi::HidApi;
use nd104_core::frames;
fn main() {
    let api = HidApi::new().unwrap();
    let bt = api.device_list().find(|d| d.product_string().is_some_and(|p| p.starts_with("ND104 BT")) && d.usage_page() == 0xFF60).unwrap().open_device(&api).unwrap();
    let usb = api.device_list().find(|d| d.vendor_id() == 0x6D67 && d.usage_page() == 0xFF60 && !matches!(d.bus_type(), hidapi::BusType::Bluetooth)).and_then(|d| d.open_device(&api).ok());
    let payload = [11u8, 0x49];                              // query: Settings on the screen?
    let f = frames::build_cmd(frames::NP_CMD, &payload, 2);
    let mut buf = vec![0u8; 33]; buf[0] = 2; buf[1..1 + f.len().min(32)].copy_from_slice(&f[..f.len().min(32)]);
    println!("frame {:02x?}", &f[..f.len().min(32)]);
    println!("write bt {:?}", bt.write(&buf));
    let t = std::time::Instant::now();
    while t.elapsed().as_millis() < 2500 {
        let mut rb = [0u8; 64];
        if let Ok(n) = bt.read_timeout(&mut rb, 50) { if n > 0 { println!("  BT  <- {} ms: {:02x?}", t.elapsed().as_millis(), &rb[..n.min(24)]); } }
        if let Some(u) = &usb { if let Ok(n) = u.read_timeout(&mut rb, 50) { if n > 0 { println!("  USB <- {} ms: {:02x?}", t.elapsed().as_millis(), &rb[..n.min(24)]); } } }
    }
}

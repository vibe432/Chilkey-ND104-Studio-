//! Bluetooth link probe: lists the keyboard's Bluetooth HID entries, sends a VIA "protocol version" request and a
//! screen query on report id 2, prints every report that comes back. usage: btprobe
use hidapi::HidApi;
fn main() {
    let api = HidApi::new().unwrap();
    for d in api.device_list() {
        if d.product_string().is_some_and(|p| p.contains("ND104")) {
            println!("{:?} bus {:?} vid {:04x} pid {:04x} usage {:04x}:{:04x} iface {} {:?}", d.product_string(), d.bus_type(), d.vendor_id(), d.product_id(), d.usage_page(), d.usage(), d.interface_number(), d.path());
        }
    }
    let Some(info) = api.device_list().find(|d| d.product_string().is_some_and(|p| p.starts_with("ND104 BT")) && d.usage_page() == 0xFF60) else { println!("no Bluetooth vendor channel"); return };
    let dev = info.open_device(&api).unwrap();
    for (what, req) in [("VIA protocol version", vec![0x01u8]), ("VIA get uptime", vec![0x02, 0x01])] {
        let mut buf = vec![0u8; 33]; buf[0] = 2; buf[1..1 + req.len()].copy_from_slice(&req);
        let r = dev.write(&buf);
        println!("-> {what}: write {:?}", r.map(|n| n));
        let t = std::time::Instant::now();
        while t.elapsed().as_millis() < 2000 {
            let mut rb = [0u8; 64];
            match dev.read_timeout(&mut rb, 200) { Ok(n) if n > 0 => println!("   <- {} ms: {:02x?}", t.elapsed().as_millis(), &rb[..n.min(20)]), _ => {} }
        }
    }
}

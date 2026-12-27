//! Pairing the keyboard with this PC over Bluetooth, done for the user: the screen tells the keyboard to go into
//! pairing mode (screen command 34, through the screen-keys keyboard firmware), then BlueZ (bluetoothctl) finds
//! "ND104 BTn", forgets any old pairing of it, pairs (no PIN: the keyboard has no display), trusts it so it reconnects
//! by itself after sleep, and connects. Linux only (Windows and macOS pair from their own Bluetooth settings).
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// One bluetoothctl session (its agent stays registered throughout): each line, then that long a wait.
fn btctl(script: &[(&str, u64)]) -> String {
    let Ok(mut c) = Command::new("bluetoothctl").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else { return String::new() };
    if let Some(mut i) = c.stdin.take() {
        for (l, ms) in script { let _ = writeln!(i, "{l}"); std::thread::sleep(Duration::from_millis(*ms)); }
        let _ = writeln!(i, "quit");
    }
    c.wait_with_output().map(|o| String::from_utf8_lossy(&o.stdout).replace("\x1b[0;92m", "").replace("\x1b[0m", "")).unwrap_or_default()
}

/// Addresses of devices BlueZ knows by this name.
fn known(name: &str) -> Vec<String> {
    let out = Command::new("bluetoothctl").arg("devices").output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    out.lines().filter_map(|l| { let mut w = l.splitn(3, ' '); (w.next() == Some("Device")).then_some(())?; let mac = w.next()?; (w.next()? == name).then(|| mac.to_string()) }).collect()
}

/// Has the system made an input device for it (its HID side is up: keys, and the vendor channel the engine uses)?
pub fn hid_up(name: &str) -> bool {
    std::fs::read_dir("/sys/class/hidraw").map(|d| d.flatten().any(|e| std::fs::read_to_string(e.path().join("device/uevent")).is_ok_and(|u| u.contains(&format!("HID_NAME={name}"))))).unwrap_or(false)
}

/// Is this address connected right now?
pub fn connected(mac: &str) -> bool {
    Command::new("bluetoothctl").args(["info", mac]).output().is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("Connected: yes"))
}

/// The keyboard's Bluetooth address if it's paired with this PC (any slot).
pub fn paired_keyboard() -> Option<String> {
    let out = Command::new("bluetoothctl").args(["devices", "Paired"]).output().ok()?;
    String::from_utf8_lossy(&out.stdout).lines().find(|l| l.contains("ND104 BT")).and_then(|l| l.split(' ').nth(1).map(str::to_string))
}

/// Pair Bluetooth slot 1-3. `tell` gets progress lines. Returns the keyboard's address.
pub fn pair(slot: u8, tell: &mut dyn FnMut(&str)) -> anyhow::Result<String> {
    anyhow::ensure!((1..=3).contains(&slot), "Bluetooth slot 1, 2 or 3");
    anyhow::ensure!(Command::new("bluetoothctl").arg("--version").output().is_ok(), "bluetoothctl isn't installed (BlueZ)");
    let name = format!("ND104 BT{slot}");
    let _ = Command::new("bluetoothctl").args(["power", "on"]).output();
    for mac in known(&name) { tell(&format!("forgetting the old pairing ({mac})")); let _ = Command::new("bluetoothctl").args(["remove", &mac]).output(); }
    // the keyboard into pairing mode: by the screen (cable), or the user holds Fn + Z/X/C
    let kb = crate::device::Device::keyboard();
    // (the screen talks to the keyboard only while its Settings page is up: show it, give the link a moment)
    let asked = kb.as_ref().ok().is_some_and(|kb| {
        let _ = kb.np(&[28, 0, 8]);
        std::thread::sleep(Duration::from_millis(3000));
        let ok = kb.np(&[34, slot - 1]).ok().flatten() == Some(0xFE);
        std::thread::sleep(Duration::from_millis(6000));   // (Settings stays up while the screen holds the keys: ~4 s)
        ok
    });
    if asked { tell(&format!("the keyboard is going into pairing mode on Bluetooth {slot} (about 4 s)")); }
    else { tell(&format!("hold Fn + {} for 3 seconds on the keyboard to start pairing", ["Z", "X", "C"][slot as usize - 1])); }
    // scan until it shows up (60 s)
    let mut scan = Command::new("bluetoothctl").args(["--timeout", "60", "scan", "on"]).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    let t = Instant::now();
    let mac = loop {
        if let Some(m) = known(&name).into_iter().next() { break Some(m); }
        if t.elapsed() > Duration::from_secs(60) { break None; }
        std::thread::sleep(Duration::from_millis(700));
    };
    if let Ok(kb) = &kb { let _ = kb.np(&[28, 0, 16]); }          // back to the clock
    let Some(mac) = mac else { let _ = scan.kill(); anyhow::bail!("{name} didn't show up: is the keyboard in pairing mode (its light blinking)?") };
    tell(&format!("found {name} ({mac}): pairing"));
    // exactly what works by hand: one session, agent registered, pair, trust, connect
    let (pair_l, trust_l, conn_l) = (format!("pair {mac}"), format!("trust {mac}"), format!("connect {mac}"));
    let out = btctl(&[("agent NoInputNoOutput", 500), ("default-agent", 1000), (&pair_l, 12000), (&trust_l, 2000), (&conn_l, 10000)]);
    let _ = scan.kill();
    let t = Instant::now();
    while !(connected(&mac) && hid_up(&name)) && t.elapsed() < Duration::from_secs(20) {   // one more connect if it isn't up yet
        let _ = btctl(&[("agent NoInputNoOutput", 500), ("default-agent", 500), (&conn_l, 8000)]);
    }
    anyhow::ensure!(connected(&mac) && hid_up(&name), "pairing didn't finish ({})", out.lines().filter(|l| l.contains("Failed") || l.contains("rror")).last().unwrap_or("the keyboard's HID side didn't come up"));
    tell(&format!("connected: {name} is paired and trusted (it reconnects by itself after sleep)"));
    Ok(mac)
}

/// Switch the keyboard's connection (0 USB, 1-3 Bluetooth 1-3, 4 2.4G), through the screen (cable or Bluetooth).
pub fn switch_link(n: u8) -> anyhow::Result<()> {
    anyhow::ensure!(n <= 4, "0 USB, 1-3 Bluetooth, 4 2.4G");
    let kb = crate::device::Device::screen_or_keyboard()?;
    let _ = kb.np(&[28, 0, 8]);                           // the screen talks to the keyboard while Settings is up
    std::thread::sleep(Duration::from_millis(3000));
    let st = kb.np(&[34, 0x10 | n])?;
    anyhow::ensure!(st == Some(0xFE), "the screen didn't take it ({st:?}): it needs the current screen firmware and the screen-keys keyboard firmware");
    std::thread::sleep(Duration::from_millis(5000));
    let _ = kb.np(&[28, 0, 16]);
    Ok(())
}

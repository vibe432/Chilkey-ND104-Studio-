//! System stats, drives + health, Wi-Fi and Bluetooth, with a backend per OS.
use crate::paths;

fn run(cmd: &str, args: &[&str]) -> String {
    let mut c = crate::proc::command(cmd);
    c.args(args);
    c.output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}

// ---------------------------------------------------------------- CPU / RAM / temperature
pub struct Stats { sys: sysinfo::System, comps: sysinfo::Components }

impl Default for Stats { fn default() -> Self { Self::new() } }

impl Stats {
    pub fn new() -> Stats {
        let mut sys = sysinfo::System::new();
        sys.refresh_cpu_usage();
        Stats { sys, comps: sysinfo::Components::new_with_refreshed_list() }
    }
    pub fn cpu_percent(&mut self) -> u8 {
        self.sys.refresh_cpu_usage();
        self.sys.global_cpu_usage().round().clamp(0.0, 100.0) as u8
    }
    /// (percent used, used GB, total GB)
    pub fn memory(&mut self) -> (u8, f64, f64) {
        self.sys.refresh_memory();
        let (u, t) = (self.sys.used_memory() as f64, self.sys.total_memory() as f64);
        (if t > 0.0 { (100.0 * u / t).round() as u8 } else { 0 }, u / 1e9, t / 1e9)
    }
    pub fn cpu_temp_c(&mut self) -> Option<f32> {
        self.comps.refresh();
        self.comps.iter()
            .filter(|c| { let l = c.label().to_lowercase(); l.contains("cpu") || l.contains("package") || l.contains("tctl") || l.contains("core") })
            .map(|c| c.temperature()).filter(|t| t.is_finite() && *t > 0.0).reduce(f32::max)
    }
}

// ---------------------------------------------------------------- drives
/// `dev`: the disk's device name (Linux "sdc"; empty where unknown). `mounts`: where its partitions are mounted.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct Drive { pub model: String, pub kind: String, pub free: u64, pub total: u64, pub used_pct: u8, pub health_level: u8, pub health: String,
                   pub dev: String, pub mounts: Vec<String> }

impl Drive {
    /// The computer runs from it (/, /home, /boot, C:, ...): it can't be ejected or checked.
    pub fn is_system(&self) -> bool {
        self.mounts.iter().any(|m| matches!(m.as_str(), "/" | "/home" | "/boot" | "/boot/efi" | "/efi" | "/usr" | "/var") || m.eq_ignore_ascii_case("C:\\"))
    }
}

fn gb(n: u64) -> String {
    let g = n as f64 / 1e9;
    if g >= 1000.0 { format!("{:.1} TB", g / 1000.0) } else if g >= 10.0 { format!("{g:.0} GB") } else { format!("{g:.1} GB") }
}

/// Up to 3 drives with free space and health; plus the screen's fields + numbers (text page 2).
/// Seconds since the computer started.
pub fn uptime_secs() -> u64 { sysinfo::System::uptime() }

pub fn drives() -> Vec<Drive> {
    #[cfg(target_os = "linux")] { linux::drives() }
    #[cfg(target_os = "windows")] { windows::drives() }
    #[cfg(target_os = "macos")] { macos::drives() }
}

pub fn drives_page() -> (Vec<String>, Vec<u8>) {
    let ds = drives();
    let mut f = vec![String::new(); 13];
    let mut n = vec![0u8; 8];
    let (mut free, mut total) = (0u64, 0u64);
    for (i, d) in ds.iter().take(3).enumerate() {
        f[i * 3] = d.model.clone();
        f[i * 3 + 1] = if d.total > 0 { format!("{} free", gb(d.free)) } else { "not mounted".into() };
        f[i * 3 + 2] = if d.kind.is_empty() { d.health.clone() } else { format!("{} - {}", d.kind, d.health) };
        n[i] = d.used_pct;
        n[4 + i] = d.health_level;
        free += d.free;
        total += d.total;
    }
    if total > 0 { f[12] = format!("{} free of {}", gb(free), gb(total)); }
    (f, n)
}

// ---------------------------------------------------------------- Wi-Fi
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct WifiNow { pub ssid: String, pub connected: bool, pub online: bool, pub signal_pct: u8, pub dbm: Option<i32>,
                     pub band: String, pub rate: String, pub ip: String, pub connected_s: Option<u64> }

pub fn wifi_now() -> WifiNow {
    #[cfg(target_os = "linux")] { linux::wifi() }
    #[cfg(target_os = "windows")] { windows::wifi() }
    #[cfg(target_os = "macos")] { macos::wifi() }
}

pub fn dur(sec: u64) -> String {
    let (m, h, d) = (sec / 60 % 60, sec / 3600 % 24, sec / 86400);
    if sec < 60 { format!("{sec}s") } else if d > 0 { format!("{d}d {h}h") } else if h > 0 { format!("{h}h {m}m") }
    else if m < 10 { format!("{m}m {}s", sec % 60) } else { format!("{m}m") }
}

/// Keeps "down today" and the last outage across restarts (wifi_state.json), like the Python engine.
pub struct WifiMonitor { st: serde_json::Map<String, serde_json::Value>, last_t: Option<f64>, online: Option<bool> }

impl Default for WifiMonitor { fn default() -> Self { Self::new() } }

impl WifiMonitor {
    pub fn new() -> Self {
        let st = std::fs::read_to_string(paths::wifi_state_file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        WifiMonitor { st, last_t: None, online: None }
    }

    pub fn poll(&mut self) -> (Vec<String>, Vec<u8>) {
        use serde_json::json;
        let now = chrono::Local::now();
        let t = now.timestamp() as f64;
        let today = now.format("%Y-%m-%d").to_string();
        if self.st.get("date").and_then(|v| v.as_str()) != Some(today.as_str()) {
            self.st = serde_json::Map::new();
            self.st.insert("date".into(), json!(today));
            self.st.insert("down".into(), json!(0.0));
            self.st.insert("outages".into(), json!(0));
        }
        let w = wifi_now();
        let up = w.connected && w.online;
        let getf = |m: &serde_json::Map<String, serde_json::Value>, k: &str| m.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
        if let (Some(lt), false) = (self.last_t, up) {
            let d = getf(&self.st, "down") + (t - lt);
            self.st.insert("down".into(), json!(d));
        }
        if self.online == Some(true) && !up {
            let o = getf(&self.st, "outages") + 1.0;
            self.st.insert("outages".into(), json!(o));
            self.st.insert("out_start".into(), json!(t));
        }
        if self.online == Some(false) && up {
            if let Some(s) = self.st.remove("out_start").and_then(|v| v.as_f64()) {
                self.st.insert("last_len".into(), json!(t - s));
                self.st.insert("last_end".into(), json!(t));
            }
        }
        self.online = Some(up);
        self.last_t = Some(t);
        let _ = paths::write_atomic(&paths::wifi_state_file(), serde_json::to_string(&self.st).unwrap().as_bytes());
        let status = if up { "ONLINE" } else if w.connected { "NO INTERNET" } else { "OFFLINE" };
        let det1 = [w.band.clone(), w.rate.clone(), if w.ip.is_empty() { String::new() } else { format!("IP {}", w.ip) }]
            .into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" - ");
        let det2 = if let Some(s) = self.st.get("out_start").and_then(|v| v.as_f64()) {
            format!("Offline for {}", dur((t - s) as u64))
        } else if let Some(e) = self.st.get("last_end").and_then(|v| v.as_f64()) {
            let when = chrono::DateTime::from_timestamp(e as i64, 0).map(|d| d.with_timezone(&chrono::Local).format("%-I:%M %p").to_string()).unwrap_or_default();
            format!("Last outage {} at {when} - {} today", dur(getf(&self.st, "last_len") as u64), getf(&self.st, "outages") as u32)
        } else { "No outages today".into() };
        let f = vec![if w.ssid.is_empty() { "Not connected".into() } else { w.ssid.clone() }, status.into(),
                     match (w.connected_s, up) { (Some(s), true) => dur(s), _ => "-".into() },
                     dur(getf(&self.st, "down") as u64),
                     w.dbm.map(|d| format!("{d} dBm")).unwrap_or_else(|| format!("{}%", w.signal_pct)),
                     det1, det2, String::new()];
        (f, vec![w.signal_pct, up as u8, 0, 0])
    }
}

// ---------------------------------------------------------------- Bluetooth
/// None = this computer gives no way to read/switch it.
pub fn bluetooth(set: Option<bool>) -> Option<bool> {
    #[cfg(target_os = "linux")] {
        if let Some(on) = set { run("bluetoothctl", &["power", if on { "on" } else { "off" }]); }
        let out = run("bluetoothctl", &["show"]);
        if !out.contains("Powered:") { return None; }
        Some(out.contains("Powered: yes"))
    }
    #[cfg(target_os = "windows")] {
        crate::winreg::bluetooth_radio(set)
    }
    #[cfg(target_os = "macos")] {
        if let Some(on) = set { run("blueutil", &["--power", if on { "1" } else { "0" }]); }
        match run("blueutil", &["--power"]).trim() { "1" => Some(true), "0" => Some(false), _ => None }
    }
}

// ================================================================ Linux
#[cfg(target_os = "linux")]
mod linux {
    use super::*;

    fn busctl(args: &[&str]) -> Option<serde_json::Value> {
        let mut a = vec!["--system", "--json=short"];
        a.extend_from_slice(args);
        serde_json::from_str::<serde_json::Value>(&run("busctl", &a)).ok().map(|v| v["data"].clone())
    }

    fn health(obj: &str) -> (u8, String) {
        let get = |i: &str, p: &str| busctl(&["get-property", "org.freedesktop.UDisks2", obj, i, p]);
        let ata = "org.freedesktop.UDisks2.Drive.Ata";
        let nvme = "org.freedesktop.UDisks2.NVMe.Controller";
        let (level, word, temp, hours);
        if get(ata, "SmartEnabled").and_then(|v| v.as_bool()) == Some(true) {
            let failing = get(ata, "SmartFailing").and_then(|v| v.as_bool()).unwrap_or(false);
            let bad = get(ata, "SmartNumBadSectors").and_then(|v| v.as_i64()).unwrap_or(0);
            let af = get(ata, "SmartNumAttributesFailing").and_then(|v| v.as_i64()).unwrap_or(0);
            temp = get(ata, "SmartTemperature").and_then(|v| v.as_f64()).unwrap_or(0.0);
            hours = get(ata, "SmartPowerOnSeconds").and_then(|v| v.as_u64()).unwrap_or(0) / 3600;
            level = if failing { 2 } else if bad > 0 || af > 0 { 1 } else { 0 };
            word = if failing { "FAILING".into() } else if bad > 0 { format!("{bad} BAD SECTORS") } else if af > 0 { "WARNING".into() } else { "HEALTHY".into() };
        } else if let Some(w) = get(nvme, "SmartCriticalWarning") {
            let warn = w.as_array().map(|a| !a.is_empty()).unwrap_or(false);
            temp = get(nvme, "SmartTemperature").and_then(|v| v.as_f64()).unwrap_or(0.0);
            hours = get(nvme, "SmartPowerOnHours").and_then(|v| v.as_u64()).unwrap_or(0);
            level = if warn { 1 } else { 0 };
            word = if warn { "WARNING".into() } else { "HEALTHY".into() };
        } else {
            return (3, "No health data".into());
        }
        let mut parts = vec![word];
        if temp > 0.0 { parts.push(format!("{:.0}C", temp - 273.15)); }
        if hours > 0 { parts.push(if hours >= 48 { format!("{} days on", hours / 24) } else { format!("{hours} h on") }); }
        (level, parts.join(" - "))
    }

    pub fn drives() -> Vec<Drive> {
        let v: serde_json::Value = serde_json::from_str(&run("lsblk", &["-J", "-b", "-o", "NAME,TYPE,MODEL,SIZE,TRAN,MOUNTPOINTS,SERIAL"])).unwrap_or_default();
        let objs: Vec<String> = run("busctl", &["--system", "tree", "--list", "org.freedesktop.UDisks2"]).split_whitespace()
            .filter(|t| t.starts_with("/org/freedesktop/UDisks2/drives/")).map(String::from).collect();
        let mut out = Vec::new();
        for dev in v["blockdevices"].as_array().cloned().unwrap_or_default() {
            let name = dev["name"].as_str().unwrap_or("");
            if dev["type"] != "disk" || name.starts_with("zram") || name.starts_with("loop") || name.starts_with("ram") { continue; }
            let mut mounts = Vec::new();
            fn walk(n: &serde_json::Value, m: &mut Vec<String>) {
                let mps: Vec<String> = n["mountpoints"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
                if let Some(s) = mps.iter().min_by_key(|s| s.len()) { m.push(s.clone()); }  // btrfs subvolumes share a partition
                for c in n["children"].as_array().cloned().unwrap_or_default() { walk(&c, m); }
            }
            walk(&dev, &mut mounts);
            let (mut free, mut used) = (0u64, 0u64);
            for mp in &mounts {
                if let Ok(s) = nix_statvfs(mp) { free += s.0; used += s.1; }
            }
            let serial = dev["serial"].as_str().unwrap_or("");
            let (mut level, mut h) = objs.iter().find(|o| !serial.is_empty() && o.contains(serial)).map(|o| health(o)).unwrap_or((3, "No health data".into()));
            let mut total = free + used;
            if mounts.is_empty() {                                   // plugged in but nothing mounted: its size, no free space to tell
                total = dev["size"].as_u64().unwrap_or(0);
                free = 0; used = 0; level = 3; h = "Not mounted".into();
            }
            out.push(Drive {
                model: dev["model"].as_str().unwrap_or(name).trim().to_string(),
                kind: match dev["tran"].as_str().unwrap_or("") { "nvme" => "NVMe", "sata" => "SATA", "usb" => "USB", _ => "" }.into(),
                free, total, used_pct: if total > 0 { (100 * used / total) as u8 } else { 0 }, health_level: level, health: h,
                dev: name.to_string(), mounts,
            });
        }
        out
    }

    fn nix_statvfs(path: &str) -> std::io::Result<(u64, u64)> {
        let out = run("stat", &["-f", "-c", "%a %f %b %S", path]);
        let v: Vec<u64> = out.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        if v.len() < 4 { return Err(std::io::Error::other("stat")); }
        Ok((v[0] * v[3], (v[2] - v[1]) * v[3]))
    }

    pub fn wifi() -> WifiNow {
        let mut w = WifiNow::default();
        let mut dev = String::from("wlan0");
        for l in run("nmcli", &["-t", "-f", "DEVICE,TYPE,STATE", "dev"]).lines() {
            let p: Vec<&str> = l.split(':').collect();
            if p.len() >= 3 && p[1] == "wifi" { dev = p[0].into(); w.connected = p[2] == "connected"; }
        }
        for l in run("nmcli", &["-t", "-f", "ACTIVE,SSID,SIGNAL,FREQ,RATE", "dev", "wifi", "list", "--rescan", "no"]).lines() {
            if let Some(rest) = l.strip_prefix("yes:") {
                let p: Vec<&str> = rest.split(':').collect();
                w.ssid = p.first().unwrap_or(&"").to_string();
                w.signal_pct = p.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);
                let f = p.get(2).unwrap_or(&"");
                w.band = if f.starts_with('5') { "5 GHz" } else if f.starts_with('6') { "6 GHz" } else if f.is_empty() { "" } else { "2.4 GHz" }.into();
                w.rate = p.get(3).unwrap_or(&"").replace(" Mbit/s", " Mb/s");
            }
        }
        w.online = w.connected && run("nmcli", &["networking", "connectivity"]).trim() == "full";
        for l in run("iw", &["dev", &dev, "station", "dump"]).lines() {
            let l = l.trim();
            if let Some(x) = l.strip_prefix("connected time:") { w.connected_s = x.split_whitespace().next().and_then(|s| s.parse().ok()); }
            if let Some(x) = l.strip_prefix("signal:") { w.dbm = x.split_whitespace().next().and_then(|s| s.parse().ok()); }
        }
        if let Some(l) = run("ip", &["-4", "-o", "addr", "show", &dev]).lines().next() {
            w.ip = l.split_whitespace().nth(3).unwrap_or("").split('/').next().unwrap_or("").into();
        }
        w
    }
}

// ================================================================ Windows
#[cfg(target_os = "windows")]
mod windows {
    use super::*;

    pub fn drives() -> Vec<Drive> {
        let disks = sysinfo::Disks::new_with_refreshed_list();
        // every drive Windows has a letter for (no PowerShell: Windows' disk health isn't read - "No health data")
        let mut out = Vec::new();
        for d in disks.list() {
            let (f, t) = (d.available_space(), d.total_space());
            if t == 0 { continue; }
            let m = d.mount_point().to_string_lossy().to_string();
            let label = d.name().to_string_lossy().to_string();
            out.push(Drive { model: if label.is_empty() { format!("Drive {}", m.trim_end_matches('\\')) } else { format!("{label} ({})", m.trim_end_matches('\\')) },
                             kind: if d.is_removable() { "USB".into() } else { String::new() }, free: f, total: t,
                             used_pct: (100 * (t - f) / t) as u8, health_level: 3, health: "No health data".into(),
                             mounts: vec![m], ..Default::default() });
        }
        out
    }

    pub fn wifi() -> WifiNow {
        let out = run("netsh", &["wlan", "show", "interfaces"]);
        let mut w = WifiNow::default();
        for l in out.lines() {
            let Some((k, v)) = l.split_once(':') else { continue };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "State" => w.connected = v.eq_ignore_ascii_case("connected"),
                "SSID" => w.ssid = v.into(),
                "Signal" => w.signal_pct = v.trim_end_matches('%').parse().unwrap_or(0),
                "Radio type" => w.band = v.into(),
                "Receive rate (Mbps)" => w.rate = format!("{v} Mb/s"),
                _ => {}
            }
        }
        w.online = w.connected;
        w
    }
}

// ================================================================ macOS
#[cfg(target_os = "macos")]
mod macos {
    use super::*;

    pub fn drives() -> Vec<Drive> {
        let disks = sysinfo::Disks::new_with_refreshed_list();
        let mut out = Vec::new();
        for d in disks.list().iter().filter(|d| d.mount_point() == std::path::Path::new("/") || d.is_removable()) {
            let info = run("diskutil", &["info", &d.name().to_string_lossy()]);
            let smart = info.lines().find(|l| l.contains("SMART Status")).and_then(|l| l.split(':').nth(1)).map(|s| s.trim().to_string()).unwrap_or_default();
            let (level, word) = match smart.as_str() { "Verified" => (0, "HEALTHY"), "Failing" => (2, "FAILING"), "" => (3, "No health data"), _ => (1, "WARNING") };
            let (f, t) = (d.available_space(), d.total_space());
            out.push(Drive { model: if d.mount_point() == std::path::Path::new("/") { "Macintosh HD".into() } else { d.name().to_string_lossy().into() },
                             kind: if d.is_removable() { "USB".into() } else { String::new() }, free: f, total: t,
                             used_pct: if t > 0 { (100 * (t - f) / t) as u8 } else { 0 }, health_level: level, health: word.into(),
                             dev: d.name().to_string_lossy().into(), mounts: vec![d.mount_point().to_string_lossy().into()] });
        }
        out
    }

    pub fn wifi() -> WifiNow {
        let v: serde_json::Value = serde_json::from_str(&run("system_profiler", &["SPAirPortDataType", "-json"])).unwrap_or_default();
        let mut w = WifiNow::default();
        if let Some(iface) = v["SPAirPortDataType"][0]["spairport_airport_interfaces"].as_array().and_then(|a| a.first()) {
            let cur = &iface["spairport_current_network_information"];
            if let Some(ssid) = cur["_name"].as_str() {
                w.ssid = ssid.into();
                w.connected = true;
                w.online = true;
                if let Some(s) = cur["spairport_signal_noise"].as_str() {
                    w.dbm = s.split_whitespace().next().and_then(|x| x.parse().ok());
                    w.signal_pct = w.dbm.map(|d| ((d + 100) * 2).clamp(0, 100) as u8).unwrap_or(0);
                }
                w.band = cur["spairport_network_channel"].as_str().map(|c| if c.contains("5GHz") { "5 GHz" } else if c.contains("6GHz") { "6 GHz" } else { "2.4 GHz" }).unwrap_or("").into();
                w.rate = cur["spairport_network_rate"].as_i64().map(|r| format!("{r} Mb/s")).unwrap_or_default();
            }
        }
        w
    }
}

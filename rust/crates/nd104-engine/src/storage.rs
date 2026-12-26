//! The Storage page, run by the knob thread. The list of drives: turn the knob to pick one, press to open it.
//! A drive's own screen: reads and writes right now, and Eject / Mount, Open (on this computer), Scan (then Fix).
//! Drives are read in the background every 3 s while the page is up (at once after an action), so a drive you plug
//! in shows up straight away, marked NEW for a minute.
use crate::pagescenes;
use nd104_core::scene::Scene;
use nd104_core::sysinfo_ext::{self, Drive};
use parking_lot::Mutex;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act { Eject, Mount, Open, Scan, Fix, Back }

impl Act {
    fn label(self) -> &'static str {
        match self { Act::Eject => "Eject", Act::Mount => "Mount", Act::Open => "Open", Act::Scan => "Scan", Act::Fix => "Fix", Act::Back => "Back" }
    }
}

/// What an action running in the background says (shown on the drive's screen).
#[derive(Clone, Default)]
struct Status { text: String, color: u32, busy: bool, problems: Option<String> }   // problems: the drive Scan found faults on

const OK: u32 = 0x4ADE80;
const BAD: u32 = 0xEF4444;
const INFO: u32 = 0x9AA3B2;

pub struct Storage {
    data: Arc<Mutex<Option<Vec<Drive>>>>,
    on: Arc<AtomicBool>,
    kick: Arc<AtomicBool>,                               // read the drives now (after an action)
    started: bool,
    known: Option<HashSet<String>>,                      // drives seen so far (None: nothing read yet: none are "new")
    fresh: HashMap<String, Instant>,
    sent: Option<(String, Instant)>,                     // what was sent last and when
    page: usize,
    turned: Instant,
    force: bool,
    sel: Option<String>,                                 // the picked drive (its key)
    sel_at: Instant,
    open: Option<String>,                                // the drive whose own screen is up
    btn: usize,
    after: Option<Act>,                                  // the button to land on once an action is done
    open_at: Instant,
    fs: String,                                          // the open drive's filesystem ("exFAT")
    io: Vec<(f32, f32)>,                                 // reads, writes (bytes/s), one a second, newest last
    io_last: Option<(Instant, u64, u64)>,
    status: Arc<Mutex<Status>>,
    note: Option<(String, u32, Instant)>,                // a message on the list ("Safe to unplug")
}

impl Default for Storage { fn default() -> Self { Self::new() } }

impl Storage {
    pub fn new() -> Storage {
        let now = Instant::now();
        Storage { data: Default::default(), on: Default::default(), kick: Default::default(), started: false, known: None, fresh: Default::default(),
                  sent: None, page: 0, turned: now, force: false, sel: None, sel_at: now, open: None, btn: 0, after: None, open_at: now, fs: String::new(),
                  io: Vec::new(), io_last: None, status: Default::default(), note: None }
    }

    /// Which drive is which: model and connection, numbered when two are alike. Not the size: it reads
    /// differently once the drive is mounted, and mounting a drive that was already there isn't "new".
    pub fn keys(drives: &[Drive]) -> Vec<String> {
        let mut seen = HashMap::new();
        drives.iter().map(|d| { let k = format!("{}|{}", d.model, d.kind); let n = seen.entry(k.clone()).or_insert(0); *n += 1; format!("{k}|{n}") }).collect()
    }

    pub fn watch(&mut self, on_page: bool) {
        self.on.store(on_page, Relaxed);
        if self.started || !on_page { return; }
        self.started = true;
        let (data, on, kick) = (self.data.clone(), self.on.clone(), self.kick.clone());
        std::thread::spawn(move || loop {
            if on.load(Relaxed) { let d = sysinfo_ext::drives(); *data.lock() = Some(d); }
            for _ in 0..30 { if kick.swap(false, Relaxed) { break; } std::thread::sleep(Duration::from_millis(100)); }
        });
    }

    /// The page just came up: start from the list, and draw it at once.
    pub fn entered(&mut self) {
        self.force = true;
        if !self.status.lock().busy { self.open = None; }
        self.sel = None;
    }

    /// The knob: `turn` steps (+ clockwise), `press`.
    pub fn knob(&mut self, turn: i32, press: bool) {
        self.force = true;
        let Some(drives) = self.data.lock().clone() else { return };
        let keys = Storage::keys(&drives);
        if self.open.is_some() {
            self.open_at = Instant::now();
            let acts = self.actions(&drives, &keys);
            if turn != 0 { self.btn = (self.btn as i32 + turn).rem_euclid(acts.len() as i32) as usize; }
            if press && !self.status.lock().busy { if let Some(&a) = acts.get(self.btn) { self.act(a, &drives, &keys); } }
            return;
        }
        let order = self.order(&keys);
        if order.is_empty() { return; }
        self.sel_at = Instant::now();
        let at = self.sel.as_ref().and_then(|s| order.iter().position(|&i| &keys[i] == s));
        let at = match (at, turn) {
            (None, _) => { let per = if keys.len() <= 3 { 3 } else { 5 }; (self.page * per).min(order.len() - 1) }   // the first one showing
            (Some(a), t) => (a as i32 + t).clamp(0, order.len() as i32 - 1) as usize,
        };
        let key = keys[order[at]].clone();
        self.sel = Some(key.clone());
        if press { self.open_drive(key, &drives, &keys); }     // nothing picked yet: opens the first one showing
    }

    fn open_drive(&mut self, key: String, drives: &[Drive], keys: &[String]) {
        let Some(i) = keys.iter().position(|k| *k == key) else { return };
        self.fs = ops::fs_name(&drives[i].dev);
        self.open = Some(key);
        self.btn = 0;
        self.open_at = Instant::now();
        self.io.clear();
        self.io_last = None;
        let mut st = self.status.lock();
        if !st.busy { *st = Status { problems: st.problems.clone(), ..Default::default() }; }
    }

    /// Newly plugged drives first, then the rest in their usual order (as the list draws them).
    fn order(&self, keys: &[String]) -> Vec<usize> {
        let mut idx: Vec<usize> = (0..keys.len()).collect();
        idx.sort_by_key(|&i| !self.fresh.contains_key(&keys[i]));
        idx
    }

    fn actions(&self, drives: &[Drive], keys: &[String]) -> Vec<Act> {
        let Some(i) = self.open.as_ref().and_then(|k| keys.iter().position(|x| x == k)) else { return vec![Act::Back] };
        let d = &drives[i];
        if d.is_system() { return vec![Act::Open, Act::Back]; }
        let mounted = !d.mounts.is_empty();
        let fix = self.status.lock().problems.as_deref() == Some(keys[i].as_str());
        let check = if fix { Act::Fix } else { Act::Scan };
        if mounted { vec![Act::Eject, Act::Open, check, Act::Back] } else { vec![Act::Mount, Act::Eject, check, Act::Back] }
    }

    fn act(&mut self, a: Act, drives: &[Drive], keys: &[String]) {
        let Some(i) = self.open.as_ref().and_then(|k| keys.iter().position(|x| x == k)) else { return };
        let (d, key) = (drives[i].clone(), keys[i].clone());
        if a == Act::Back { self.open = None; return; }
        if a == Act::Open {
            let place = if d.is_system() { std::env::var("HOME").unwrap_or_else(|_| "/".into()) } else { d.mounts.iter().min_by_key(|m| m.len()).cloned().unwrap_or_default() };
            let r = ops::open(&place);
            *self.status.lock() = match r { Ok(()) => Status { text: "Opened on the computer".into(), color: OK, ..Default::default() },
                                            Err(e) => Status { text: e, color: BAD, ..Default::default() } };
            return;
        }
        let (st, kick) = (self.status.clone(), self.kick.clone());
        let doing = match a { Act::Eject => "Ejecting...", Act::Mount => "Mounting...", Act::Scan => "Scanning... (it's unmounted meanwhile)", _ => "Fixing... don't unplug it" };
        *st.lock() = Status { text: doing.into(), color: INFO, busy: true, problems: None };
        nd104_core::say!("storage: {} {} ({})", a.label(), d.model, d.dev);
        // mounted: land on Open, not on Eject (where Mount was), so a second press doesn't undo it
        self.after = match a { Act::Mount => Some(Act::Open), Act::Scan => Some(Act::Fix), Act::Fix => Some(Act::Back), _ => None };
        std::thread::spawn(move || {
            let r: Result<(String, Option<String>), String> = match a {
                Act::Eject => ops::eject(&d.dev).map(|_| ("Safe to unplug".into(), None)),
                Act::Mount => ops::mount(&d.dev).map(|m| (format!("Mounted: {m}"), None)),
                Act::Scan => ops::check(&d.dev).map(|bad| if bad.is_empty() { ("No problems found".into(), None) }
                                                       else { ("Problems found - press Fix to repair".to_string(), Some(key.clone())) }),
                _ => ops::repair(&d.dev).map(|_| ("Fixed".into(), None)),
            };
            nd104_core::say!("storage: {} -> {}", a.label(), match &r { Ok((t, _)) => t.clone(), Err(e) => format!("failed: {e}") });
            *st.lock() = match r {
                Ok((t, problems)) => Status { color: if problems.is_some() { 0xF59E0B } else { OK }, text: t, busy: false, problems },
                Err(e) => Status { text: e, color: BAD, busy: false, problems: None },
            };
            kick.store(true, Relaxed);
        });
    }

    /// A scene to send now, if anything is different (or the page just came up, or the knob moved).
    pub fn scene(&mut self) -> Option<Scene> {
        let drives = self.data.lock().clone()?;
        let keys = Storage::keys(&drives);
        match &mut self.known {
            None => self.known = Some(keys.iter().cloned().collect()),
            Some(k) => for key in &keys { if k.insert(key.clone()) { self.fresh.insert(key.clone(), Instant::now()); } },
        }
        self.fresh.retain(|_, t| t.elapsed() < Duration::from_secs(60));
        if let Some(k) = &mut self.known { k.retain(|x| keys.contains(x)); }       // unplugged: new again next time
        let force = std::mem::take(&mut self.force);
        let busy = self.status.lock().busy;
        // the open drive went away (ejected, or pulled out): back to the list, saying so
        if let Some(k) = &self.open {
            if !keys.contains(k) && !busy {
                let st = self.status.lock().clone();
                let (t, c) = if st.text == "Safe to unplug" { ("Safe to unplug".to_string(), OK) } else { ("Drive removed".to_string(), INFO) };
                self.note = Some((t, c, Instant::now()));
                self.open = None;
                self.sel = None;
                *self.status.lock() = Status::default();
            } else if !busy && self.open_at.elapsed() >= Duration::from_secs(120) {
                self.open = None;
            }
        }
        if self.note.as_ref().is_some_and(|n| n.2.elapsed() >= Duration::from_secs(10)) { self.note = None; }
        if self.sel.as_ref().is_some_and(|s| !keys.contains(s)) || self.sel_at.elapsed() >= Duration::from_secs(20) && self.open.is_none() { self.sel = None; }

        if let Some(i) = self.open.as_ref().and_then(|k| keys.iter().position(|x| x == k)) {
            // reads/writes once a second
            if self.io_last.is_none_or(|(t, _, _)| t.elapsed() >= Duration::from_secs(1)) {
                if let Some((r, w)) = ops::io(&drives[i].dev) {
                    if let Some((t, r0, w0)) = self.io_last {
                        let s = t.elapsed().as_secs_f32().max(0.1);
                        self.io.push((r.saturating_sub(r0) as f32 / s, w.saturating_sub(w0) as f32 / s));
                        if self.io.len() > 40 { self.io.remove(0); }
                    }
                    self.io_last = Some((Instant::now(), r, w));
                } else { self.io_last = Some((Instant::now(), 0, 0)); }
            }
            let acts = self.actions(&drives, &keys);
            let st = self.status.lock().clone();
            if !st.busy { if let Some(a) = self.after.take() { if let Some(k) = acts.iter().position(|x| *x == a) { self.btn = k; } } }
            self.btn = self.btn.min(acts.len() - 1);
            let names: Vec<&str> = acts.iter().map(|a| a.label()).collect();
            let hint = if st.text.is_empty() { hint(acts[self.btn], &drives[i]) } else { st.text.clone() };
            let col = if st.text.is_empty() { 0x6B7484 } else { st.color };
            let print = format!("D{:?}{:?}{:?}{}{}{}{:?}", drives[i].mounts, drives[i].free / 100_000_000, self.io.last().map(|x| (x.0 as u64 / 10000, x.1 as u64 / 10000)), self.btn, hint, st.busy, names);
            return self.due(print, force).then(|| pagescenes::drive(&drives[i], &self.fs, &self.io, &names, self.btn, st.busy, &hint, col));
        }

        let new: Vec<bool> = keys.iter().map(|k| self.fresh.contains_key(k)).collect();
        let pages = if drives.len() <= 3 { 1 } else { drives.len().div_ceil(5) };
        if pages > 1 && self.sel.is_none() && self.turned.elapsed() >= Duration::from_secs(5) { self.turned = Instant::now(); self.page = (self.page + 1) % pages; }
        let sel = self.sel.as_ref().and_then(|s| keys.iter().position(|k| k == s));
        let note = self.note.clone();
        let print = format!("L{:?}{:?}{}{:?}{:?}", drives.iter().map(|d| (&d.model, d.free / 100_000_000, d.used_pct, d.health_level, &d.health)).collect::<Vec<_>>(), new, self.page % pages, sel, note.as_ref().map(|n| &n.0));
        let page = self.page;
        self.due(print, force).then(|| pagescenes::storage(&drives, &new, page, sel, note.as_ref().map(|n| (n.0.as_str(), n.1))))
    }

    /// Time to draw: it changed, or a minute went by, or `force`.
    fn due(&mut self, print: String, force: bool) -> bool {
        let stale = self.sent.as_ref().is_none_or(|(p, t)| *p != print || t.elapsed() >= Duration::from_secs(60));
        if !force && !stale { return false; }
        self.sent = Some((print, Instant::now()));
        true
    }
}

/// What the picked button will do, under the buttons.
fn hint(a: Act, d: &Drive) -> String {
    match a {
        Act::Eject => "Unmount and power off, ready to unplug".into(),
        Act::Mount => "Mount it so its files can be used".into(),
        Act::Open => if d.is_system() { "Open your home folder on the computer".into() } else { "Open it in the file manager on the PC".into() },
        Act::Scan => "Check for errors (only reads it)".into(),
        Act::Fix => "Repair the errors Scan found".into(),
        Act::Back => "Back to all drives".into(),
    }
}

// ---------------------------------------------------------------- doing it (Linux: udisks, like the file manager)
#[cfg(target_os = "linux")]
mod ops {
    use std::process::Command;

    pub struct Part { pub name: String, pub fs: String, pub mount: Option<String> }

    /// The partitions with a filesystem worth using (not the EFI/boot partition many drives carry, not swap).
    pub fn parts(dev: &str) -> Vec<Part> {
        let out = Command::new("lsblk").args(["-J", "-o", "NAME,FSTYPE,MOUNTPOINTS,PARTTYPE,LABEL", &format!("/dev/{dev}")]).output();
        let v: serde_json::Value = out.ok().and_then(|o| serde_json::from_slice(&o.stdout).ok()).unwrap_or_default();
        let mut res = Vec::new();
        fn walk(n: &serde_json::Value, res: &mut Vec<Part>) {
            let fs = n["fstype"].as_str().unwrap_or("").to_string();
            let efi = n["parttype"].as_str().is_some_and(|t| t.eq_ignore_ascii_case("c12a7328-f81f-11d2-ba4b-00a0c93ec93b") || t == "0xef")
                      || n["label"].as_str() == Some("EFI");
            if !fs.is_empty() && fs != "swap" && !efi && !fs.ends_with("_member") && fs != "crypto_LUKS" {
                let mount = n["mountpoints"].as_array().and_then(|a| a.iter().filter_map(|x| x.as_str()).min_by_key(|s| s.len()).map(String::from));
                res.push(Part { name: n["name"].as_str().unwrap_or("").to_string(), fs, mount });
            }
            for c in n["children"].as_array().cloned().unwrap_or_default() { walk(&c, res); }
        }
        for d in v["blockdevices"].as_array().cloned().unwrap_or_default() { walk(&d, &mut res); }
        res
    }

    pub fn fs_name(dev: &str) -> String {
        let p = parts(dev);
        let mut names: Vec<String> = p.iter().map(|x| match x.fs.as_str() { "vfat" => "FAT32".into(), "exfat" => "exFAT".into(), "ntfs" | "ntfs3" => "NTFS".into(),
                                                                         "ext4" | "ext3" | "ext2" | "xfs" | "btrfs" | "apfs" | "hfsplus" => x.fs.clone(), o => o.to_uppercase() }).collect();
        names.dedup();
        names.join(" + ")
    }

    fn udisksctl(args: &[&str]) -> Result<String, String> {
        let o = Command::new("udisksctl").args(args).arg("--no-user-interaction").output().map_err(|e| e.to_string())?;
        if o.status.success() { return Ok(String::from_utf8_lossy(&o.stdout).trim().to_string()); }
        Err(friendly(&String::from_utf8_lossy(&o.stderr)))
    }

    fn friendly(e: &str) -> String {
        let l = e.to_lowercase();
        if l.contains("busy") { "In use - close its files, try again".into() }
        else if l.contains("not authorized") { "Not allowed without a password".into() }
        else if l.contains("not mounted") { "It isn't mounted".into() }
        else { e.lines().last().unwrap_or("Failed").split(": ").last().unwrap_or("Failed").trim().chars().take(39).collect() }
    }

    pub fn mount(dev: &str) -> Result<String, String> {
        let todo: Vec<Part> = parts(dev).into_iter().filter(|p| p.mount.is_none()).collect();
        if todo.is_empty() { return if parts(dev).is_empty() { Err("No filesystem this PC can read".into()) } else { Err("Already mounted".into()) }; }
        let mut at = Vec::new();
        for p in &todo {
            let out = udisksctl(&["mount", "-b", &format!("/dev/{}", p.name)])?;   // "Mounted /dev/sdb2 at /run/media/u/NAME"
            at.push(out.rsplit('/').next().unwrap_or("").trim_end_matches('.').to_string());
        }
        Ok(at.join(", "))
    }

    fn unmount_all(dev: &str) -> Result<Vec<String>, String> {
        let mut done = Vec::new();
        for p in parts(dev).into_iter().filter(|p| p.mount.is_some()) {
            udisksctl(&["unmount", "-b", &format!("/dev/{}", p.name)])?;
            done.push(p.name);
        }
        Ok(done)
    }

    pub fn eject(dev: &str) -> Result<(), String> {
        unmount_all(dev)?;
        let _ = Command::new("sync").status();
        udisksctl(&["power-off", "-b", &format!("/dev/{dev}")]).map(|_| ())
    }

    /// udisks' own check (fsck, read only). Unmounts while it runs, mounts back what was mounted.
    /// Ok(the partitions with problems).
    pub fn check(dev: &str) -> Result<Vec<String>, String> { fsck(dev, "Check") }
    pub fn repair(dev: &str) -> Result<(), String> {
        let bad = fsck(dev, "Repair")?;
        if bad.is_empty() { Ok(()) } else { Err("Couldn't fix it - copy your files off".to_string()) }
    }

    fn fsck(dev: &str, how: &str) -> Result<Vec<String>, String> {
        let ps = parts(dev);
        if ps.is_empty() { return Err("No filesystem to check".into()); }
        for p in &ps {
            let can = Command::new("busctl").args(["call", "--system", "org.freedesktop.UDisks2", "/org/freedesktop/UDisks2/Manager",
                                                    "org.freedesktop.UDisks2.Manager", &format!("Can{how}"), "s", &p.fs]).output().ok()
                .map(|o| String::from_utf8_lossy(&o.stdout).contains("true")).unwrap_or(false);
            if !can { return Err(format!("This PC can't {} {} drives", how.to_lowercase(), p.fs)); }
        }
        let was = unmount_all(dev)?;
        let mut bad = Vec::new();
        let mut err = None;
        for p in &ps {
            let o = Command::new("busctl").args(["--timeout=3600", "call", "--system", "org.freedesktop.UDisks2", &format!("/org/freedesktop/UDisks2/block_devices/{}", p.name),
                                                  "org.freedesktop.UDisks2.Filesystem", how, "a{sv}", "0"]).output();
            match o {
                Ok(o) if o.status.success() => { if !String::from_utf8_lossy(&o.stdout).contains("true") { bad.push(p.name.clone()); } }
                Ok(o) => { err = Some(friendly(&String::from_utf8_lossy(&o.stderr))); break; }
                Err(e) => { err = Some(e.to_string()); break; }
            }
        }
        for name in &was { let _ = udisksctl(&["mount", "-b", &format!("/dev/{name}")]); }
        match err { Some(e) => Err(e), None => Ok(bad) }
    }

    /// Bytes read and written since boot (/sys/block/<dev>/stat: sectors are 512 bytes).
    pub fn io(dev: &str) -> Option<(u64, u64)> {
        let t = std::fs::read_to_string(format!("/sys/block/{dev}/stat")).ok()?;
        let v: Vec<u64> = t.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        Some((v.get(2)? * 512, v.get(6)? * 512))
    }

    pub fn open(path: &str) -> Result<(), String> {
        if path.is_empty() { return Err("It isn't mounted".into()); }
        Command::new("xdg-open").arg(path).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
}

#[cfg(not(target_os = "linux"))]
mod ops {
    const NOT_YET: &str = "Not on this computer yet";
    pub fn fs_name(_dev: &str) -> String { String::new() }
    pub fn mount(_dev: &str) -> Result<String, String> { Err(NOT_YET.into()) }
    pub fn eject(_dev: &str) -> Result<(), String> { Err(NOT_YET.into()) }
    pub fn check(_dev: &str) -> Result<Vec<String>, String> { Err(NOT_YET.into()) }
    pub fn repair(_dev: &str) -> Result<(), String> { Err(NOT_YET.into()) }
    pub fn io(_dev: &str) -> Option<(u64, u64)> { None }
    pub fn open(path: &str) -> Result<(), String> {
        if path.is_empty() { return Err("It isn't mounted".into()); }
        #[cfg(target_os = "windows")] let cmd = "explorer";
        #[cfg(not(target_os = "windows"))] let cmd = "open";
        std::process::Command::new(cmd).arg(path).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(model: &str, total: u64, mounted: bool) -> Drive {
        Drive { model: model.into(), kind: "USB".into(), free: if mounted { total / 2 } else { 0 }, total, used_pct: if mounted { 50 } else { 0 },
                health_level: 3, health: if mounted { "No health data".into() } else { "Not mounted".into() },
                dev: String::new(), mounts: if mounted { vec![format!("/run/media/u/{model}")] } else { vec![] } }
    }
    fn labels(st: &mut Storage, ds: Vec<Drive>) -> Vec<String> {
        *st.data.lock() = Some(ds);
        st.force = true;
        let sc = st.scene().unwrap();
        nd104_core::scene::rasterize(&sc.bytes).1.into_iter().map(|l| l.text).collect()
    }
    #[test]
    fn new_drive_marked_and_mounting_is_not_new() {
        let mut st = Storage::new();
        let a = labels(&mut st, vec![d("SSD", 256_000_000_000, true)]);
        assert!(!a.iter().any(|t| t == "NEW"), "drives there at start are not new: {a:?}");
        let b = labels(&mut st, vec![d("SSD", 256_000_000_000, true), d("PNY", 1_000_204_886_016, false)]);
        assert!(b.iter().any(|t| t == "NEW") && b.iter().any(|t| t.contains("Not mounted")), "plugged in: NEW and still says not mounted: {b:?}");
        assert_eq!(b[2], "PNY", "the new drive comes first: {b:?}");
        st.fresh.clear();
        let c = labels(&mut st, vec![d("SSD", 256_000_000_000, true), d("PNY", 999_000_000_000, true)]);
        assert!(!c.iter().any(|t| t == "NEW"), "mounting a known drive doesn't make it new: {c:?}");
        labels(&mut st, vec![d("SSD", 256_000_000_000, true)]);
        let f = labels(&mut st, vec![d("SSD", 256_000_000_000, true), d("PNY", 999_000_000_000, true)]);
        assert!(f.iter().any(|t| t == "NEW"), "unplugged and back: new again: {f:?}");
    }
    #[test]
    fn two_identical_drives_and_many_pages() {
        let mut st = Storage::new();
        labels(&mut st, vec![d("Stick", 64_000_000_000, true)]);
        let b = labels(&mut st, vec![d("Stick", 64_000_000_000, true), d("Stick", 64_000_000_000, true)]);
        assert_eq!(b.iter().filter(|t| *t == "NEW").count(), 1, "the second identical stick is new: {b:?}");
        let many: Vec<_> = (0..11).map(|i| d(&format!("D{i}"), 100_000_000_000, true)).collect();
        let sc = pagescenes::storage(&many, &[false; 11], 2, None, None);
        let l: Vec<String> = nd104_core::scene::rasterize(&sc.bytes).1.into_iter().map(|l| l.text).collect();
        assert!(l.iter().any(|t| t.ends_with("3/3")) && l.iter().any(|t| t == "D10"), "page 3 of 11 drives: {l:?}");
        for n in 0usize..12 {
            let ds: Vec<_> = (0..n).map(|i| d(&format!("D{i}"), 100_000_000_000, i % 2 == 0)).collect();
            let new: Vec<bool> = (0..n).map(|i| i == 1).collect();
            for pg in 0..3 { for sel in [None, Some(0), n.checked_sub(1)] {
                let sc = pagescenes::storage(&ds, &new, pg, sel, Some(("Safe to unplug", OK)));
                assert!(nd104_core::scene::rasterize(&sc.bytes).1.len() <= 12);
                assert!(sc.bytes.len() <= 3000);
            } }
        }
    }
    #[test]
    fn every_message_fits_the_screen() {               // a scene label holds 39 characters
        let d = d("X", 1, true);
        for a in [Act::Eject, Act::Mount, Act::Open, Act::Scan, Act::Fix, Act::Back] { assert!(hint(a, &d).len() <= 39, "{}", hint(a, &d)); }
        let src = include_str!("storage.rs");
        for line in src.lines().filter(|l| l.contains("\"") && !l.trim_start().starts_with("//")) {
            for (k, part) in line.split('"').enumerate() {
                if k % 2 == 1 && part.contains(' ') && part.chars().next().is_some_and(|c| c.is_uppercase()) { assert!(part.len() <= 39, "too long for the screen: {part}"); }
            }
        }
    }

    #[test]
    fn knob_picks_opens_and_goes_back() {
        let mut st = Storage::new();
        let ds: Vec<_> = (0..7).map(|i| d(&format!("D{i}"), 100_000_000_000, true)).collect();
        labels(&mut st, ds.clone());
        st.knob(1, false);                                  // first turn: picks the first drive showing
        assert_eq!(st.sel.as_deref(), Some("D0|USB|1"));
        for _ in 0..6 { st.knob(1, false); }                // to the last; it stops there
        st.knob(1, false);
        assert_eq!(st.sel.as_deref(), Some("D6|USB|1"));
        let l = labels(&mut st, ds.clone());
        assert!(l.iter().any(|t| t.ends_with("2/2")) && l.iter().any(|t| t == "D6"), "the picked drive's page shows: {l:?}");
        st.knob(0, true);                                   // press: its own screen
        assert_eq!(st.open.as_deref(), Some("D6|USB|1"));
        let l = labels(&mut st, ds.clone());
        assert!(["Eject", "Open", "Scan", "Back"].iter().all(|b| l.iter().any(|t| t == b)), "{l:?}");
        assert!(l.len() <= 12, "{l:?}");
        st.knob(-1, false);                                 // round to Back
        st.knob(0, true);
        assert!(st.open.is_none());
        let mut sys = d("SSD", 256_000_000_000, true); sys.mounts = vec!["/".into(), "/boot".into()];
        labels(&mut st, vec![sys.clone()]);
        st.sel = None; st.knob(0, true);
        let l = labels(&mut st, vec![sys]);
        assert!(!l.iter().any(|t| t == "Eject" || t == "Scan"), "the system drive can't be ejected or scanned: {l:?}");
        let mut un = d("PNY", 1_000_000_000_000, false); un.dev = "nope".into();
        labels(&mut st, vec![un.clone()]);
        st.open = None; st.sel = None; st.knob(0, true);
        let l = labels(&mut st, vec![un]);
        assert!(l.iter().any(|t| t == "Mount"), "{l:?}");
    }
}

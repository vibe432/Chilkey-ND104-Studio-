//! End-to-end check that runs on Linux, Windows and macOS (the GitHub build): Studio's firmware builder makes the screen
//! firmware with the default options (what "Apply" does), then the emulated keyboard (the screen-link firmware Studio
//! installs) and screen run it with no PC: pages change, Settings, Pomodoro, the dice and typing stats work on the screen.
//! usage: ci_e2e [out dir for pictures]   exit code 0 = everything passed
use nd104_kbemu::screen::Screen;
use nd104_kbemu::session::Session;

const FN: (usize, usize) = (5, 10);
const PGUP: (usize, usize) = (6, 4);
const CALC: (usize, usize) = (7, 12);
const KNOB_PRESS: (usize, usize) = (6, 9);

struct Rig { kb: Session, sc: Screen, tx_kb: usize, tx_sc: usize, inject: Vec<u8>, sent_at: Vec<f64>, q_seen: u32, lat: Vec<f64> }
impl Rig {
    /// The keyboard and the screen running this screen firmware, linked and started.
    fn boot(mcu: &[u8]) -> Rig {
        let mut kb = Session::used(nd104_core::kbfirmware::BRIDGE, 100);
        kb.boot(6000.0).unwrap();
        let mut r = Rig { kb, sc: Screen::new(mcu, nd104_core::firmware::OFFICIAL_UI), tx_kb: 0, tx_sc: 0, inject: vec![], sent_at: vec![], q_seen: 0, lat: vec![] };
        r.sc.board.log_enabled = false;
        r.step(14000.0);
        r
    }
    fn step(&mut self, ms: f64) {
        let mut t = 0.0;
        while t < ms {
            self.kb.run_ms(2.0);
            let tx = &self.kb.m.board.uart_tx[1];
            if tx.len() < self.tx_kb { self.tx_kb = 0; }
            // whole keyboard frames only (A5 cmd 00 len payload chk), so a test frame never lands inside one
            let mut i = self.tx_kb;
            while i < tx.len() {
                if tx[i] != 0xA5 { self.sc.board.uart_rx[1].push_back(tx[i]); i += 1; continue; }
                if i + 4 > tx.len() { break; }
                let end = i + 4 + tx[i + 3] as usize + 1;
                if end > tx.len() { break; }
                if tx[i + 1] == 0x3A && end - i == 8 && tx[i + 5] != 0 { self.sent_at.push(self.kb.ms()); }
                if std::env::var("BTRACE").is_ok() && tx[i + 1] == 0x3D { println!("      kb->screen at {:.0} ms: {:02x?}", self.kb.ms(), &tx[i..(i + 12).min(end)]); }
                if std::env::var("TRACE").is_ok() && tx[i + 1] != 0x35 { println!("      kb->screen at {:.0} ms: {:02x?}", self.kb.ms(), &tx[i..end]); }
                self.sc.board.uart_rx[1].extend(tx[i..end].iter().copied());
                i = end;
            }
            self.tx_kb = i;
            if !self.inject.is_empty() { let f = std::mem::take(&mut self.inject); self.sc.board.uart_rx[1].extend(f); }
            let target = self.sc.board.cycles + 240_000;
            while self.sc.board.cycles < target && self.sc.halted.is_none() { self.sc.run(20_000); }
            let tx = &self.sc.board.uart_tx[1];
            if std::env::var("BTRACE").is_ok() && tx.len() > self.tx_sc { let b = &tx[self.tx_sc..]; let mut i = 0; while i + 1 < b.len() { if b[i] == 0xA5 && (b[i + 1] == 0x3C || b[i + 1] == 0x3D) { println!("      screen->kb at {:.0} ms: {:02x?}", self.kb.ms(), &b[i..(i + 12).min(b.len())]); } i += 1; } }
            if tx.len() > self.tx_sc { let b: Vec<u8> = tx[self.tx_sc..].to_vec(); self.kb.m.board.uart_rx[1].extend(b); self.tx_sc = tx.len(); }
            t += 2.0;
            if std::env::var("BACKLOG").is_ok() && (self.kb.ms() as u64) % 1000 < 2 { println!("      t={:.0} screen rx backlog {} bytes", self.kb.ms(), self.sc.board.uart_rx[1].len()); }
            let q = { let v = self.sc.peek(0x801F_0010, 4); u32::from_le_bytes([v[0], v[1], v[2], v[3]]) };
            if q < self.q_seen { self.q_seen = 0; }
            while self.q_seen < q { self.q_seen += 1; if !self.sent_at.is_empty() { let a = self.sent_at.remove(0); self.lat.push(self.kb.ms() - a); } }
        }
    }
    fn tap(&mut self, k: (usize, usize)) { self.kb.key(k.0, k.1, true); self.step(50.0); self.kb.key(k.0, k.1, false); self.step(2600.0); self.trace(&format!("tap r{}c{}", k.0, k.1)); }
    fn trace(&mut self, what: &str) {
        if std::env::var("TRACE").is_err() { return; }
        let a = self.active(); let q = self.rd(0x801F_0010, 4);
        println!("      [{what}] page {a}, knob codes queued {}", u32::from_le_bytes(q.try_into().unwrap()));
    }
    fn fn_tap(&mut self, k: (usize, usize)) { self.kb.key(FN.0, FN.1, true); self.step(40.0); self.tap(k); self.kb.key(FN.0, FN.1, false); self.step(200.0); }
    fn turn(&mut self, n: i32) { for _ in 0..n.abs() { self.kb.knob(n.signum(), 3.0); self.step(400.0); } self.step(2600.0); self.trace(&format!("turn {n}")); }
    fn rd(&mut self, a: u32, n: u32) -> Vec<u8> { self.sc.peek(a, n) }
    fn active(&mut self) -> u32 { let v = self.rd(0x801F_000C, 4); u32::from_le_bytes([v[0], v[1], v[2], v[3]]) }
    /// A little-endian field of the screen firmware's state (names in nd104_kbemu::nwoff).
    fn field(&mut self, name: &str, n: u32) -> u32 {
        let v = self.rd(nd104_kbemu::nwoff::addr(name), n);
        let mut b = [0u8; 4];
        b[..n as usize].copy_from_slice(&v);
        u32::from_le_bytes(b)
    }
    fn next_page(&mut self) { self.fn_tap(PGUP); self.step(700.0); }
    /// Steps through the screens until `there`; false if it never comes up.
    fn go_to(&mut self, there: impl Fn(&mut Rig) -> bool) -> bool {
        for _ in 0..40 { if there(self) { return true; } self.next_page(); }
        there(self)
    }
    fn shot(&mut self, name: &str) {
        let dir = std::env::var("OUT").unwrap_or(".".into());
        let rgb = self.sc.board.panel.visible_rgb(320, 172);
        std::fs::write(format!("{dir}/{name}.png"), nd104_kbemu::panel::png(320, 172, &rgb)).unwrap();
    }
    fn alive(&self) -> bool { self.sc.halted.is_none() && self.kb.m.halted.is_none() }
}




fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| std::env::temp_dir().join("nd104-ci").display().to_string());
    std::fs::create_dir_all(&out).unwrap();
    std::env::set_var("OUT", &out);
    let (mut ok, mut bad) = (0, 0);
    // 1. the firmware builder, as Studio's Apply runs it
    let mut o = nd104_core::config::FirmwareOptions::from_config(&nd104_core::config::Config::load());
    o.controls = CONTROLS;
    let off = nd104_core::firmware::official_path().expect("official firmware");
    let mut fw = std::path::Path::new(&out).join("nd104-custom.bin");
    if let Ok(pre) = std::env::var("ND104_CI_FW") {   // a firmware built elsewhere (e.g. Wine, which has no ARM compiler)
        fw = pre.into();
        println!("  (using the firmware {} instead of building one)", fw.display());
    } else {
        let b = match nd104_core::firmware::build(&off, &o, &fw, &mut |_| {}) {
            Ok(b) => b,
            Err(e) => { println!("  FAIL  firmware build: {e:?}"); std::process::exit(1); }
        };
        println!("  PASS  firmware built: {} bytes of patch (of 163840)", b.patch_bytes);
        ok += 1;
    }
    // 2. the emulated keyboard + screen, linked, no PC. Each scenario boots its own pair, so they run at the same time.
    let mcu = std::fs::read(&fw).unwrap();
    let scenarios: [(&str, fn(&mut Rig, &mut Checks)); 6] = [("screens", screens), ("settings", settings), ("own controls", own_controls), ("pomodoro", pomodoro), ("dice", dice), ("sleep", sleep)];
    let results: Vec<Checks> = std::thread::scope(|s| {
        let running: Vec<_> = scenarios.iter().map(|&(name, scenario)| {
            let mcu = &mcu;
            (name, s.spawn(move || {
                let mut c = Checks::new();
                let mut r = Rig::boot(mcu);
                c.push((r.alive(), format!("{name}: keyboard and screen boot")));
                scenario(&mut r, &mut c);
                c.push((r.alive(), format!("{name}: keyboard and screen still running")));
                c
            }))
        }).collect();
        running.into_iter().map(|(name, t)| t.join().unwrap_or_else(|_| vec![(false, format!("{name}: the test crashed (see the message above)"))])).collect()
    });
    for (c, what) in results.into_iter().flatten() {
        if c { ok += 1 } else { bad += 1 }
        println!("  {}  {what}", if c { "PASS" } else { "FAIL" });
    }
    println!("== {ok} passed, {bad} failed (pictures in {out})");
    std::process::exit(if bad == 0 { 0 } else { 1 });
}

/// What one scenario checked: passed or not, and what it was.
type Checks = Vec<(bool, String)>;

/// Fn + PgUp steps through the screens.
fn screens(r: &mut Rig, c: &mut Checks) {
    let mut pages = std::collections::BTreeSet::new();
    for _ in 0..30 { r.next_page(); pages.insert(r.active()); }
    c.push((pages.len() >= 8, format!("Fn + PgUp steps through the screens ({} different: {:?})", pages.len(), pages)));
    r.shot("ci_pages");
}

/// Asleep on the GIF page, the screen wakes up on the clock, also when its "previous page" button reads pressed for a
/// moment while it starts.
fn sleep(r: &mut Rig, c: &mut Checks) {
    const STOCK_PAGE: u32 = 0x2000_36AD;   // 0 clock, 1 weather, 2 image, 3 gif
    let on_gif = r.go_to(|r| r.active() == 0 && r.rd(STOCK_PAGE, 1)[0] == 3);
    r.step(3000.0);                        // the stock firmware saves the page after 2 s
    c.push((on_gif && r.rd(0x2000_3567, 1)[0] == 3, "the GIF page is up and saved as the last page".into()));
    let resets = r.sc.resets;
    // the keyboard's own frames: going to sleep, then (within 1.5 s, or the screen goes back to sleep) waking up
    r.inject = vec![0xA5, 0x32, 0, 2, 0, 2, 0xC9];
    for _ in 0..1000 { if r.sc.resets > resets { break; } r.step(2.0); }
    // the screen's button pins: none pressed, except button 1 (previous page) for the first 100 ms
    r.sc.board.fixed.extend([(0x4004_0030, 0), (0x4000_4030, 3), (0x4004_1830, 1 << 15)]);
    r.step(100.0);
    r.sc.board.fixed.insert(0x4004_1830, 1 << 15 | 1 << 9);
    r.step(200.0);
    c.push((r.sc.resets == resets + 1, "the screen restarts out of its sleep".into()));
    r.inject = vec![0xA5, 0x31, 0, 1, 0, 0xCD, 0xA5, 0x32, 0, 2, 0, 1, 0xCA];
    r.step(5000.0);
    let page = r.rd(STOCK_PAGE, 1)[0];
    c.push((r.active() == 0 && page == 0, format!("it wakes up on the clock (stock page {page}, own page {})", r.active())));
    r.shot("ci_wake");
    // out of a deep sleep: the keyboard's "on" command (00 = with the start-up animation) comes while the screen is
    // still starting
    let resets = r.sc.resets;
    r.inject = vec![0xA5, 0x32, 0, 2, 0, 2, 0xC9];
    for _ in 0..1000 { if r.sc.resets > resets { break; } r.step(2.0); }
    r.step(20.0);
    r.inject = vec![0xA5, 0x32, 0, 2, 0, 0, 0xCB];
    let mut animation = false;             // the stock firmware's "pages are up" flag is off while it plays
    for _ in 0..100 { r.step(10.0); animation |= r.rd(0x2000_C13D, 1)[0] == 0 && r.rd(0x2000_0004, 4) == [0; 4]; }
    r.step(8000.0);
    let up = r.rd(0x2000_C13D, 1)[0] == 1;
    c.push((r.sc.resets == resets + 1 && animation && up, format!("out of a deep sleep it plays the animation, then shows the clock (animation {animation}, pages up {up})")));
}

/// Settings: the knob moves the list.
fn settings(r: &mut Rig, c: &mut Checks) {
    r.go_to(|r| r.active() == 8);
    c.push((r.active() == 8, format!("reached Settings (page {})", r.active())));
    let row0 = r.field("ds_row", 1);
    r.turn(2);
    let row1 = r.field("ds_row", 1);
    c.push((row1 == row0 + 2, format!("the knob moves the Settings list ({row0} -> {row1})")));
    r.shot("ci_settings");
}

/// The user's own control keys (Studio's Controls page): the knob remapped to F20 (left) / F21 (right), F22 = select,
/// F23 = next screen, F24 = previous screen. They work on the screen, and the computer still gets them.
const CONTROLS: [u8; 6] = [0x6F, 0x70, 0x71, 0, 0x72, 0x73];
fn own_controls(r: &mut Rig, c: &mut Checks) {
    // the stock firmware reads its unused key combinations from address 0; the emulator's stand-in bootloader has 0x6F
    // (= F20) there, which would swallow that key
    r.kb.m.board.flash[..4].fill(0);
    r.kb.via(&[0x15, 0, 0, 0, 0, 0x6F]);
    r.kb.via(&[0x15, 0, 0, 1, 0, 0x70]);
    let keys = [(3usize, 1usize, 0x71u8), (3, 2, 0x72), (3, 3, 0x73)];                 // A, S, D -> F22, F23, F24
    for (row, col, k) in keys { r.kb.via(&[5, 0, row as u8, col as u8, 0, k]); }
    let (select, next, prev) = ((3, 1), (3, 2), (3, 3));
    let start = r.active();
    let stock = r.rd(0x2000_36AD, 1)[0];
    let heard0 = r.rd(0x801F_FF30, 4);
    r.tap(next);
    let heard1 = r.rd(0x801F_FF30, 4);
    c.push((heard1[..2] == [0x72, 0] && heard1[2] == heard0[2].wrapping_add(1), format!("the screen notes the key for Studio to hear ({heard0:02x?} -> {heard1:02x?})")));
    let one = (r.active(), r.rd(0x2000_36AD, 1)[0]);
    c.push((one != (start, stock), format!("the next-screen key works from the clock ({start}/{stock} -> {}/{})", one.0, one.1)));
    r.tap(prev);
    c.push((r.active() == start && r.rd(0x2000_36AD, 1)[0] == stock, "the previous-screen key goes back to it".into()));
    for _ in 0..40 { if r.active() == 8 { break; } r.tap(next); }
    c.push((r.active() == 8, format!("reached Settings with the next-screen key (page {})", r.active())));
    for ep in 0..8 { r.kb.take_reports(ep); }
    let row0 = r.field("ds_row", 1);
    r.turn(3);
    let row1 = r.field("ds_row", 1);
    r.turn(-1);
    let row2 = r.field("ds_row", 1);
    c.push((row1 == row0 + 3 && row2 == row0 + 2, format!("the remapped knob moves the Settings list ({row0} -> {row1} -> {row2})")));
    r.tap(select);
    c.push((r.field("ds_edit", 1) == 1, "the select key opens the row".into()));
    let sent: Vec<Vec<u8>> = (0..8).flat_map(|ep| r.kb.take_reports(ep)).collect();
    let count = |k: u8| sent.iter().filter(|x| x.get(2) == Some(&k)).count();
    c.push((count(0x70) == 3 && count(0x6F) == 1, format!("the computer still gets them (F21 x{}, F20 x{})", count(0x70), count(0x6F))));
    r.shot("ci_own_controls");
    // the knob's press (Mute) and Calculator kept their own keys: they work next to the remapped turn, unless the keyboard
    // is in computer mode (Calculator + knob press; the slot Studio's Controls page reads and clears)
    r.tap(CALC);
    let closed = r.field("ds_edit", 1);
    r.tap(KNOB_PRESS);
    let opened = r.field("ds_edit", 1);
    c.push((closed == 0 && opened == 1, format!("Calculator closes the row and the knob press opens it ({closed}, {opened})")));
    r.tap(CALC);
    r.kb.via(&[0x05, 5, 7, 0, 0, 1]);
    r.tap(KNOB_PRESS);
    let kept = r.field("ds_edit", 1);
    r.kb.via(&[0x05, 5, 7, 0, 0, 0]);
    r.tap(KNOB_PRESS);
    let back = r.field("ds_edit", 1);
    c.push((kept == 0 && back == 1, format!("computer mode keeps the knob press from the screen, screen mode gives it back ({kept}, {back})")));
}

/// Pomodoro: start it with the knob, it counts down on its own.
fn pomodoro(r: &mut Rig, c: &mut Checks) {
    if !r.go_to(|r| r.active() == 3) { c.push((false, "reached Pomodoro".into())); return; }
    r.tap(KNOB_PRESS);
    let l0 = r.field("pm_left", 4);
    r.step(3000.0);
    let l1 = r.field("pm_left", 4);
    c.push((r.field("pm_running", 4) == 1 && l1 < l0, format!("Pomodoro runs on the screen ({l0} -> {l1} ms)")));
    r.tap(CALC);
    r.shot("ci_pomodoro");
}

/// The dice: a turn of the knob rolls them.
fn dice(r: &mut Rig, c: &mut Checks) {
    if !r.go_to(|r| r.active() == 10 && r.field("app_cur", 4) == 5) { c.push((false, "reached the dice".into())); return; }
    r.kb.knob(1, 3.0);
    r.step(3500.0);
    let res = r.field("dc_res", 1);
    c.push(((1..=6).contains(&res) && r.field("sc_app", 1) == 5, format!("the dice roll on the screen (rolled {res})")));
    r.shot("ci_dice");
}

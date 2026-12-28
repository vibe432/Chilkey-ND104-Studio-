//! The knob controller: knows which page is up and gives the knob (and, when asked, the keyboard)
//! its meaning there. Spotify network calls run on a worker thread so the knob never waits.
use crate::games::{Game, GameKind};
use crate::platform::{self, *};
use nd104_core::{config::Config, device::Device, pet::Pet, protocol as p, say, spotify::Spotify, store, sysinfo_ext};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub type Shared = Arc<Mutex<SharedState>>;

#[derive(Default)]
pub struct SharedState {
    pub page: Option<u8>,
    pub since: Option<Instant>,
    pub typing: bool,
    pub pet_stage_sent: Option<String>,
    #[allow(dead_code)]   // (set when Notes change; nothing reads it yet)
    pub notes_dirty: bool,
    pub screen_restarted: bool,     // set by the knob thread, handled by the main loop: resend clock, weather, music
}

type Job = Box<dyn FnOnce(&mut Spotify) + Send>;

/// A background picture upload is running (pet sprites / fish tank): don't start another on top of it.
static PET_UPLOADING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static TANK_UPLOADING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

// ---------------------------------------------------------------- the Spotify picker rows
#[derive(Clone, Debug)]
pub struct Row { pub kind: &'static str, pub name: String, pub sub: String, pub image: Option<String>, pub uri: String, pub ctx: String }

impl Row {
    fn new(kind: &'static str, name: impl Into<String>, sub: impl Into<String>) -> Row {
        Row { kind, name: name.into(), sub: sub.into(), image: None, uri: String::new(), ctx: String::new() }
    }
}

const SHUFFLE: usize = 0; const PREV: usize = 1; const PLAY: usize = 2; const NEXT: usize = 3;
const VOLUME: usize = 4; const DJ: usize = 5; const LIKE: usize = 6; const LISTS: usize = 7; const N_BUTTONS: usize = 8;

/// Clock page styles (screen firmware draws them): which are built in, and the knob while on the clock page.
#[derive(Default)]
struct ClockUi { mask: u32, mask_at: Option<Instant>, sent: bool, look: [u8; 4], preview: Option<u8>,
                 /// the screen runs Settings itself (query 0x49): None = not asked yet
                 on_screen: Option<bool>,
                 /// (style, look) last agreed between Studio's config and the screen
                 synced: Option<(u8, [u8; 4])> }
use nd104_core::config::CLOCK_STYLES;
pub const CLOCK_STYLE_NAMES: [&str; 31] = ["Classic", "Nixie", "Flip", "Retro LCD", "Pixel", "Candy", "Neon", "Doodle", "Binary", "UFO", "Roman", "Dot matrix", "60s Groovy", "70s Sunset", "80s Synthwave", "90s Arcade", "Psychedelic melt", "Kaleidoscope", "Op-art", "3D blocks", "Lava lamp", "Seasons", "Space", "Angel numbers", "Balloons", "Neon sign", "Stained glass", "Kawaii gamer", "Cat clock", "Circuit board", "Sky writer"];
pub const CLOCK_LAYOUTS: [&str; 3] = ["classic", "big", "banner"];
pub const CLOCK_SIDES: [&str; 2] = ["left", "right"];
pub const OS_ICONS: [&str; 3] = ["windows", "linux", "apple"];

/// 1 when the weather location is south of the equator (the Seasons clock face turns the year round)
fn south() -> u8 { (Config::load().float("weather", "lat").unwrap_or(1.0) < 0.0) as u8 }

/// The clock page's layout, its side, the OS icon and whether the faces hold still (Settings / Studio, [clock] layout,
/// side, os_icon, still).
pub fn clock_look(c: &Config) -> [u8; 4] {
    let pick = |list: &[&str], key: &str, def: &str| list.iter().position(|x| *x == c.str("clock", key, def)).unwrap_or(0) as u8;
    [pick(&CLOCK_LAYOUTS, "layout", "classic"), pick(&CLOCK_SIDES, "side", "left"), pick(&OS_ICONS, "os_icon", "windows"), c.bool("clock", "still", false) as u8]
}

pub struct Knob {
    /// the keyboard is reached without the screen's own USB link (Bluetooth, 2.4G, keyboard relay): poll less
    slow_link: bool,
    slow_said: Option<Instant>,
    page_fails: u32,              // page checks in a row that got no answer (the 2.4G dongle swallows screen frames)
    input: Box<dyn Input>,
    media: Box<dyn Media>,
    shared: Shared,
    jobs: crossbeam_channel::Sender<Job>,
    covers: crossbeam_channel::Sender<Row>,
    mode_block: bool,
    /// (bridge, mode) from the screen (protocol::knob_route), checked every 5 s; when it was last checked
    kb_route: (u8, u8), kb_route_at: Instant,
    /// Regular mode set from this computer (Calc + knob press) for keyboards whose firmware can't switch itself:
    /// the knob is the computer's volume and Calc opens the calculator again
    pc_volume: bool, calc_down: bool,
    /// Does the keyboard pass the knob to the screen's own pages (Settings, Dice, Pomodoro, DVD)? Learned on the first
    /// turn there: the screen's count of knob codes is read before and after. None = not known yet; false = this
    /// computer sends each one on (op 33). The count before the turn (read on arriving at such a page).
    kb_passes: Option<bool>, knob_base: Option<u8>,
    // spotify page
    sel: usize, volmode: bool, volume: u8, vol_dirty: bool,
    sp_state: Arc<Mutex<SpState>>,
    picker: Arc<Mutex<Option<Picker>>>,
    // pages
    notes: Vec<store::Note>, ncur: usize, ntop: usize, notes_mtime: Option<std::time::SystemTime>,
    shift: bool, caps: bool, ctrl: bool, type_last: Instant,
    pub pet: Arc<Mutex<Pet>>,
    game: Option<Arc<Game>>,
    settings: crate::knob::Settings,
    pm_pick: usize, pm_last: Option<p::PomodoroStatus>,
    tx_cache: HashMap<(u8, usize), Vec<u8>>,
    pet_slot6: usize, pet_item: Option<String>,
    search: Option<String>,                       // Spotify search box while typing
    draft: Arc<Mutex<Option<Vec<Row>>>>,          // a playlist being built: songs pressed are added, not played
    apps: crate::apps::Apps, apps_pic: String, last_app_check: Instant, audio: Option<crate::apps::Audio>, last_viz: Instant, last_apps_draw: Instant,
    last_boot_check: Instant, screen_boots: Option<u8>,
    scene_out: Arc<Mutex<Option<(u8, nd104_core::scene::Scene)>>>, scene_last: Vec<u8>, scene_at: Instant, scene_ok: Arc<std::sync::atomic::AtomicBool>,
    roll_frames: u32,
    land_resend: u8,
    rd: crate::radar::Ui,
    clk: ClockUi,
    last_knob: Instant,
    /// Knob / Calc the screen collected for the PC's pages (query 0x54; keyboard in screen mode): last check.
    sk_at: Instant,
    /// The knob keys this computer got itself lately: the original keyboard firmware sends each one here and to the screen.
    from_pc: Doubles,
    storage: crate::storage::Storage,
    pm_scene_at: Instant, page_bits: u8, page_bits_at: Instant, wifi_scene_at: Instant, wifi_was_running: bool,
    apps_text_app: Option<usize>, pet_tick: u32, last_settings_anim: Instant,
    tank: Arc<Mutex<nd104_core::tank::Tank>>, tank_art: Arc<Mutex<HashMap<u8, String>>>, last_tank: Instant, tank_finds_sent: String,
    last_pet_check: Instant,
    last_page_poll: Instant, last_pet_draw: Instant, last_sp_refresh: Instant, started: Instant, pet_retry: Instant,
}

#[derive(Default, Clone)]
#[allow(dead_code)]   // (on_phone: kept with the rest of the player state)
pub struct SpState { pub shuffle: bool, pub liked: bool, pub locked: bool, pub volume: u8, pub device: String, pub track_id: String, pub on_phone: bool, pub dj: bool }

pub struct Picker { pub rows: Vec<Row>, pub pick: usize, pub library: Vec<Row>, pub lib_pick: usize, pub slot_of: HashMap<String, u8>, pub loaded: std::collections::HashSet<String>, pub opened: Instant, pub ready_said: bool }

impl Picker {
    fn top(&self) -> usize { self.pick.saturating_sub(1).min(self.rows.len().saturating_sub(3)) }
    fn visible(&self) -> Vec<Row> { self.rows.iter().skip(self.top()).take(3).cloned().collect() }
    fn slot_for(&mut self, key: &str) -> u8 {
        if let Some(s) = self.slot_of.get(key) { return *s; }
        let used: Vec<u8> = self.slot_of.values().cloned().collect();
        let slot = (0..12u8).find(|s| !used.contains(s)).unwrap_or_else(|| {
            let vis: Vec<Option<String>> = self.visible().iter().map(|r| r.image.clone()).collect();
            let shown = |k: &String| vis.iter().flatten().any(|v| k.starts_with(v.as_str()));   // "x:hl" is shown when "x" is
            let old = self.slot_of.keys().find(|k| !shown(k)).cloned().unwrap_or_default();
            self.loaded.remove(&old);
            self.slot_of.remove(&old).unwrap_or(0)
        });
        self.slot_of.insert(key.to_string(), slot);
        slot
    }
}

impl Knob {
    pub fn new(shared: Shared) -> Knob {
        let (jobs, jrx) = crossbeam_channel::unbounded::<Job>();
        std::thread::spawn(move || {
            let mut sp = Spotify::default();
            for job in jrx {
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(&mut sp)));   // a failed request never stops the knob
                if r.is_err() { say!("spotify: a request failed"); }
            }
        });
        let picker: Arc<Mutex<Option<Picker>>> = Arc::new(Mutex::new(None));
        let (covers, crx) = crossbeam_channel::unbounded::<Row>();
        let pk = picker.clone();
        let ctx = covers.clone();
        std::thread::spawn(move || cover_worker(crx, pk, ctx));
        let c = Config::load();
        let mode = store::state_get("knob_mode").and_then(|v| v.as_str().map(String::from)).unwrap_or(c.str("nowplaying", "knob_mode", "block"));
        let now = Instant::now();
        Knob {
            input: platform::input(), media: platform::media(), shared, jobs, covers, mode_block: mode == "block",
            kb_route: (0, 0), kb_route_at: now - Duration::from_secs(60), pc_volume: false, calc_down: false, kb_passes: None, knob_base: None,
            sel: PLAY, volmode: false, volume: 100, vol_dirty: false, sp_state: Default::default(), picker,
            notes: store::notes_load(), ncur: 0, ntop: 0, notes_mtime: store::mtime(&nd104_core::paths::notes_file()),
            shift: false, caps: false, ctrl: false, type_last: now,
            pet: Arc::new(Mutex::new(Pet::load())), game: None, settings: Settings::default(), pm_pick: 0, pm_last: None,
            apps: crate::apps::Apps::new(), apps_pic: String::new(), last_app_check: now, audio: None, last_viz: now, last_apps_draw: now,
            search: None, draft: Default::default(), tx_cache: HashMap::new(), pet_slot6: nd104_core::sprites::SAD, pet_item: Some("mess".into()), last_boot_check: now, screen_boots: None, last_page_poll: now - Duration::from_secs(5), last_pet_check: now - Duration::from_secs(50), last_pet_draw: now, last_sp_refresh: now,
            started: now, pet_retry: now, slow_link: false, slow_said: None, page_fails: 0,
            roll_frames: 0, land_resend: 0,
            rd: crate::radar::Ui::new(), clk: ClockUi::default(), storage: crate::storage::Storage::new(), pm_scene_at: now, page_bits: 0, page_bits_at: now - Duration::from_secs(60), wifi_scene_at: now, wifi_was_running: false, apps_text_app: None, pet_tick: 0, last_settings_anim: now, last_knob: now, sk_at: now, from_pc: Doubles::default(), scene_out: Default::default(), scene_last: Vec::new(), scene_at: now, scene_ok: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            tank: Arc::new(Mutex::new(nd104_core::tank::Tank::load())), tank_art: Default::default(), last_tank: now, tank_finds_sent: String::new(),
        }
    }

    fn page(&self) -> Option<u8> { self.shared.lock().page }

    fn text_page(&mut self, page: u8, f: &[String], n: &[u8]) {
        if let Ok(kb) = Device::keyboard() { let _ = p::text_page(&kb, page, f, n, &mut self.tx_cache, false); }
    }

    // ------------------------------------------------------------ main loop
    pub fn run(mut self) {
        {   // scene sender: always the newest frame, never blocks the knob
            let (slot, ok) = (self.scene_out.clone(), self.scene_ok.clone());
            let mut fails = 0u32;
            std::thread::spawn(move || loop {
                let next = slot.lock().take();
                match next {
                    Some((app, sc)) => {
                        let sent = Device::screen_or_keyboard().map(|scr| nd104_core::scene::send(&scr, app, &sc));
                        if let Ok(Ok(false)) = sent {
                            if Device::screen_or_keyboard().ok().and_then(|scr| scr.np(&[27, 0]).ok().flatten()) == Some(0xFC) {
                                ok.store(false, std::sync::atomic::Ordering::Relaxed);
                                say!("apps: this firmware has no scenes - plain layout");
                            }
                        }
                        // didn't land whole: send it again a couple of times (unless a newer frame is waiting)
                        if !matches!(sent, Ok(Ok(true))) { say!("apps: a frame didn't land ({}), sending it again", match &sent { Ok(Ok(_)) => "screen said no".to_string(), Ok(Err(e)) | Err(e) => e.to_string() }); }
                        if matches!(sent, Ok(Ok(true))) { fails = 0; }
                        else if ok.load(std::sync::atomic::Ordering::Relaxed) && fails < 3 {
                            fails += 1;
                            std::thread::sleep(Duration::from_millis(30));
                            let mut g = slot.lock();
                            if g.is_none() { *g = Some((app, sc)); }
                        }
                    }
                    None => std::thread::sleep(Duration::from_millis(10)),
                }
            });
        }
        let (rtx, rrx) = crossbeam_channel::unbounded();
        crate::remote::start(rtx);
        // without the screen's own USB link every question goes through the keyboard (Bluetooth ~46 a second, the
        // keyboard's cable relay 60-140 ms each): poll less often there, so drawings get the link
        let (mut slow, mut slow_at) = (false, Instant::now() - Duration::from_secs(60));
        loop {
            if slow_at.elapsed() >= Duration::from_secs(5) { slow_at = Instant::now(); slow = !nd104_core::device::screen_present(); }
            self.slow_link = slow;
            for c in rrx.try_iter() {                  // the remote control: the same as turning / pressing the real knob
                use crate::platform::{KeyEvent, Source};
                // the screen runs Settings itself: the remote's knob goes to the screen as if from the keyboard (op 33)
                if self.page() == Some(0xE8) && self.clk.on_screen != Some(false) {
                    let codes: Vec<u16> = match c {
                        crate::remote::Cmd::Turn(n) => vec![if n > 0 { 0x01E9 } else { 0x01EA }; n.unsigned_abs() as usize],
                        crate::remote::Cmd::Press => vec![0x01E2],
                        crate::remote::Cmd::Calc => vec![0x0592],
                        _ => vec![],
                    };
                    if !codes.is_empty() {
                        if let Ok(scr) = Device::screen_or_keyboard() {
                            for k in codes { let _ = scr.np(&[33, k as u8, (k >> 8) as u8]); std::thread::sleep(Duration::from_millis(60)); }
                        }
                        continue;
                    }
                }
                match c {
                    crate::remote::Cmd::Turn(n) => for _ in 0..n.unsigned_abs() {
                        let t = Instant::now();
                        self.event(KeyEvent { source: Source::Knob, code: if n > 0 { crate::platform::KEY_VOLUMEUP } else { crate::platform::KEY_VOLUMEDOWN }, value: 1 });
                        if t.elapsed() > Duration::from_millis(1000) { say!("slow: knob turn took {} ms", t.elapsed().as_millis()); }
                    },
                    crate::remote::Cmd::Press => {                  // the knob's own press arrives as Mute
                        self.event(KeyEvent { source: Source::Knob, code: crate::platform::KEY_MUTE, value: 1 });
                        self.event(KeyEvent { source: Source::Knob, code: crate::platform::KEY_MUTE, value: 0 });
                    }
                    crate::remote::Cmd::Calc => {                   // the keyboard's Calc key
                        self.event(KeyEvent { source: Source::Knob, code: crate::platform::KEY_CALC, value: 1 });
                        self.event(KeyEvent { source: Source::Knob, code: crate::platform::KEY_CALC, value: 0 });
                    }
                    crate::remote::Cmd::Key(c) => {
                        self.event(KeyEvent { source: Source::Typing, code: c, value: 1 });
                        self.event(KeyEvent { source: Source::Typing, code: c, value: 0 });
                    }
                    crate::remote::Cmd::Hold(ms, n) => {                  // hold the knob down (turning n steps), then let go
                        self.event(KeyEvent { source: Source::Knob, code: crate::platform::KEY_CALC, value: 1 });
                        for _ in 0..n.unsigned_abs() {
                            std::thread::sleep(Duration::from_millis(60));
                            self.event(KeyEvent { source: Source::Knob, code: if n > 0 { crate::platform::KEY_VOLUMEUP } else { crate::platform::KEY_VOLUMEDOWN }, value: 1 });
                        }
                        std::thread::sleep(Duration::from_millis(ms as u64));
                        self.event(KeyEvent { source: Source::Knob, code: crate::platform::KEY_CALC, value: 0 });
                    }
                    crate::remote::Cmd::Library => { if self.page() == Some(0xE1) && self.picker.lock().is_none() { self.open_picker(false); } }
                    crate::remote::Cmd::Close => self.picker_close(),
                    crate::remote::Cmd::Poll => { std::thread::sleep(Duration::from_millis(150)); self.last_page_poll = Instant::now() - Duration::from_secs(5); }
                }
            }
            // no answer 3 times in a row (each one waits ~1 s, and the knob waits with it): ask every 8 s until it answers
            let every = if self.page_fails >= 3 { 8000 } else if slow { 600 } else { 280 };
            if self.last_page_poll.elapsed() >= Duration::from_millis(every) && !(self.apps.animating() && self.page() == Some(0xEA)) {
                self.last_page_poll = Instant::now();
                let t = Instant::now();
                self.poll_page();
                if t.elapsed() > Duration::from_millis(1000) {         // (at most once a minute: over the 2.4G dongle every check is slow)
                    if self.slow_said.is_none_or(|w| w.elapsed() >= Duration::from_secs(60)) { self.slow_said = Some(Instant::now()); say!("slow: page check took {} ms", t.elapsed().as_millis()); }
                }
            }
            let busy = self.apps.animating() && self.page() == Some(0xEA);                       // a roll: frames every ~60 ms
            crate::remote::BUSY.store(busy || (self.rd.play && self.page() == Some(0xED)) || self.game.is_some() || self.last_knob.elapsed() < Duration::from_secs(2), std::sync::atomic::Ordering::Relaxed);
            let pc_page = matches!(self.page(), Some(0xE1..=0xED)) && self.page() != Some(0xE8);
            if pc_page { self.screen_knob(); }
            for ev in self.input.poll(Duration::from_millis(if busy { 10 } else if pc_page { 40 } else { 100 })) { self.from_pc.note(&ev); self.event(ev); }
            if self.vol_dirty { self.vol_dirty = false; self.push_volume(); }
            if self.game.as_ref().is_some_and(|g| g.over()) { self.game_over(); }
            self.apps.sample_keys();
            crate::apps::minute_bucket(&mut self.apps);
            let t = Instant::now();
            if self.page() == Some(0xEA) { self.apps_tick(); }
            if self.page() == Some(0xED) { self.radar_tick(); }
            else if self.rd.prefetch_at.elapsed() >= Duration::from_secs(20) {     // keep it ready in the background
                self.rd.prefetch_at = Instant::now();
                // the rain and map are made on the PC ahead of time, but the map only goes to the screen when the
                // Radar screen is opened: until then it takes none of the screen's graphics memory
                if Config::load().bool("firmware", "radar", true) { self.radar_want(); }
            }
            if self.page() == Some(0xE3) && self.pm_scene_at.elapsed() >= Duration::from_millis(1000) { self.pomodoro_scene(); }
            if self.page() == Some(0xE4) { self.wifi_tick(); }
            self.storage.watch(self.page() == Some(0xE6));
            if self.page() == Some(0xE6) { self.storage_tick(); }
            // the pet lives on whatever screen is up: once a minute its clock moves on, and a warning flashes the keyboard
            if self.last_pet_check.elapsed() >= Duration::from_secs(60) {
                self.last_pet_check = Instant::now();
                let alert = { let mut p = self.pet.lock(); p.update(); p.save(); p.alert.take() };
                if let Some(a) = alert {
                    say!("pet: {a}");
                    std::thread::spawn(|| { let _ = p::keyboard_flash(0, 8, Duration::from_millis(300)); });
                    if self.page() == Some(0xE7) { self.pet_draw(); }
                }
            }
            // animated lighting effects only (2 breathing, 3-12 cycles and rainbows, 13 raindrops, 17 multisplash)
            if self.page() == Some(0xE8) && self.clk.on_screen != Some(true) && self.last_settings_anim.elapsed() >= Duration::from_millis(1500)
                && !matches!(self.settings.effect(), 0 | 1 | 2 | 3 | 4 | 50) {
                self.last_settings_anim = Instant::now();
                if self.page_bits_at.elapsed() > Duration::from_secs(30) {
                    self.page_bits_at = Instant::now();
                    self.page_bits = Device::keyboard().ok().and_then(|kb| p::query(&kb, 8).ok().flatten()).filter(|v| *v < 0xF0).unwrap_or(0);
                }
                self.settings_draw();
            }
            // the pet animates (two frames) only when its frames say so; otherwise it's redrawn on changes
            let pet_moves = { let mut p = self.pet.lock(); let (_, n) = p.view(); n.get(6).copied().unwrap_or(0xFF) != 0xFF };
            if self.page() == Some(0xE7) && self.game.is_none() && self.last_pet_draw.elapsed() >= Duration::from_millis(if pet_moves { 900 } else { 5000 }) {
                if self.page_bits_at.elapsed() > Duration::from_secs(30) {
                    self.page_bits_at = Instant::now();
                    self.page_bits = Device::keyboard().ok().and_then(|kb| p::query(&kb, 8).ok().flatten()).filter(|v| *v < 0xF0).unwrap_or(0);
                }
                if self.page_bits & 1 != 0 { self.pet_draw(); }
            }
            if t.elapsed() > Duration::from_millis(1000) { say!("slow: apps step took {} ms", t.elapsed().as_millis()); }
        }
    }

    /// With the keyboard in screen mode (screen-keys-knob: Calc + knob together) the knob and Calc reach only the screen.
    /// On the pages the PC runs (Spotify, Pomodoro, Notes, Pet + games, Tank, Apps, Storage, Wi-Fi, Radar) the screen
    /// keeps them for us (query 0x54: 1 right, 2 left, 3 press, 4 Calc); handled exactly like the knob events of old.
    fn screen_knob(&mut self) {
        // (on a slow link while a picture is going over: less often, so the picture gets the link)
        let every = if !self.slow_link { 45 } else if p::UPLOADS.load(std::sync::atomic::Ordering::Relaxed) > 0 { 450 } else { 180 };
        if self.sk_at.elapsed() < Duration::from_millis(every) { return; }
        self.sk_at = Instant::now();
        use crate::platform::{KeyEvent, Source, KEY_CALC, KEY_MUTE, KEY_VOLUMEDOWN, KEY_VOLUMEUP};
        let Ok(dev) = Device::keyboard() else { return };
        for _ in 0..16 {
            let Some(k) = p::query(&dev, 0x54).ok().flatten() else { return };
            let code = match k { 1 => KEY_VOLUMEUP, 2 => KEY_VOLUMEDOWN, 3 => KEY_MUTE, 4 => KEY_CALC, _ => return };   // 0 = none; FD = older firmware
            if !self.kb_switches_mode() {      // the same press may have come to this computer too: only one of the two counts
                for ev in self.input.poll(Duration::from_millis(10)) { self.from_pc.note(&ev); self.event(ev); }
                if self.from_pc.take(code) { continue; }
            }
            self.event(KeyEvent { source: Source::Knob, code, value: 1 });
            self.event(KeyEvent { source: Source::Knob, code, value: 0 });
        }
    }

    fn poll_page(&mut self) {
        // one connection for the whole check, the screen's own USB link when it's there (~2 ms a question, the
        // keyboard's relay is ~60-140 ms): a slow check is what kept every PC-drawn screen black after a switch
        let Ok(dev) = Device::screen_or_keyboard() else { return };
        let Some(page) = p::current_page(&dev).ok().flatten() else {
            // no answer (busy link, the 2.4G receiver): still hold the knob as the last known page / the knob mode says,
            // or the computer's volume moves together with the screen
            let last = self.shared.lock().page;
            self.hold_knob(last.unwrap_or(0));
            self.page_fails += 1;
            if self.page_fails == 3 { say!("the screen isn't answering (restarting, or the 2.4G receiver): checking its page every 8 s until it does"); }
            return;
        };
        if self.page_fails >= 3 { say!("the screen answers again"); }
        self.page_fails = 0;
        let changed = self.shared.lock().page != Some(page);
        if changed && self.kb_passes.is_none() { self.knob_base = p::knob_count(&dev); }
        if changed {
            let mut s = self.shared.lock();
            s.page = Some(page);
            s.since = Some(Instant::now());
            *nd104_core::scene::ARRIVAL.lock() = Some((page, Instant::now(), false));
        }
        // the clock page (a stock page: the stock counter says which) and its styles
        if self.clk.mask_at.is_none_or(|t| t.elapsed() > Duration::from_secs(30)) {
            self.clk.mask_at = Some(Instant::now());
            // bit n-1 = style n (Classic is always there); 0 = this firmware has no styles
            // bit n = style n built in: styles 1-7 (query 0x43), 8-10 (0x45); Classic always
            let q = |w: u8| p::query(&dev, w).ok().flatten().filter(|v| *v < 0x80).unwrap_or(0) as u32;
            let (lo, hi, hi2, hi3, hi4) = (q(0x43), q(0x45), q(0x46), q(0x47), q(0x48));   // styles 1-7, 8-14, 15-21, 22-28, 29-31
            self.clk.mask = if lo | hi | hi2 | hi3 | hi4 != 0 { 1 | lo << 1 | hi << 8 | hi2 << 15 | hi3 << 22 | (hi4 & 7) << 29 } else { 0 };
            // a query that fails (busy link, Bluetooth hiccup) keeps the last answer: a wrong "no" sent the remote's knob to the PC
            if let Some(v) = p::query(&dev, 0x49).ok().flatten().filter(|v| *v < 0x80) { self.clk.on_screen = Some(v == 1); }
            if self.clk.on_screen == Some(true) { self.clock_sync(); }
            else if self.clk.mask > 1 && (!self.clk.sent || clock_look(&Config::load()) != self.clk.look) { self.clock_send(); }   // new layout/side/icon: send it
        }
        // what the knob holds
        if self.kb_route_at.elapsed() >= Duration::from_secs(5) {
            self.kb_route_at = Instant::now();
            if let Some(mut r) = p::knob_route(&dev).or(Some(self.kb_route)) {
                // the screen-link firmware keeps its knob mode in the key map (layer 5, row 7, col 0: 0 = screen): ask the
                // keyboard itself, the screen only learns it when Settings is opened
                if r.0 == 1 || (r.0 == 0 && self.kb_switches_mode()) {
                    if let Some(v) = Device::keyboard().ok().and_then(|kb| kb.via(&[0x04, 5, 7, 0], 4).ok().flatten()).filter(|v| v.len() >= 6) {
                        r.1 = if v[4] | v[5] != 0 { 2 } else { 1 };
                    }
                }
                if r != self.kb_route { say!("knob: keyboard firmware {}, knob to {}", ["not known yet", "screen-link", "original"][r.0 as usize], ["not known", "the screen", "the computer"][r.1 as usize]); }
                self.kb_route = r;
            }
        }
        self.hold_knob(page);
        if self.last_boot_check.elapsed() >= Duration::from_secs(5) {      // also while you're switching screens
            self.last_boot_check = Instant::now();
            // the screen counts its own restarts (crash-log byte 4): after an install or a crash, everything
            // we sent before is gone, so forget what we think is on it and send it all again
            if let Some(b) = p::query(&dev, 0x84).ok().flatten().filter(|b| *b < 0xFA) {
                if self.screen_boots.is_some_and(|old| old != b) {
                    say!("screen restarted: sending everything again");
                    self.tx_cache.clear();
                    self.apps_pic.clear(); self.apps_text_app = None;
                    self.pet_retry = Instant::now();
                    { let mut s = self.shared.lock(); s.pet_stage_sent = None; s.screen_restarted = true; }
                    self.tank_art.lock().clear();
                    self.tank_finds_sent.clear();
                    *self.rd.map_on.lock() = None;
                    self.clk.sent = false; self.clk.mask_at = None;                 // the clock style goes again
                    self.page_bits_at = Instant::now() - Duration::from_secs(60);   // check what the new firmware can do
                    self.entered(page);
                }
                self.screen_boots = Some(b);
            }
        }
        if changed { self.entered(page); }
        self.pomodoro_watch();
        if page == 0xE1 && self.last_sp_refresh.elapsed() > Duration::from_secs(2) { self.last_sp_refresh = Instant::now(); self.sp_refresh(); }
        if page == 0xE7 && self.game.is_none() && self.last_pet_draw.elapsed() > Duration::from_secs(2) { self.pet_draw(); }
        if page == 0xEC && self.last_tank.elapsed() > Duration::from_secs(2) { self.tank_tick(); }
        if self.input.typing_held() && self.game.is_none() && self.type_last.elapsed() > Duration::from_secs(300) { self.typing_stop(); }
        // the pet's pictures: once per stage, in the background
        let (stage, species, color) = { let p = self.pet.lock(); (p.stage().to_string(), p.s.species.clone(), p.s.color.clone()) };
        let stage_key = format!("{species}/{color}/{stage}");
        let sent = self.shared.lock().pet_stage_sent.clone();
        // (never while the last upload is still going: over Bluetooth one takes longer than the 30 s retry, and
        // starting another on top kept 2-3 going at once on the slow link, none ever finishing)
        if sent.as_deref() != Some(stage_key.as_str()) && self.started.elapsed() > Duration::from_secs(20) && Instant::now() >= self.pet_retry && page != 0xE1
            && !PET_UPLOADING.swap(true, std::sync::atomic::Ordering::AcqRel) {
            self.pet_retry = Instant::now() + Duration::from_secs(30);
            let sh = self.shared.clone();
            std::thread::spawn(move || {
                struct Done;
                impl Drop for Done { fn drop(&mut self) { PET_UPLOADING.store(false, std::sync::atomic::Ordering::Release); } }
                let _done = Done;
                let Ok(scr) = Device::screen_or_keyboard() else { return };
                for slot in [0u8, 1, 7, 2, 3, 4, 5, 6] {
                    let img = nd104_core::sprites::cutout(if slot == 7 { nd104_core::sprites::item("mess") } else { nd104_core::sprites::frame(&species, &stage, slot as usize, &color) });
                    match p::pet_sprite(&scr, slot, &img) {
                        Ok(true) => {}
                        r => { say!("pet: sprite {slot} not accepted ({r:?})"); return; }
                    }
                }
                sh.lock().pet_stage_sent = Some(stage_key.clone());
                say!("pet: {species} ({color}) {stage} sprites on the screen");
            });
        }
    }

    fn entered(&mut self, page: u8) {
        if page != 0xE1 { self.volmode = false; self.picker_close(); }
        if self.input.typing_held() && page != 0xE5 && self.game.is_none() { self.typing_stop(); }
        let pet_pages = matches!(page, 0xE7 | 0xE9 | 0xEB);   // pet, block breaker, game screen
        if let Some(g) = &self.game { if !pet_pages { g.quit(); } }
        if !pet_pages { let mut p = self.pet.lock(); p.menu = nd104_core::pet::Menu::Main; p.sel = 0; p.menu_games = false; }
        match page {
            0xE1 => { self.send_flags(); let _ = Device::keyboard().map(|kb| p::highlight(&kb, self.sel as u8)); self.sp_refresh(); }
            0xE5 => { self.page_bits_at = Instant::now() - Duration::from_secs(60); self.notes_draw(""); if Config::load().bool("notes", "auto_typing", true) { self.typing_start(); } }
            0xE7 => self.pet_draw(),
            0xEC => { self.tank_finds_sent.clear(); { let mut t = self.tank.lock(); t.changed_fish = true; t.changed_decor = true; } self.tank_tick(); }
            0xEA => { self.apps_sync(true); }
            0xE8 if self.clk.on_screen == Some(true) => {}     // the screen runs Settings itself (knob + Calc, saved on the screen)
            0xE8 => { self.settings.load(&mut *self.media); self.settings.edit = false; self.clk.preview = Some(0xFE); self.settings_draw(); }
            0xED => self.radar_enter(),
            0xE6 => { self.page_bits_at = Instant::now() - Duration::from_secs(60); self.storage.entered(); }
            _ if self.rd.keys => self.radar_keys(false),
            _ => {}
        }
        // away from the Radar page the screen gives the map's memory back: send it again on the way back in
        if page != 0xED { *self.rd.map_on.lock() = None; }
        match page {
            0xE3 => self.pomodoro_scene(),
            0xE4 => self.wifi_scene(),
            _ => {}
        }
    }

    fn event(&mut self, ev: KeyEvent) {
        let page = self.page();
        if ev.source == Source::Knob { self.last_knob = Instant::now(); }
        if ev.source == Source::Typing && ev.value == 1 { crate::apps::KEYSTROKES.fetch_add(1, std::sync::atomic::Ordering::Relaxed); }
        if ev.source == Source::Typing {
            if self.rd.keys { return self.radar_arrow(ev.code, ev.value); }
            if let Some(g) = &self.game { g.key(ev.code, ev.value); return; }
            if self.search.is_some() { self.search_key(ev.code, ev.value); return; }
            if self.shared.lock().typing { self.type_key(ev.code, ev.value); }
            return;
        }
        if ev.source == Source::Knob && ev.code == KEY_CALC { self.calc_down = ev.value != 0; }
        // Calc + knob press: regular mode (knob = computer volume, Calc = calculator) and back. The screen-link keyboard
        // firmware does this itself; for the original firmware this computer does it.
        if ev.source == Source::Knob && ev.code == KEY_MUTE && ev.value == 1 && self.calc_down && !self.kb_switches_mode() {
            self.pc_volume = !self.pc_volume;
            self.calc_down = false;
            say!("knob: {}", if self.pc_volume { "regular mode (Calc + knob): the knob is the computer's volume again" } else { "screen mode (Calc + knob): the knob drives the screen" });
            return;
        }
        if ev.source == Source::Knob && ev.code == KEY_MUTE && self.calc_down && !self.kb_switches_mode() { return; }   // (its release)
        if ev.source == Source::Knob && ev.value == 1 && !self.kb_switches_mode() && self.screen_runs_page(page) {
            // the screen runs this page itself and needs the knob from the keyboard. Some original keyboard firmwares
            // pass it on, some don't: find out once, then send it on from here when the keyboard doesn't.
            let code: Option<u16> = match ev.code { KEY_VOLUMEUP => Some(0x01E9), KEY_VOLUMEDOWN => Some(0x01EA), KEY_MUTE | KEY_PLAYPAUSE => Some(0x01E2), KEY_CALC => Some(0x0592), _ => None };
            if let (Some(k), Ok(scr)) = (code, Device::screen_or_keyboard()) {
                if self.kb_passes.is_none() {
                    let before = self.knob_base.or_else(|| p::knob_count(&scr));
                    std::thread::sleep(Duration::from_millis(300));
                    if let (Some(b), Some(a)) = (before, p::knob_count(&scr)) {
                        self.kb_passes = Some(a != b);
                        say!("knob: the keyboard {} the knob to the screen's own pages{}", if a != b { "passes" } else { "doesn't pass" }, if a != b { "" } else { ": sending it on from this computer" });
                    }
                }
                if self.kb_passes == Some(false) { let _ = scr.np(&[33, k as u8, (k >> 8) as u8]); }
            }
            return;
        }
        if page == Some(0xED) && ev.source == Source::Knob { return self.radar_key(ev.code, ev.value); }   // needs releases too
        if ev.value == 0 { return; }
        match page {
            Some(0xE1) => self.spotify_key(ev.code),
            Some(0xE3) => self.pomodoro_key(ev.code, ev.value),
            Some(0xE5) => self.notes_knob(ev.code, ev.value),
            Some(0xE7) | Some(0xE9) | Some(0xEB) => self.pet_key(ev.code, ev.value),
            Some(0xEC) => self.tank_key(ev.code, ev.value),
            Some(0xEA) => {
                if code_turn(ev.code) != 0 { self.apps.turn(code_turn(ev.code)); self.apps_draw(); }
                else if KNOB_PRESS.contains(&ev.code) && ev.value == 1 { self.apps.press(); self.apps_draw(); }
            }
            Some(0xE8) if self.clk.on_screen == Some(true) => {}   // held only so the PC's volume doesn't change; the screen has the knob
            Some(0xE8) => {
                if self.settings.at() == ("style", true) && code_turn(ev.code) != 0 {   // the clock style: live, on the clock too
                    self.clock_step(code_turn(ev.code));
                    return self.settings_draw();
                }
                if self.settings.key(ev.code, ev.value, &mut *self.media, &mut self.mode_block) {
                    if self.clk.mask > 1 && clock_look(&Config::load()) != self.clk.look { self.clock_send(); }   // a new clock look: at once
                    self.settings_draw();
                }
            }
            Some(0xE6) => {                                 // Storage: turn picks a drive / a button, press opens / does it
                if !Config::load().bool("storage", "knob", true) { return; }
                let (t, pr) = (code_turn(ev.code), KNOB_PRESS.contains(&ev.code) && ev.value == 1);
                if t != 0 || pr { self.storage.knob(t, pr); self.storage_tick(); }
            }
            Some(0xE4) => {                                 // Wi-Fi: press = speed test (on this computer)
                if KNOB_PRESS.contains(&ev.code) && ev.value == 1 && self.page_bits_now() & 4 != 0 && crate::speedtest::start() { self.wifi_scene(); }
            }
            _ => {}   // elsewhere the knob is held and does nothing ("block")
        }
    }

    // ------------------------------------------------------------ Spotify page
    fn send_flags(&mut self) {
        let s = self.sp_state.lock().clone();
        let dj = s.dj || self.media.now().map(|t| t.artist.trim() == "DJ X").unwrap_or(false);
        if let Ok(kb) = Device::keyboard() { let _ = p::np_flags_dj(&kb, s.shuffle, self.volmode, s.liked, s.locked && self.volmode, self.volume, dj); }
    }

    fn sp_refresh(&mut self) {
        let st = self.sp_state.clone();
        let volmode = self.volmode;
        self.jobs.send(Box::new(move |sp: &mut Spotify| {
            if !sp.ready() { return; }
            let Ok(Some(pl)) = sp.player() else { return };
            let mut s = st.lock();
            s.shuffle = pl["shuffle_state"].as_bool().unwrap_or(false);
            s.dj = pl["context"]["uri"].as_str() == Some(nd104_core::spotify::DJ_URI);
            let need_cover = s.dj && nd104_core::spotify::DJ_COVER.lock().unwrap().is_none();
            drop(s);
            if need_cover { let _ = sp.dj_cover(); }
            let mut s = st.lock();
            s.device = pl["device"]["name"].as_str().unwrap_or("").into();
            s.locked = !pl["device"]["supports_volume"].as_bool().unwrap_or(true);
            if !volmode { if let Some(v) = pl["device"]["volume_percent"].as_u64() { s.volume = v as u8; } }
            let tid = pl["item"]["id"].as_str().unwrap_or("").to_string();
            if !tid.is_empty() && tid != s.track_id {
                s.track_id = tid.clone();
                drop(s);
                let liked = sp.is_liked(&tid).unwrap_or(false);
                st.lock().liked = liked;
            }
        })).ok();
        // flags go out on the next refresh (cheap, and the screen only redraws what changed)
        let s = self.sp_state.lock().clone();
        if !self.volmode { self.volume = s.volume; }
        self.send_flags();
    }

    fn spotify_key(&mut self, code: u16) {
        self.spotify_key_inner(code);
        if std::env::var_os("ND104_UI_LOG").is_some() {   // recordings/tests: where the Spotify page is now
            let g = self.picker.lock();
            match g.as_ref() {
                Some(pk) => { let names: Vec<String> = pk.rows.iter().map(|r| r.name.clone()).collect(); ui_log("library", &names, pk.pick); }
                None => { let names: Vec<String> = ["SHUFFLE", "PREV", "PLAY", "NEXT", "VOLUME", "DJ", "LIKE", "LISTS"].iter().map(|x| x.to_string()).collect();
                          ui_log("spotify", &names, if self.volmode { 4 } else { self.sel }); }
            }
        }
    }

    fn spotify_key_inner(&mut self, code: u16) {
        if self.picker.lock().is_some() { return self.picker_key(code); }
        let (up, down) = (code == KEY_VOLUMEUP, code == KEY_VOLUMEDOWN);
        if self.volmode {
            if up || down {
                if !self.sp_state.lock().locked { self.volume = (self.volume as i32 + if up { 5 } else { -5 }).clamp(0, 100) as u8; self.vol_dirty = true; self.send_flags(); }
            } else if KNOB_PRESS.contains(&code) {
                self.volmode = false; self.send_flags();
                let _ = Device::keyboard().map(|kb| p::highlight(&kb, self.sel as u8));
            }
            return;
        }
        if up || down {
            self.sel = (self.sel + if up { 1 } else { N_BUTTONS - 1 }) % N_BUTTONS;
            let dj = self.sp_state.lock().dj || self.media.now().map(|t| t.artist.trim() == "DJ X").unwrap_or(false);
            if self.sel == DJ && !dj { self.sel = (self.sel + if up { 1 } else { N_BUTTONS - 1 }) % N_BUTTONS; }   // DJ button only in DJ mode
            let _ = Device::keyboard().map(|kb| p::highlight(&kb, self.sel as u8));
        } else if KNOB_PRESS.contains(&code) {
            self.activate();
        } else if code == KEY_NEXTSONG { self.media.command("next"); } else if code == KEY_PREVIOUSSONG { self.media.command("previous"); }
    }

    fn activate(&mut self) {
        match self.sel {
            SHUFFLE => {
                let on = { let mut s = self.sp_state.lock(); s.shuffle = !s.shuffle; s.shuffle };
                self.send_flags();
                self.media.set_shuffle(on);
                self.jobs.send(Box::new(move |sp: &mut Spotify| { if sp.ready() { let _ = sp.set_shuffle(on); } })).ok();
            }
            VOLUME if self.sp_state.lock().locked => self.open_picker(true),     // phones: offer the device list instead
            VOLUME => { self.volmode = true; let _ = Device::keyboard().map(|kb| p::highlight(&kb, 0xFF)); self.send_flags(); }
            LIKE => {
                let (tid, on) = { let mut s = self.sp_state.lock(); s.liked = !s.liked; (s.track_id.clone(), s.liked) };
                self.send_flags();
                if !tid.is_empty() { self.jobs.send(Box::new(move |sp: &mut Spotify| { let _ = sp.set_liked(&tid, on); })).ok(); }
            }
            LISTS => self.open_picker(false),
            DJ => { self.jobs.send(Box::new(|sp: &mut Spotify| {        // a fresh DJ session: new intro, new mix
                match sp.play_context(nd104_core::spotify::DJ_URI, None) { Ok(_) => say!("spotify: new DJ mix"), Err(e) => say!("spotify: DJ didn't start ({e})") }
            })).ok(); }
            PREV => self.media.command("previous"),
            NEXT => self.media.command("next"),
            _ => self.media.command("playpause"),
        }
    }

    fn push_volume(&mut self) {
        let v = self.volume;
        let locked = self.sp_state.lock().locked;
        let device = self.sp_state.lock().device.clone();
        if device.is_empty() { self.media.set_volume(v as f64 / 100.0); return; }
        if locked { return; }
        self.jobs.send(Box::new(move |sp: &mut Spotify| { let _ = sp.set_volume(v); })).ok();
    }

    // ------------------------------------------------------------ Your Library / playlists / devices
    fn open_picker(&mut self, devices: bool) {
        let pk = self.picker.clone();
        let covers = self.covers.clone();
        let sp_state = self.sp_state.clone();
        let draft = self.draft.clone();
        self.jobs.send(Box::new(move |sp: &mut Spotify| {
            if !sp.ready() { say!("playlists: connect Spotify in ND104 Studio first"); return; }
            let building = draft.lock().as_ref().map(|d| d.len());
            let lists: Vec<Row> = sp.playlists().unwrap_or_default().into_iter().map(|pl| Row { kind: "playlist", name: pl.name, sub: pl.sub, image: pl.image, uri: pl.uri, ctx: String::new() }).collect();
            let dev = sp_state.lock().device.clone();
            // Showcase "hide my personal details": the device is often named after the computer (= the user's name)
            let dev = if !dev.is_empty() && Config::load().bool("showcase", "hide_personal", false) { "this computer".to_string() } else { dev };
            let mut library = vec![Row { image: Some("nd104:back".into()), ..Row::new("back", "Back", "Close the library") },
                                   Row { image: Some("nd104:search".into()), ..Row::new("search", "Search Spotify", "Type on the keyboard to find songs") },
                                   Row { image: Some(sp.dj_cover().unwrap_or_else(|| "nd104:dev:speaker".into())), ..Row::new("dj", "Spotify DJ", "Your personal DJ, on this device") },
                                   Row { image: Some("nd104:build".into()), ..match building { Some(n) => Row::new("build", format!("Save playlist ({n} songs)"), if n == 0 { "Pick songs to add - press here with none to cancel" } else { "Press to save it to your Spotify" }),
                                                    None => Row::new("build", "Build a playlist", "Songs you pick get added instead of played") } },
                                   Row { image: Some("nd104:connect".into()), ..Row::new("connect", "Connect to a device", if dev.is_empty() { "Spotify Connect".into() } else { format!("Playing on {dev}") }) }];
            library.extend(lists.clone());
            let mut p = Picker { rows: library.clone(), pick: 1, library, lib_pick: 1, slot_of: HashMap::new(), loaded: Default::default(), opened: Instant::now(), ready_said: false };
            if devices { p.rows = device_rows(sp); p.pick = 1; p.lib_pick = 1; }
            *pk.lock() = Some(p);
            draw_picker(&pk, &covers);
            for r in lists { let _ = covers.send(r); }
        })).ok();
    }

    fn picker_close(&mut self) {
        if self.search.take().is_some() { self.input.grab_typing(false); }
        if self.picker.lock().take().is_some() {
            let _ = Device::keyboard().map(|kb| p::playlist_show(&kb, &[], 0, &[], false));
            let _ = Device::keyboard().map(|kb| p::highlight(&kb, self.sel as u8));
        }
    }

    fn picker_key(&mut self, code: u16) {
        if code == KEY_VOLUMEUP || code == KEY_VOLUMEDOWN {
            if let Some(p) = self.picker.lock().as_mut() { p.pick = (p.pick as i64 + if code == KEY_VOLUMEUP { 1 } else { -1 }).clamp(0, p.rows.len() as i64 - 1) as usize; }
            draw_picker(&self.picker, &self.covers);
            return;
        }
        if !KNOB_PRESS.contains(&code) { return; }
        let row = { let g = self.picker.lock(); g.as_ref().map(|p| p.rows[p.pick].clone()) };
        let Some(row) = row else { return };
        let (pk, covers) = (self.picker.clone(), self.covers.clone());
        match row.kind {
            "back" => {
                let at_library = self.picker.lock().as_ref().map(|p| p.rows.first().map(|r| r.name.clone()) == p.library.first().map(|r| r.name.clone())).unwrap_or(true);
                if at_library { self.picker_close(); } else {
                    if let Some(p) = self.picker.lock().as_mut() { p.rows = p.library.clone(); p.pick = p.lib_pick; }
                    draw_picker(&pk, &covers);
                }
            }
            "search" => self.search_start(),
            "dj" => { self.picker_close(); self.jobs.send(Box::new(|sp: &mut Spotify| {
                match sp.play_context(nd104_core::spotify::DJ_URI, None) { Ok(_) => say!("spotify: DJ started"), Err(e) => say!("spotify: DJ didn't start ({e})") }
            })).ok(); }
            "build" => {
                let saving = self.draft.lock().clone();
                match saving {
                    None => { *self.draft.lock() = Some(Vec::new()); }
                    Some(d) if d.is_empty() => { *self.draft.lock() = None; }
                    Some(d) => {
                        *self.draft.lock() = None;
                        let name = format!("Keyboard mix {}", chrono::Local::now().format("%b %-d"));
                        let uris: Vec<String> = d.iter().map(|r| r.uri.clone()).collect();
                        self.jobs.send(Box::new(move |sp: &mut Spotify| {
                            match sp.create_playlist(&name, "Built on my ND104", &uris) {
                                Ok(_) => say!("spotify: saved playlist {name} ({} songs)", uris.len()),
                                Err(e) => say!("spotify: couldn't save the playlist ({e}) - log in to Spotify again in Studio to allow playlists"),
                            }
                        })).ok();
                    }
                }
                let n = self.draft.lock().as_ref().map(|d| d.len());
                if let Some(p) = self.picker.lock().as_mut() {
                    let row = Row { image: Some("nd104:build".into()), ..match n { Some(k) => Row::new("build", format!("Save playlist ({k} songs)"), "Pick songs to add - press here with none to cancel"),
                                        None => Row::new("build", "Build a playlist", "Saved! Songs play again when pressed") } };
                    if let Some(r) = p.rows.iter_mut().find(|r| r.kind == "build") { *r = row.clone(); }
                    if let Some(r) = p.library.iter_mut().find(|r| r.kind == "build") { *r = row; }
                }
                draw_picker(&pk, &covers);
            }
            "connect" => { self.jobs.send(Box::new(move |sp: &mut Spotify| {
                let rows = device_rows(sp);
                if let Some(p) = pk.lock().as_mut() { p.lib_pick = p.pick; p.rows = rows; p.pick = 1; }
                draw_picker(&pk, &covers);
            })).ok(); }
            "device" => { self.picker_close(); let id = row.uri.clone(); let st = self.sp_state.clone();
                self.jobs.send(Box::new(move |sp: &mut Spotify| { if sp.transfer(&id).is_ok() { say!("connect: playing on {}", row.name); st.lock().device = row.name.clone(); } })).ok(); }
            "playlist" => { self.jobs.send(Box::new(move |sp: &mut Spotify| {
                let tracks = sp.playlist_tracks(&row.uri).unwrap_or_default();
                let mut rows = vec![Row { image: Some("nd104:back".into()), ..Row::new("back", row.name.clone(), "Back to Your Library") },
                                    Row { kind: "playall", image: row.image.clone(), uri: row.uri.clone(), ..Row::new("playall", "Play playlist", row.sub.clone()) }];
                rows.extend(tracks.into_iter().map(|t| Row { kind: "track", name: t.name, sub: t.artists, image: t.image, uri: t.uri, ctx: row.uri.clone() }));
                if let Some(p) = pk.lock().as_mut() { p.lib_pick = p.pick; p.rows = rows; p.pick = 1; }
                draw_picker(&pk, &covers);
            })).ok(); }
            "playall" => { self.picker_close(); self.jobs.send(Box::new(move |sp: &mut Spotify| {
                match sp.play_context(&row.uri, None) { Ok(_) => say!("spotify: playing playlist {}", row.name), Err(e) => say!("spotify: {e}") }
            })).ok(); }
            "track" if self.draft.lock().is_some() => {          // building a playlist: add it instead of playing
                let n = { let mut d = self.draft.lock(); let d = d.as_mut().unwrap(); if !d.iter().any(|r| r.uri == row.uri) { d.push(row.clone()); } d.len() };
                if let Some(p) = self.picker.lock().as_mut() {
                    if let Some(r) = p.rows.get_mut(p.pick) { r.sub = format!("Added - {n} in your playlist"); }
                    if let Some(r) = p.library.iter_mut().find(|r| r.kind == "build") { r.name = format!("Save playlist ({n} songs)"); }
                }
                draw_picker(&pk, &covers);
            }
            "track" => { self.picker_close(); self.jobs.send(Box::new(move |sp: &mut Spotify| {
                let r = if row.ctx.is_empty() { sp.play_track(&row.uri) } else { sp.play_context(&row.ctx, Some(&row.uri)) };
                match r { Ok(_) => say!("spotify: playing {}", row.name), Err(e) => say!("spotify: {e}") }
            })).ok(); }
            _ => {}
        }
    }

    // ------------------------------------------------------------ Spotify search (keyboard types into the screen)
    fn search_start(&mut self) {
        if !self.input.grab_typing(true) {
            if let Some(p) = self.picker.lock().as_mut() { p.rows[p.pick].sub = "Needs typing permission (Setup)".into(); }
            draw_picker(&self.picker, &self.covers);
            return;
        }
        self.shift = false; self.ctrl = false; self.caps = false;
        self.search = Some(String::new());
        self.search_draw("Type, Enter = search, Esc = cancel");
    }

    fn search_draw(&mut self, hint: &str) {
        let q = self.search.clone().unwrap_or_default();
        if let Some(p) = self.picker.lock().as_mut() {
            let mut rows = vec![Row::new("searchbox", format!("> {q}_"), hint)];
            rows.extend(p.rows.iter().filter(|r| r.kind == "track").cloned());   // keep earlier results while typing
            if rows.len() == 1 { rows.push(Row::new("none", "", "")); }
            p.rows = rows;
            p.pick = 0;
        }
        draw_picker(&self.picker, &self.covers);
    }

    fn search_key(&mut self, code: u16, value: i32) {
        match code {
            KEY_LSHIFT | KEY_RSHIFT => { self.shift = value != 0; return; }
            KEY_LCTRL | KEY_RCTRL => { self.ctrl = value != 0; return; }
            _ => {}
        }
        if value == 0 { return; }
        if code == KEY_CAPS { self.caps = !self.caps; return; }
        let mut q = self.search.clone().unwrap_or_default();
        match code {
            KEY_ESC => {                                  // back to the library, keyboard back to the computer
                self.search = None;
                self.input.grab_typing(false);
                if let Some(p) = self.picker.lock().as_mut() { p.rows = p.library.clone(); p.pick = 1; }
                draw_picker(&self.picker, &self.covers);
                return;
            }
            KEY_ENTER | KEY_KPENTER => {
                if q.trim().is_empty() { return; }
                self.search = None;
                self.input.grab_typing(false);           // results are picked with the knob
                let (pk, covers) = (self.picker.clone(), self.covers.clone());
                if let Some(p) = pk.lock().as_mut() { p.rows = vec![Row::new("searchbox", format!("> {q}"), "Searching...")]; p.pick = 0; }
                draw_picker(&pk, &covers);
                self.jobs.send(Box::new(move |sp: &mut Spotify| {
                    let found = match sp.search(&q) { Ok(v) => v, Err(e) => { say!("spotify search: {e}"); Vec::new() } };
                    say!("spotify search: {} results for {q:?}", found.len());
                    let mut rows = vec![Row { image: Some("nd104:back".into()), ..Row::new("back", "Your Library", "Back to playlists") },
                                        Row { image: Some("nd104:search".into()), ..Row::new("search", format!("{q}"), if found.is_empty() { "Nothing found - press to search again".to_string() } else { format!("{} songs - press to search again", found.len()) }) }];
                    rows.extend(found.into_iter().map(|t| Row { kind: "track", name: t.name, sub: t.artists, image: t.image, uri: t.uri, ctx: String::new() }));
                    if let Some(p) = pk.lock().as_mut() { p.rows = rows; p.pick = if p.rows.len() > 2 { 2 } else { 1 }; }
                    draw_picker(&pk, &covers);
                })).ok();
                return;
            }
            KEY_BACKSPACE => { if self.ctrl { q = q.trim_end().rsplit_once(' ').map(|x| x.0.to_string()).unwrap_or_default(); } else { q.pop(); } }
            _ => {
                let Some((lo, hi)) = keymap(code) else { return };
                if self.ctrl || q.chars().count() >= 30 { return; }
                q.push(if self.shift ^ (self.caps && lo.is_ascii_alphabetic()) { hi } else { lo });
            }
        }
        self.search = Some(q);
        self.search_draw("Type, Enter = search, Esc = cancel");
    }

    // ------------------------------------------------------------ Pomodoro
    fn pomodoro_key(&mut self, code: u16, value: i32) {
        let Ok(kb) = Device::keyboard() else { return };
        if KNOB_PRESS.contains(&code) && value == 1 { let _ = p::pomodoro(&kb, 0, &[]); self.pomodoro_scene(); return; }
        if code == KEY_VOLUMEUP || code == KEY_VOLUMEDOWN {
            if p::pomodoro_status(&kb).ok().flatten().is_none_or(|s| s.running) { return; }
            let presets = pomodoro_presets();
            self.pm_pick = (self.pm_pick + if code == KEY_VOLUMEUP { 1 } else { presets.len() - 1 }) % presets.len();
            let (name, f, s, l) = &presets[self.pm_pick];
            let _ = p::pomodoro(&kb, 1, &[]);
            let _ = p::pomodoro(&kb, 3, &[*f, *s, *l]);
            // the name: 22 characters over the screen's own USB link, 17 over the keyboard's (wireless, or no screen
            // cable): "LONG FOCUS 90 / 20" is 18, so that link gets "LONG FOCUS 90/20" (it used to crash the knob thread)
            if p::pomodoro(&kb, 4, &nd104_core::frames::ascii_fold(name, 22)).is_err() {
                let _ = p::pomodoro(&kb, 4, &nd104_core::frames::ascii_fold(&name.replace(" / ", "/"), nd104_core::frames::KB_MAX_PAYLOAD - 2));
            }
            self.pomodoro_scene();
        }
    }

    /// The Pomodoro page as a scene (firmware with page scenes): ring, countdown, rounds. Every second while shown.
    fn pomodoro_scene(&mut self) {
        self.pm_scene_at = Instant::now();
        let Ok(kb) = Device::keyboard() else { return };
        if self.page_bits_at.elapsed() > Duration::from_secs(30) {
            self.page_bits_at = Instant::now();
            self.page_bits = p::query(&kb, 8).ok().flatten().filter(|v| *v < 0xF0).unwrap_or(0);
        }
        if self.page_bits & 4 == 0 { return; }
        if self.page_bits & 16 != 0 { return; }          // the screen draws (and runs) Pomodoro itself: nothing to send
        let Some(st) = p::pomodoro_status(&kb).ok().flatten() else { return };
        let q = |a: u8, b: u8| -> Option<u32> { Some((p::query(&kb, a).ok().flatten()? as u32) << 7 | p::query(&kb, b).ok().flatten()? as u32) };
        let (Some(left), Some(len)) = (q(9, 10), q(11, 12)) else { return };
        let sc = crate::pagescenes::pomodoro(st.phase, st.running, st.done, left, len, &pomodoro_presets(), self.pm_pick);
        *self.scene_out.lock() = Some((crate::pagescenes::POMODORO, sc));
    }

    /// Wi-Fi page: while a speed test runs, redraw a few times a second (the engine redraws every 5 s otherwise).
    fn wifi_tick(&mut self) {
        if self.page_bits_at.elapsed() > Duration::from_secs(30) {
            self.page_bits_at = Instant::now();
            self.page_bits = Device::keyboard().ok().and_then(|kb| p::query(&kb, 8).ok().flatten()).filter(|v| *v < 0xF0).unwrap_or(0);
        }
        let running = crate::speedtest::state().running;
        if (running && self.wifi_scene_at.elapsed() >= Duration::from_millis(400)) || (self.wifi_was_running && !running) { self.wifi_scene(); }
        self.wifi_was_running = running;
    }

    /// Storage page (firmware with page scenes): the list or a drive's own screen, sent when something changed.
    fn storage_tick(&mut self) {
        if self.page_bits_at.elapsed() > Duration::from_secs(30) {
            self.page_bits_at = Instant::now();
            self.page_bits = Device::keyboard().ok().and_then(|kb| p::query(&kb, 8).ok().flatten()).filter(|v| *v < 0xF0).unwrap_or(0);
        }
        if self.page_bits & 1 == 0 { return; }
        if let Some(sc) = self.storage.scene() { *self.scene_out.lock() = Some((crate::pagescenes::STORAGE, sc)); }
    }

    fn wifi_scene(&mut self) {
        self.wifi_scene_at = Instant::now();
        if self.page_bits_now() & 4 == 0 { return; }
        if let Some((f, n)) = crate::speedtest::wifi() {
            *self.scene_out.lock() = Some((crate::pagescenes::WIFI, crate::pagescenes::wifi(&f, n[0], n.get(1) == Some(&1), &crate::speedtest::state())));
        }
    }

    fn pomodoro_watch(&mut self) {
        if !Config::load().bool("firmware", "pomodoro", true) { return; }
        let Some(st) = Device::keyboard().ok().and_then(|kb| p::pomodoro_status(&kb).ok().flatten()) else { return };
        if let Some(last) = self.pm_last {
            if st.running && last.phase != 0 && st.phase != last.phase {
                let brk = st.phase >= 2;
                say!("pomodoro: {}", if brk { "break time" } else { "focus time" });
                std::thread::spawn(move || { let _ = p::keyboard_flash(if brk { 85 } else { 0 }, 6, Duration::from_millis(250)); });
            }
        }
        self.pm_last = Some(st);
    }

    // ------------------------------------------------------------ Notes + typing mode
    fn notes_reload(&mut self) {
        let m = store::mtime(&nd104_core::paths::notes_file());
        if m != self.notes_mtime && !self.shared.lock().typing {
            self.notes = store::notes_load();
            self.notes_mtime = m;
            self.ncur = self.ncur.min(self.notes.len().saturating_sub(1));
        }
    }

    fn notes_save(&mut self) {
        let _ = store::notes_save(&self.notes);
        self.notes_mtime = store::mtime(&nd104_core::paths::notes_file());
    }

    fn notes_draw(&mut self, note: &str) {
        self.notes_reload();
        let typing = self.shared.lock().typing;
        let items = &self.notes;
        self.ntop = if typing { self.ncur.saturating_sub(2).min(items.len().saturating_sub(6)) } else { self.ntop.min(items.len().saturating_sub(6)) };
        let (mut lines, mut done, mut used) = (Vec::new(), 0u8, 0u8);
        for (row, n) in items.iter().skip(self.ntop).take(6).enumerate() {
            let i = self.ntop + row;
            let mut t = n.text.clone();
            if typing && i == self.ncur { t.push('_'); let k = t.chars().count(); t = t.chars().skip(k.saturating_sub(store::NOTE_LEN - 6)).collect(); }
            lines.push(t);
            used |= 1 << row;
            done |= (n.done as u8) << row;
        }
        if items.is_empty() { lines.push("Nothing here yet".into()); }
        lines.resize(6, String::new());
        let left = items.iter().filter(|n| !n.done && !n.text.trim().is_empty()).count();   // not the empty line being typed
        lines.push(if !note.is_empty() { note.into() } else if typing { "TYPING - ESC TO FINISH".into() } else { "PRESS KNOB TO TYPE".into() });
        lines.push(if items.is_empty() { String::new() } else { format!("{left} to do") });
        let cur = if typing { (self.ncur - self.ntop) as u8 } else { 0xFF };
        self.text_page(1, &lines, &[cur, typing as u8, done, used]);
        // firmware that lets the PC draw Notes (query 8 bit 3): the same rows as a scene in the accent colour
        if self.page_bits_at.elapsed() > Duration::from_secs(30) {
            self.page_bits_at = Instant::now();
            self.page_bits = Device::keyboard().ok().and_then(|kb| p::query(&kb, 8).ok().flatten()).filter(|v| *v < 0xF0).unwrap_or(0);
        }
        if self.page_bits & 8 != 0 {
            let rows: Vec<(String, bool)> = self.notes.iter().skip(self.ntop).take(6).enumerate()
                .map(|(row, n)| { let mut t = n.text.clone(); if typing && self.ntop + row == self.ncur { t.push('_'); } (t, n.done) }).collect();
            let tag = if !note.is_empty() { note.to_string() } else if typing { "Typing  ·  Esc to finish".into() } else { "Press the knob to type".into() };
            let sc = crate::pagescenes::notes(&rows, typing.then_some(cur as usize), &tag, left, self.notes.is_empty());
            *self.scene_out.lock() = Some((crate::pagescenes::NOTES, sc));
        }
    }

    fn typing_start(&mut self) {
        if self.shared.lock().typing { return; }
        if !self.input.grab_typing(true) {
            let msg = self.input.problem().unwrap_or_default();
            say!("notes: cannot hold the keyboard: {msg}");
            self.notes_draw("NEEDS PERMISSION - SEE APP");
            return;
        }
        self.shared.lock().typing = true;
        self.shift = false; self.ctrl = false; self.type_last = Instant::now();
        if self.notes.last().is_none_or(|n| !n.text.is_empty()) { self.notes.push(store::Note::default()); }
        self.ncur = self.notes.len() - 1;
        say!("notes: typing mode on (keyboard goes to the screen)");
        self.notes_draw("");
    }

    fn typing_stop(&mut self) {
        self.input.grab_typing(false);
        if self.shared.lock().typing {
            self.shared.lock().typing = false;
            self.notes.retain(|n| !n.text.trim().is_empty());
            self.ncur = self.ncur.min(self.notes.len().saturating_sub(1));
            self.notes_save();
            say!("notes: typing mode off, saved");
            self.notes_draw("");
        }
    }

    fn type_key(&mut self, code: u16, value: i32) {
        match code {
            KEY_LSHIFT | KEY_RSHIFT => { self.shift = value != 0; return; }
            KEY_LCTRL | KEY_RCTRL => { self.ctrl = value != 0; return; }
            _ => {}
        }
        if value == 0 { return; }
        self.type_last = Instant::now();
        if code == KEY_CAPS { self.caps = !self.caps; return; }
        if code == KEY_ESC { self.typing_stop(); return; }
        if self.notes.is_empty() { self.notes.push(store::Note::default()); self.ncur = 0; }
        let line = self.notes[self.ncur].text.clone();
        match code {
            KEY_ENTER | KEY_KPENTER => if self.notes.len() < store::NOTES_MAX { self.notes.insert(self.ncur + 1, store::Note::default()); self.ncur += 1; },
            KEY_TAB => if !line.trim().is_empty() { self.notes[self.ncur].done = !self.notes[self.ncur].done; },
            KEY_BACKSPACE => {
                if self.ctrl { self.notes[self.ncur].text = line.trim_end().rsplit_once(' ').map(|x| x.0.to_string()).unwrap_or_default(); }
                else if !line.is_empty() { self.notes[self.ncur].text.pop(); }
                else if self.notes.len() > 1 { self.notes.remove(self.ncur); self.ncur = self.ncur.saturating_sub(1); }
            }
            KEY_DELETE => { self.notes.remove(self.ncur); if self.notes.is_empty() { self.notes.push(store::Note::default()); } self.ncur = self.ncur.min(self.notes.len() - 1); }
            KEY_UP => self.ncur = self.ncur.saturating_sub(1),
            KEY_DOWN => self.ncur = (self.ncur + 1).min(self.notes.len() - 1),
            _ => {
                let Some((lo, hi)) = keymap(code) else { return };
                if self.ctrl || line.chars().count() >= store::NOTE_LEN { return; }
                let up = self.shift ^ (self.caps && lo.is_ascii_alphabetic());
                self.notes[self.ncur].text.push(if up { hi } else { lo });
            }
        }
        self.notes_draw("");
    }

    fn notes_knob(&mut self, code: u16, value: i32) {
        let typing = self.shared.lock().typing;
        if KNOB_PRESS.contains(&code) && value == 1 {
            if typing { self.type_key(KEY_TAB, 1) } else { self.typing_start() }
        } else if code == KEY_VOLUMEUP || code == KEY_VOLUMEDOWN {
            if typing { self.type_key(if code == KEY_VOLUMEUP { KEY_DOWN } else { KEY_UP }, 1) }
            else { self.ntop = (self.ntop as i64 + if code == KEY_VOLUMEUP { 1 } else { -1 }).max(0) as usize; self.notes_draw(""); }
        }
    }

    // ------------------------------------------------------------ Pet + games
    fn pet_draw(&mut self) {
        self.last_pet_draw = Instant::now();
        { let p = self.pet.lock(); ui_log("pet", &p.items(), p.sel); }
        let (f, n, slot6, item) = { let mut p = self.pet.lock(); let (f, n) = p.view(); (f, n, p.slot6_mood(), p.item_shown()) };
        // the "sad" slot also shows sick / naughty, the item slot shows food, toys, medicine, hearts or the mess
        let ready = self.shared.lock().pet_stage_sent.is_some();
        if ready && (slot6 != self.pet_slot6 || item != self.pet_item) {
            self.pet_slot6 = slot6;
            self.pet_item = item.clone();
            let (sp, st, col) = { let p = self.pet.lock(); (p.s.species.clone(), p.stage().to_string(), p.s.color.clone()) };
            std::thread::spawn(move || {
                let Ok(scr) = Device::screen_or_keyboard() else { return };
                let _ = p::pet_sprite(&scr, 6, &nd104_core::sprites::cutout(nd104_core::sprites::frame(&sp, &st, slot6, &col)));
                if let Some(i) = item { let _ = p::pet_sprite(&scr, 7, &nd104_core::sprites::cutout(nd104_core::sprites::item(&i))); }
            });
        }
        self.text_page(3, &f, &n);
        if self.page_bits_now() & 1 != 0 {               // the room, drawn as a scene (frames alternate twice a second)
            self.pet_tick = self.pet_tick.wrapping_add(1);
            let room = self.pet.lock().room();
            *self.scene_out.lock() = Some((crate::pagescenes::PET, crate::pagescenes::pet_room(&f, &n, self.pet_tick, &room)));
        }
    }

    // ------------------------------------------------------------ fish tank
    fn tank_key(&mut self, code: u16, value: i32) {
        if code == KEY_VOLUMEUP || code == KEY_VOLUMEDOWN { self.tank.lock().turn(if code == KEY_VOLUMEUP { 1 } else { -1 }); }
        else if code == KEY_CALC && value == 1 { self.tank.lock().back(); }                    // the Calc key: back one step
        else if KNOB_PRESS.contains(&code) && value == 1 { self.tank.lock().press(); }
        else { return; }
        self.tank_draw();
    }

    fn tank_tick(&mut self) {
        let keys = crate::apps::KEYSTROKES.load(std::sync::atomic::Ordering::Relaxed);
        self.tank.lock().update(keys);
        self.tank_draw();
    }

    /// Text and menu on the keyboard link; pictures, fish, decorations, finds and food on the screen link (in the background).
    /// Picture slots: 16-27 fish species, 28-41 decorations, 42-45 finds, 46 coin icon, 47 food icon.
    fn tank_draw(&mut self) {
        use nd104_core::{tank, tank_art};
        self.last_tank = Instant::now();
        { let t = self.tank.lock(); ui_log("tank", &t.items(), t.sel); }
        let (f, n, fish, decor, finds, food, fish_changed, decor_changed) = {
            let mut t = self.tank.lock();
            let (f, n) = t.view();
            let fish: Vec<(String, u8, u8)> = t.s.fish.iter().filter_map(|x| t.sp(&x.species).map(|s| (tank::Tank::picture(x), s.speed, s.depth))).collect();
            let decor = t.layout();
            let finds: Vec<(String, u8)> = t.s.finds.iter().filter_map(|x| tank::FIND_PICTURES.iter().find(|p| p.0 == x.kind).map(|p| (p.1.to_string(), x.x))).collect();
            let food = std::mem::take(&mut t.food_drop);
            let (fc, dc) = (std::mem::take(&mut t.changed_fish), std::mem::take(&mut t.changed_decor));
            (f, n, fish, decor, finds, food, fc, dc)
        };
        self.text_page(7, &f, &n);
        // which picture goes in which slot
        let mut plan: Vec<(u8, String)> = vec![(46, "coin1".into()), (47, "flakes".into())];
        for (i, p) in tank::FIND_PICTURES.iter().enumerate() { plan.push((42 + i as u8, p.1.to_string())); }
        let mut fish_slot: HashMap<String, u8> = HashMap::new();
        for (k, _, _) in &fish { let n = fish_slot.len() as u8; if n < 12 { fish_slot.entry(k.clone()).or_insert(16 + n); } }
        let mut decor_slot: HashMap<String, u8> = HashMap::new();
        for (k, _) in &decor { let n = decor_slot.len() as u8; if n < 14 { decor_slot.entry(k.clone()).or_insert(28 + n); } }
        plan.extend(fish_slot.iter().map(|(k, s)| (*s, k.clone())));
        plan.extend(decor_slot.iter().map(|(k, s)| (*s, k.clone())));
        let missing: Vec<(u8, String)> = { let up = self.tank_art.lock(); plan.into_iter().filter(|(s, k)| up.get(s) != Some(k)).collect() };
        let fish_msg: Vec<(u8, u8, u8)> = fish.iter().filter_map(|(k, sp, d)| fish_slot.get(k).map(|s| (*s, *sp, *d))).collect();
        let decor_msg: Vec<(u8, u8)> = decor.iter().filter_map(|(k, x)| decor_slot.get(k).map(|s| (*s, *x))).collect();
        let finds_msg: Vec<(u8, u8)> = finds.iter().filter_map(|(p, x)| tank::FIND_PICTURES.iter().position(|q| q.1 == p).map(|i| (42 + i as u8, *x))).collect();
        let finds_key = format!("{finds_msg:?}");
        let finds_changed = finds_key != self.tank_finds_sent;
        if missing.is_empty() && !(fish_changed || decor_changed || finds_changed || food > 0) { return; }
        // one upload at a time (this runs every 2 s; a slow link used to get a second one started on top)
        if TANK_UPLOADING.swap(true, std::sync::atomic::Ordering::AcqRel) { return; }
        self.tank_finds_sent = finds_key;
        let uploaded = self.tank_art.clone();
        std::thread::spawn(move || {
            struct Done;
            impl Drop for Done { fn drop(&mut self) { TANK_UPLOADING.store(false, std::sync::atomic::Ordering::Release); } }
            let _done = Done;
            let Ok(scr) = Device::screen_or_keyboard() else { return };
            for (slot, name) in &missing {
                match p::picture_k(&scr, *slot, &tank_art::picture(name), 1) {
                    Ok(true) => { uploaded.lock().insert(*slot, name.clone()); }
                    r => { say!("tank: picture {name} not accepted ({r:?})"); return; }
                }
            }
            if !missing.is_empty() { say!("tank: {} pictures on the screen", missing.len()); }
            let _ = p::tank_fish(&scr, &fish_msg);
            let _ = p::tank_things(&scr, true, &decor_msg);
            let _ = p::tank_bubbler(&scr, 0);
            let _ = p::tank_things(&scr, false, &finds_msg);
            if food > 0 { let _ = p::tank_food(&scr, food as u8); }
        });
    }

    fn pet_key(&mut self, code: u16, value: i32) {
        if let Some(g) = &self.game { g.knob(code, value); return; }
        if code == KEY_VOLUMEUP || code == KEY_VOLUMEDOWN {
            self.pet.lock().turn(if code == KEY_VOLUMEUP { 1 } else { -1 });
        } else if KNOB_PRESS.contains(&code) && value == 1 {
            let r = self.pet.lock().press();
            if let nd104_core::pet::Press::Game(i) = r {
                let kind = [GameKind::QuickKeys, GameKind::Echo, GameKind::Blocks, GameKind::Rps, GameKind::Arrows, GameKind::SafeCrack][i.min(5)];
                return self.game_start(kind);
            }
        } else { return; }
        self.pet_draw();
    }

    fn game_start(&mut self, kind: GameKind) {
        if kind.needs_keyboard() && !self.input.grab_typing(true) {
            self.pet.lock().note = Some(("Needs typing permission".into(), now_s() + 4.0));
            return self.pet_draw();
        }
        self.game = Some(Game::start(kind, self.pet.clone()));
    }

    fn game_over(&mut self) {
        if let Some(g) = self.game.take() { if g.kind.needs_keyboard() { self.input.grab_typing(false); } }
        self.pet_draw();
    }

    // ------------------------------------------------------------ Apps page
    fn apps_draw(&mut self) {
        self.last_apps_draw = Instant::now();
        // screens drawn as scenes don't need the old text version (or its pictures): sending those on every
        // turn only queued up behind other traffic and made the knob feel slow
        if self.scene_ok.load(std::sync::atomic::Ordering::Relaxed) && self.apps.has_scene() {
            // the screen still needs the app's state once per app (e.g. "visualizer off"), just not on every frame
            if self.apps_text_app != Some(self.apps.cur) {
                self.apps_text_app = Some(self.apps.cur);
                let v = self.apps.view();
                self.text_page(5, &v.fields, &v.nums);
            }
            self.scene_push();
            return;
        }
        self.apps_text_app = None;
        let v = self.apps.view();
        if let Some((key, img)) = v.picture {
            if key != self.apps_pic {
                self.apps_pic = key;
                if let Ok(scr) = Device::screen_or_keyboard() { let _ = p::pet_sprite(&scr, 8, &nd104_core::sprites::themed(img)); }
            }
        }
        self.text_page(5, &v.fields, &v.nums);
        self.scene_push();
    }

    // ------------------------------------------------------------ Radar page
    /// Tell the fetcher what to get: the view (your town until you move), maps sized for the link.
    fn radar_want(&mut self) {
        use crate::radar::{View, Want, ZHOME};
        let cfg = Config::load();
        let at = cfg.get("weather", "lat").and_then(|v| v.as_float()).zip(cfg.get("weather", "lon").and_then(|v| v.as_float()));
        let z = (cfg.int("radar", "zoom", ZHOME as i64) as u8).clamp(crate::radar::ZMIN, crate::radar::ZMAX);   // Studio: Radar → Starts at
        let home = at.map(|(lat, lon)| View::at(lat, lon, z));
        self.rd.place = cfg.str("weather", "name", "");
        if home != self.rd.home { self.rd.home = home; self.rd.view = home; }   // a new town or starting zoom in Studio
        let Some(view) = self.rd.view else {
            *self.rd.data.lock() = Some(crate::radar::Radar { error: "Set your town in Studio (Setup)".into(), place: self.rd.place.clone(), ..Default::default() });
            return;
        };
        if self.rd.fast_at.is_none_or(|t| t.elapsed() > Duration::from_secs(10)) {
            self.rd.fast_at = Some(Instant::now());
            let fast = Device::screen().is_ok();
            if fast != self.rd.fast { say!("radar: {} link", if fast { "fast (screen USB)" } else { "slow (keyboard)" }); }
            self.rd.fast = fast;
        }
        // the cable: 160x86 shown twice as big (~4 s to send); the keyboard's link is ~4x slower: 80x43 shown 4x
        let (map_w, map_h) = if self.rd.fast { (160, 86) } else { (80, 43) };
        let w = Want { view, home: self.rd.home, place: self.rd.place.clone(), map_w, map_h, style: cfg.str("radar", "map", "night") };
        { let mut g = self.rd.want.lock(); if g.as_ref() != Some(&w) { *g = Some(w); } }
        if !self.rd.started {
            self.rd.started = true;
            crate::radar::start(self.rd.want.clone(), self.rd.data.clone(), self.rd.wake.clone());
        }
    }

    fn radar_enter(&mut self) {
        // away for a while: back to your town
        if self.rd.seen.elapsed() > Duration::from_secs(15 * 60) { self.rd.view = self.rd.home; self.rd.mode = crate::radar::Mode::UpDown; }
        self.rd.t = None;
        self.rd.play = self.rd.mode != crate::radar::Mode::Time;
        self.rd.step = Instant::now();
        self.rd.held = None;
        self.radar_want();
        self.radar_push();
    }

    /// Radar page: the data follows the view, the map picture follows the data, and the frames play.
    fn radar_tick(&mut self) {
        use std::sync::atomic::Ordering::Relaxed;
        self.rd.seen = Instant::now();
        self.radar_want();
        if self.rd.held.is_some_and(|t| t.elapsed() > Duration::from_secs(10)) { self.rd.held = None; self.radar_push(); }   // a release that never came
        if self.rd.keys && self.rd.keys_at.elapsed() > Duration::from_secs(60) {        // a minute without arrows: the keyboard goes back
            self.rd.mode = crate::radar::Mode::UpDown;
            self.radar_keys(false);
            self.radar_push();
        }
        if self.rd.hint.as_ref().is_some_and(|(t, _)| t.elapsed() >= Duration::from_secs(4) && t.elapsed() < Duration::from_millis(4300)) { self.radar_push(); }
        let sending = self.rd.map_sending.load(Relaxed);
        if self.rd.wake.swap(false, Relaxed) && !sending { self.radar_push(); }
        self.radar_map_upload();
        if self.rd.play && self.rd.mode != crate::radar::Mode::Time && !sending {
            let times = self.rd.times();
            let n = times.len();
            let newest = self.rd.index(&times).is_some_and(|i| i + 1 >= n);
            let (each, rest) = if self.rd.fast { (700, 2500) } else { (2000, 4000) };   // pause on the newest frame
            if n > 1 && self.rd.step.elapsed() >= Duration::from_millis(if newest { rest } else { each }) {
                self.rd.step = Instant::now();
                let i = self.rd.index(&times).unwrap_or(0);
                self.rd.t = if newest { Some(times[0]) } else if i + 2 >= n { None } else { Some(times[i + 1]) };
                self.radar_push();
            }
        }
    }

    /// The map picture (slot 9) goes to the screen in the background whenever the data has a new one.
    fn radar_map_upload(&mut self) {
        use std::sync::atomic::Ordering::Relaxed;
        if self.rd.map_sending.load(Relaxed) { return; }
        let (view, map) = { let g = self.rd.data.lock(); match g.as_ref() { Some(r) => (r.map_view, r.map.clone()), None => return } };
        let (Some(view), Some(m)) = (view, map) else { return };
        if *self.rd.map_on.lock() == Some(view) { return; }
        let k = (320 / m.width()).clamp(1, 4);
        self.rd.map_sending.store(true, Relaxed);
        let (on, sending, wake) = (self.rd.map_on.clone(), self.rd.map_sending.clone(), self.rd.wake.clone());
        let log_fail = self.rd.map_fail_logged < 3;
        if log_fail { self.rd.map_fail_logged += 1; }
        std::thread::spawn(move || {
            let t = Instant::now();
            *on.lock() = None;                                   // the slot is being overwritten
            match Device::screen_or_keyboard().map(|scr| p::picture_k(&scr, 9, &m, k)) {
                Ok(Ok(true)) => { *on.lock() = Some(view); say!("radar: map sent in {} ms ({}x{})", t.elapsed().as_millis(), m.width(), m.height()); }
                r => if log_fail { say!("radar: map not accepted ({:?}, {}x{})", r.map(|x| x.map_err(|e| e.to_string())).map_err(|e| e.to_string()), m.width(), m.height()); },
            }
            sending.store(false, Relaxed);
            wake.store(true, Relaxed);
        });
    }

    /// Knob on the radar page. Turn: move up/down (left/right, time). Click: next of those. Hold + turn: zoom.
    /// Hold without turning (0.7 s): back to your town.
    fn radar_key(&mut self, code: u16, value: i32) {
        use crate::radar::Mode;
        if KNOB_PRESS.contains(&code) {
            match value {
                1 => { if self.rd.held.is_none() { self.rd.held = Some(Instant::now()); self.rd.held_turned = false; self.radar_push(); } }
                0 => if let Some(t) = self.rd.held.take() {
                    if !self.rd.held_turned {
                        if t.elapsed() >= Duration::from_millis(700) {
                            self.rd.view = self.rd.home; self.rd.mode = Mode::UpDown; self.rd.t = None; self.rd.play = true;
                            self.radar_keys(false);
                        } else {
                            self.rd.mode = self.rd.mode.next();
                            self.radar_keys(self.rd.mode == Mode::Keys);
                            if self.rd.mode == Mode::Time { self.rd.play = false; let times = self.rd.times(); self.rd.t = self.rd.index(&times).map(|i| times[i]); }
                            else { self.rd.play = true; self.rd.step = Instant::now(); }
                        }
                    }
                    self.radar_want();
                    self.radar_push();
                },
                _ => {}
            }
            return;
        }
        let turn = code_turn(code);
        if turn == 0 || value == 0 { return; }
        let Some(mut view) = self.rd.view else { return };
        if self.rd.held.is_some() {
            view.zoom(turn);
            self.rd.held_turned = true;
        } else {
            match self.rd.mode {
                Mode::UpDown => view.pan(0, -turn * 56),
                Mode::Keys => { view.zoom(turn); self.rd.keys_at = Instant::now(); }   // the arrows move, the knob zooms
                Mode::Time => {
                    let times = self.rd.times();
                    if let Some(i) = self.rd.index(&times) {
                        let j = (i as i32 + turn).clamp(0, times.len() as i32 - 1) as usize;
                        self.rd.t = if j + 1 == times.len() { None } else { Some(times[j]) };
                    }
                }
            }
        }
        self.rd.view = Some(view);
        self.radar_want();
        self.radar_push();
    }

    /// Hold (or give back) the typing keys for the map.
    fn radar_keys(&mut self, on: bool) {
        if on == self.rd.keys { return; }
        if on {
            if self.input.grab_typing(true) {
                self.rd.keys = true;
                self.rd.keys_at = Instant::now();
                self.rd.hint = Some((Instant::now(), "Arrows move   Knob zooms   Esc done".into()));
                say!("radar: arrow keys move the map");
            } else {
                self.rd.hint = Some((Instant::now(), "Keys need permission (Studio > Setup)".into()));
                self.rd.mode = crate::radar::Mode::UpDown;
            }
        } else {
            self.input.grab_typing(false);
            self.rd.keys = false;
            say!("radar: keyboard back to the computer");
        }
    }

    /// A typing key while the map holds them: arrows move, + / - zoom, Home goes home, Esc gives the keyboard back.
    fn radar_arrow(&mut self, code: u16, value: i32) {
        const KEY_MINUS: u16 = 12; const KEY_EQUAL: u16 = 13; const KEY_KPMINUS: u16 = 74; const KEY_KPPLUS: u16 = 78; const KEY_HOME: u16 = 102;
        if value == 0 { return; }                                          // presses and held-down repeats
        self.rd.keys_at = Instant::now();
        let Some(mut view) = self.rd.view else { return };
        match code {
            KEY_UP => view.pan(0, -56), KEY_DOWN => view.pan(0, 56), KEY_LEFT => view.pan(-80, 0), KEY_RIGHT => view.pan(80, 0),
            KEY_EQUAL | KEY_KPPLUS => if value == 1 { view.zoom(1) },
            KEY_MINUS | KEY_KPMINUS => if value == 1 { view.zoom(-1) },
            KEY_HOME => if let Some(h) = self.rd.home { view = h },
            KEY_ESC => if value == 1 {
                self.rd.mode = crate::radar::Mode::UpDown;
                self.radar_keys(false);
                self.radar_push();
                return;
            },
            _ => return,
        }
        self.rd.hint = None;
        self.rd.view = Some(view);
        self.radar_want();
        self.radar_push();
    }

    // ------------------------------------------------------------ Clock page styles
    /// The saved style to the screen (after a start or a screen restart).
    fn clock_send(&mut self) {
        let c = Config::load();
        let look = clock_look(&c);
        let name = c.str("clock", "style", "");
        let n = match CLOCK_STYLES.iter().position(|s| *s == name) {
            Some(n) if (self.clk.mask >> n) & 1 != 0 => n as u8,
            _ => Device::keyboard().ok().and_then(|kb| p::query(&kb, 0x42).ok().flatten()).filter(|v| *v < 8).unwrap_or(0),   // keep the style it has
        };
        if let Ok(kb) = Device::keyboard() {
            if kb.np(&[30, n, look[0], look[1], look[2], south() | look[3] << 1]).ok().flatten() == Some(0xFE) {
                self.clk.sent = true; self.clk.look = look;
                say!("clock: style {}, layout {}, {} side, {} icon", CLOCK_STYLES[n as usize], CLOCK_LAYOUTS[look[0] as usize], CLOCK_SIDES[look[1] as usize], OS_ICONS[look[2] as usize]);
            }
        }
    }

    /// Settings on the screen: the screen keeps its own choices (flash). A change made in Studio (config differs from
    /// the last agreed values) is sent to the screen; a change made on the screen is copied into the config.
    fn clock_sync(&mut self) {
        let Ok(kb) = Device::keyboard() else { return };
        let q = |w: u8| p::query(&kb, w).ok().flatten().filter(|v| *v < 0x80);
        let (Some(ds), Some(dl)) = (q(0x42), q(0x4B)) else { return };
        let dev = (ds, [dl & 3, (dl >> 2) & 1, (dl >> 3) & 3, (dl >> 5) & 1]);
        let c = Config::load();
        let name = c.str("clock", "style", "");
        let cs = CLOCK_STYLES.iter().position(|x| *x == name).map(|i| i as u8).unwrap_or(dev.0);
        let cfg = (cs, clock_look(&c));
        match self.clk.synced {
            Some(last) if cfg != last && cfg != dev => {           // changed in Studio: the screen takes it (and saves it)
                if kb.np(&[30, cfg.0, cfg.1[0], cfg.1[1], cfg.1[2], south() | cfg.1[3] << 1]).ok().flatten() == Some(0xFE) {
                    self.clk.synced = Some(cfg);
                    say!("clock: Studio's choice sent to the screen ({})", CLOCK_STYLES[cfg.0 as usize]);
                }
            }
            _ if cfg != dev => {                                   // chosen on the screen (or first contact): Studio follows
                let mut c = Config::load();
                if (dev.0 as usize) < CLOCK_STYLES.len() { c.set("clock", "style", CLOCK_STYLES[dev.0 as usize]); }
                c.set("clock", "layout", CLOCK_LAYOUTS[dev.1[0].min(2) as usize]);
                c.set("clock", "side", CLOCK_SIDES[dev.1[1].min(1) as usize]);
                c.set("clock", "os_icon", OS_ICONS[dev.1[2].min(2) as usize]);
                c.set("clock", "still", dev.1[3] == 1);
                if c.get("firmware", "order").is_some() { let _ = c.save(); }   // only a complete file
                self.clk.synced = Some(dev);
                say!("clock: the screen's own choice kept ({})", CLOCK_STYLES.get(dev.0 as usize).unwrap_or(&"?"));
            }
            _ => self.clk.synced = Some(cfg),
        }
        self.clk.sent = true; self.clk.look = self.clk.synced.map(|x| x.1).unwrap_or(self.clk.look);
    }

    /// Step through the styles built in (d = +1 / -1), show it and remember it.
    fn clock_step(&mut self, d: i32) {
        let Ok(kb) = Device::keyboard() else { return };
        // where we are: the saved style (asking the screen fails now and then when steps come quickly, and a failed
        // answer used to count as Classic, so fast turns jumped back to the start)
        let saved = Config::load().str("clock", "style", "");
        let cur = match CLOCK_STYLES.iter().position(|x| *x == saved) {
            Some(i) => i as i32,
            None => p::query(&kb, 0x42).ok().flatten().filter(|v| (*v as usize) < CLOCK_STYLES.len()).unwrap_or(0) as i32,
        };
        let n = CLOCK_STYLES.len() as i32;
        let mut s = cur;
        for _ in 0..n { s = (s + d).rem_euclid(n); if (self.clk.mask >> s) & 1 != 0 { break; } }
        let look = clock_look(&Config::load());
        let sent = (0..3).any(|k| { if k > 0 { std::thread::sleep(Duration::from_millis(40)); } kb.np(&[30, s as u8, look[0], look[1], look[2], south() | look[3] << 1]).ok().flatten() == Some(0xFE) });
        if sent {
            let mut c = Config::load();
            c.set("clock", "style", CLOCK_STYLES[s as usize]);
            let _ = c.save();
            say!("clock: style {}", CLOCK_STYLES[s as usize]);
        }
    }

    fn radar_push(&mut self) {
        *self.scene_out.lock() = Some((0x80 | 13, self.rd.scene()));
    }

    /// The app screen as a drawn scene (when the firmware has scenes); unchanged frames aren't resent.
    fn scene_push(&mut self) {
        if !self.scene_ok.load(std::sync::atomic::Ordering::Relaxed) { return; }
        // the screen runs the dice (bit 5) and typing stats (bit 6) itself: their scenes would only be thrown away
        if (self.apps.cur == 5 && self.page_bits & 32 != 0) || (self.apps.cur == 3 && self.page_bits & 64 != 0) { return; }
        let Some(sc) = self.apps.scene() else { return };
        if sc.bytes == self.scene_last && self.scene_at.elapsed() < Duration::from_secs(20) { return; }
        self.scene_last = sc.bytes.clone();
        self.scene_at = Instant::now();
        *self.scene_out.lock() = Some((self.apps.cur as u8, sc));
    }

    /// Which app screen is up (query 6). On a change the screen cleared its texts: resend everything.
    fn apps_sync(&mut self, force: bool) {
        let idx = Device::keyboard().ok().and_then(|kb| p::query(&kb, 6).ok().flatten()).filter(|v| *v < 8);
        if let Some(i) = idx {
            if force || self.apps.app() != crate::apps::App::from_index(i as usize) {
                self.apps.set_app(i as usize);
                self.tx_cache.retain(|k, _| k.0 != 5);
                self.apps_pic.clear(); self.apps_text_app = None;
                self.scene_last.clear();
                self.apps_draw();
            }
        }
    }

    fn apps_tick(&mut self) {
        if !self.apps.animating() && self.last_app_check.elapsed() >= Duration::from_millis(300) { self.last_app_check = Instant::now(); self.apps_sync(false); }
        if self.apps.animating() {
            if self.scene_at.elapsed() >= Duration::from_millis(60) { self.scene_push(); self.roll_frames += 1; }   // rolls and flips
        } else if self.roll_frames > 0 {
            say!("dice: animation sent {} frames", self.roll_frames);
            self.roll_frames = 0;
            self.scene_push();                                                                                   // the landed result
            self.land_resend = 2;                                                                                // and again shortly, in case it got lost
        } else if self.land_resend > 0 && self.scene_at.elapsed() >= Duration::from_millis(450) {
            self.land_resend -= 1;
            self.scene_last.clear();
            self.scene_push();
        }
        let viz = self.apps.focus && self.apps.app() == Some(crate::apps::App::Visualizer);
        if viz && self.last_viz.elapsed() >= Duration::from_millis(50) {
            self.last_viz = Instant::now();
            let playing = self.media.now().map(|t| t.playing).unwrap_or(false);
            let bars = self.audio.get_or_insert_with(crate::apps::Audio::start).bars(playing);
            let mut f = vec![23u8, self.apps.viz_effect];
            f.extend_from_slice(&bars);
            let _ = Device::keyboard().map(|kb| kb.np(&f));
        }
        if !viz && self.last_apps_draw.elapsed() >= Duration::from_secs(3) { self.apps_draw(); }   // live data: prices, notifications, WPM
    }

    // ------------------------------------------------------------ Settings page
    /// What this firmware can show (query 8: bit 0 drawn pages), asked again when it's older than 30 s.
    /// (Every page that draws scenes needs it: Settings used to show "Start the ND104 engine" right after an engine
    /// restart, because nothing had asked yet.)
    /// Hold the knob (the computer doesn't see it) on the screens that use it, unless in regular mode.
    fn hold_knob(&mut self, page: u8) {
        let enabled = Config::load().bool("nowplaying", "knob", true);
        let storage_knob = page == 0xE6 && self.page_bits_now() & 1 != 0 && Config::load().bool("storage", "knob", true);   // pick drives
        let regular = self.regular_mode();
        crate::platform::watch_combo(regular && !self.kb_switches_mode());   // original keyboard firmware: still notice Calc + knob
        let want_knob = enabled && !regular && (page == 0xE1 || self.mode_block || storage_knob
                                                || matches!(page, 0xE3 | 0xE4 | 0xE5 | 0xE7 | 0xE8 | 0xE9 | 0xEA | 0xEB | 0xEC | 0xED | 0xEE));
        if want_knob != self.input.knob_held() { self.input.grab_knob(want_knob); }
    }

    /// Regular mode: the knob is the computer's volume and Calc opens the calculator (Calc + knob press switches).
    fn regular_mode(&self) -> bool { if self.kb_switches_mode() { self.kb_route.1 == 2 } else { self.pc_volume } }

    /// Does the keyboard firmware switch the knob between screen and computer itself (Calc + knob)? The screen-link
    /// firmware does; the original doesn't (this computer does it then). Not known yet (no answer from the screen):
    /// what this program last installed decides.
    fn kb_switches_mode(&self) -> bool {
        match self.kb_route.0 {
            1 => true,
            2 => false,
            _ => nd104_core::kbfirmware::installed().is_some_and(|(w, _)| w != "official"),
        }
    }

    /// Pages the screen runs by itself (it takes the knob from the keyboard, not from this computer).
    fn screen_runs_page(&mut self, page: Option<u8>) -> bool {
        match page {
            Some(0xE8) => self.clk.on_screen == Some(true),                                   // Settings
            Some(0xEE) => true,                                                              // DVD
            Some(0xE3) => self.page_bits_now() & 16 != 0,                                     // Pomodoro
            Some(0xEA) => self.apps.app() == Some(crate::apps::App::Dice) && self.page_bits_now() & 32 != 0,
            _ => false,
        }
    }

    fn page_bits_now(&mut self) -> u8 {
        if self.page_bits_at.elapsed() > Duration::from_secs(30) || self.page_bits == 0 {
            self.page_bits_at = Instant::now();
            self.page_bits = Device::keyboard().ok().and_then(|kb| p::query(&kb, 8).ok().flatten()).filter(|v| *v < 0xF0).unwrap_or(0);
        }
        self.page_bits
    }

    fn settings_draw(&mut self) {
        let (f, n) = self.settings.view(self.mode_block);
        self.text_page(4, &f, &n);
        if self.page_bits_now() & 1 != 0 {
            self.pet_tick = self.pet_tick.wrapping_add(1);
            let (rows, row, edit, l) = self.settings.scene_view(self.mode_block);
            // the Clock style row: the screen draws the style live where the keyboard picture was (Classic: as text)
            let style = (matches!(self.settings.at().0, "style" | "layout" | "side" | "os") && self.clk.mask > 1).then(|| {   // any clock row
                let n = Config::load().str("clock", "style", "classic");
                CLOCK_STYLES.iter().position(|x| *x == n).unwrap_or(0) as u8
            });
            if style != self.clk.preview {
                if let Ok(kb) = Device::keyboard() { if kb.np(&[32, style.unwrap_or(0xFF)]).ok().flatten() == Some(0xFE) { self.clk.preview = style; } }
            }
            let classic = (style == Some(0)).then(|| chrono::Local::now().format(if Config::load().str("firmware", "clock", "12") == "24" { "%H:%M" } else { "%-I:%M %P" }).to_string());
            let preview = style.map(|_| classic.as_deref().unwrap_or(""));
            *self.scene_out.lock() = Some((crate::pagescenes::SETTINGS, crate::pagescenes::settings(&rows, row, edit, l.effect, l.hue, l.sat, l.bright, self.pet_tick, preview)));
        }
    }
}

/// Knob presses and turns this computer got itself, waiting for the screen's copy of the same one (see `screen_knob`).
#[derive(Default)]
struct Doubles(Vec<(u16, Instant)>);
impl Doubles {
    /// The screen's copy comes within this time, also over a slow link.
    const WAIT: Duration = Duration::from_millis(1500);
    fn note(&mut self, ev: &KeyEvent) {
        self.0.retain(|x| x.1.elapsed() < Self::WAIT);
        if ev.source == Source::Knob && ev.value == 1 { self.0.push((ev.code, Instant::now())); }
    }
    /// Was this one already here? Each is matched once.
    fn take(&mut self, code: u16) -> bool {
        self.0.retain(|x| x.1.elapsed() < Self::WAIT);
        self.0.iter().position(|x| x.0 == code).map(|i| self.0.remove(i)).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_counts_once() {
        let key = |code, value| KeyEvent { source: Source::Knob, code, value };
        let mut d = Doubles::default();
        assert!(!d.take(KEY_MUTE));                    // only the screen has it (screen-link firmware, remapped keys)
        d.note(&key(KEY_MUTE, 1));
        d.note(&key(KEY_MUTE, 0));
        assert!(!d.take(KEY_VOLUMEUP));
        assert!(d.take(KEY_MUTE));                     // the screen's copy of it
        assert!(!d.take(KEY_MUTE));                    // the next press is a new one
    }
}

fn code_turn(code: u16) -> i32 { match code { KEY_VOLUMEUP => 1, KEY_VOLUMEDOWN => -1, _ => 0 } }

fn now_s() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() }

fn device_rows(sp: &mut Spotify) -> Vec<Row> {
    let mut rows = vec![Row { image: Some("nd104:back".into()), ..Row::new("back", "Connect to a device", "Back to Your Library") }];
    for d in sp.devices().unwrap_or_default() {
        let kind = d["type"].as_str().unwrap_or("Device").to_string();
        let sub = format!("{}{}{}", if d["is_active"].as_bool() == Some(true) { "Playing now - " } else { "" }, kind,
                          if d["supports_volume"].as_bool() == Some(false) { " - volume on device" } else { "" });
        rows.push(Row { kind: "device", name: d["name"].as_str().unwrap_or("?").into(), sub, image: Some(crate::tiles::device_key(&kind)), uri: d["id"].as_str().unwrap_or("").into(), ctx: String::new() });
    }
    if rows.len() == 1 { rows.push(Row::new("none", "No devices found", "Open Spotify on a phone, PC or speaker")); }
    rows
}

fn draw_picker(pk: &Arc<Mutex<Option<Picker>>>, covers: &crossbeam_channel::Sender<Row>) {
    let (rows, sel, slots) = {
        let mut g = pk.lock();
        let Some(p) = g.as_mut() else { return };
        let top = p.top();
        let vis = p.visible();

        // a row shows its picture only once it is on the screen: never a slot still holding another picture
        let slots: Vec<u8> = vis.iter().map(|r| r.image.as_ref().map(|i| { let sl = p.slot_for(i); if p.loaded.contains(i) { sl } else { 0xFF } }).unwrap_or(0xFF)).collect();
        (vis, (p.pick - top) as u8, slots)
    };
    if let Ok(kb) = Device::keyboard() {
        let _ = p::playlist_show(&kb, &rows.iter().map(|r| (r.name.clone(), r.sub.clone())).collect::<Vec<_>>(), sel, &slots, true);
    }
    // our own icons first (instant to draw), then Spotify's covers (downloaded)
    let (mine, theirs): (Vec<Row>, Vec<Row>) = rows.into_iter().filter(|r| r.image.is_some()).partition(|r| r.image.as_deref().is_some_and(|i| i.starts_with("nd104:")));
    for r in mine.into_iter().chain(theirs) { let _ = covers.send(r); }
}

fn cover_worker(rx: crossbeam_channel::Receiver<Row>, pk: Arc<Mutex<Option<Picker>>>, covers: crossbeam_channel::Sender<Row>) {
    let mut cache: HashMap<String, image::DynamicImage> = HashMap::new();
    for r in rx {
        let Some(url) = r.image.clone() else { continue };
        let slot = {
            let mut g = pk.lock();
            let Some(p) = g.as_mut() else { continue };
            if p.loaded.contains(&url) { continue; }
            if (r.kind == "track" || url.ends_with(":hl")) && !p.visible().iter().any(|v| v.image.as_ref().map(|i| url.starts_with(i.as_str())).unwrap_or(false)) { continue; }  // scrolled past
            p.slot_for(&url)
        };
        let img = match cache.get(&url) {
            Some(i) => i.clone(),
            None if url.starts_with("nd104:") => match crate::tiles::draw(&url) { Some(i) => { cache.insert(url.clone(), i.clone()); i } None => continue },
            None => match nd104_core::spotify::fetch_bytes(&url).and_then(|b| image::load_from_memory(&b).ok()) { Some(i) => { cache.insert(url.clone(), i.clone()); i } None => continue },
        };
        if let Ok(scr) = Device::screen_or_keyboard() {
            if let Ok(true) = p::playlist_cover(&scr, slot, &img) {
                if let Some(p) = pk.lock().as_mut() {
                    p.loaded.insert(url);
                    let vis = p.visible();
                    let all = vis.iter().filter_map(|r| r.image.as_ref()).all(|i| p.loaded.iter().any(|l| l.starts_with(i.as_str())));
                    if all && !p.ready_said { p.ready_said = true; say!("library: pictures ready in {} ms", p.opened.elapsed().as_millis()); }
                }
                // it's on the screen now: show it in its row (if that row is still visible)
                let visible = pk.lock().as_ref().is_some_and(|p| p.visible().iter().any(|v| v.image.as_ref() == r.image.as_ref()));
                if visible { draw_picker(&pk, &covers); }
            }
        }
    }
}

pub fn pomodoro_presets() -> Vec<(String, u8, u8, u8)> {
    let mut v: Vec<(String, u8, u8, u8)> = [("CLASSIC 25 / 5", 25, 5, 15), ("QUICK 15 / 3", 15, 3, 10), ("DEEP WORK 50 / 10", 50, 10, 20),
        ("LONG FOCUS 90 / 20", 90, 20, 30), ("SPRINT 10 / 2", 10, 2, 5)].iter().map(|(n, a, b, c)| (n.to_string(), *a, *b, *c)).collect();
    let c = Config::load();
    let custom = (c.int("pomodoro", "focus", 25) as u8, c.int("pomodoro", "short_break", 5) as u8, c.int("pomodoro", "long_break", 15) as u8);
    if !v.iter().any(|x| (x.1, x.2, x.3) == custom) { v.push((format!("CUSTOM {} / {}", custom.0, custom.1), custom.0, custom.1, custom.2)); }
    v
}

// ---------------------------------------------------------------- Settings page (on the screen)
pub const SLEEP_STEPS: [u8; 27] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 25, 30, 35, 40, 45, 50, 60];
const ROWS: [&str; 14] = ["accent", "style", "layout", "side", "os", "effect", "bright", "speed", "hue", "sat", "sleep", "poll", "bt", "knob"];

/// The accent colours (same list as Studio's Look → Accent).
pub const ACCENTS: [(&str, &str); 8] = [("Purple", "#A78BFA"), ("Green", "#22C55E"), ("Blue", "#38BDF8"), ("Pink", "#F472B6"),
    ("Orange", "#FB923C"), ("Teal", "#2DD4BF"), ("Red", "#F87171"), ("Gold", "#FACC15")];

#[derive(Default)]
pub struct Settings { row: usize, pub edit: bool, l: p::Lighting, sleep: u8, poll: u8, bt: Option<bool>, hint: String }

impl Settings {
    pub fn load(&mut self, _m: &mut dyn Media) {
        if let Ok(kb) = Device::keyboard() {
            if let Ok(Some(l)) = p::lighting_get(&kb) { self.l = l; }
            self.sleep = p::kb_setting_get(&kb, 11).ok().flatten().unwrap_or(10);
            self.poll = p::kb_setting_get(&kb, 0).ok().flatten().unwrap_or(1);
        }
        self.bt = sysinfo_ext::bluetooth(None);
    }
    fn text(&self, k: &str, block: bool) -> String {
        let pct = |v: u8| format!("{}%", (v as u32 * 100 + 127) / 255);
        match k {
            "effect" => p::RGB_EFFECTS.get(self.l.effect as usize).unwrap_or(&"?").to_string(),
            "bright" => pct(self.l.bright), "speed" => pct(self.l.speed), "sat" => pct(self.l.sat),
            "hue" => [(10, "Red"), (25, "Orange"), (45, "Yellow"), (70, "Lime"), (100, "Green"), (125, "Teal"), (140, "Cyan"), (175, "Blue"),
                      (195, "Indigo"), (215, "Purple"), (235, "Magenta"), (250, "Pink"), (256, "Red")].iter().find(|x| (self.l.hue as u32) < x.0).unwrap().1.into(),
            "sleep" => format!("{} min", self.sleep), "poll" => format!("{} kHz", self.poll),
            "bt" => match self.bt { Some(true) => "On".into(), Some(false) => "Off".into(), None => "-".into() },
            "accent" => { let cur = Config::load().str("firmware", "accent", "#A78BFA").to_uppercase(); ACCENTS.iter().find(|a| a.1 == cur).map(|a| a.0).unwrap_or("Purple").into() }
            "style" => { let n = Config::load().str("clock", "style", "classic"); CLOCK_STYLES.iter().position(|x| *x == n).map(|i| CLOCK_STYLE_NAMES[i]).unwrap_or("Classic").into() }
            "layout" | "side" | "os" => {
                let look = clock_look(&Config::load());
                match k { "layout" => ["Classic", "Big", "Banner"][look[0] as usize], "side" => ["Left", "Right"][look[1] as usize], _ => ["Windows", "Linux", "Apple"][look[2] as usize] }.into()
            }
            _ => if block { "Does nothing".into() } else { "PC volume".into() },
        }
    }
    /// Everything the Settings scene shows: (label, value) rows, the selected row, editing, and the lighting.
    pub fn effect(&self) -> u8 { self.l.effect }
    /// The row picked (its key) and whether turning changes it.
    pub fn at(&self) -> (&'static str, bool) { (ROWS[self.row], self.edit) }

    pub fn scene_view(&self, block: bool) -> (Vec<(String, String)>, usize, bool, p::Lighting) {
        const LABEL: [&str; 14] = ["Accent colour", "Clock style", "Clock layout", "Clock side", "OS icon", "Lighting effect", "Brightness", "Speed", "Colour", "Saturation", "Sleep after", "Polling rate", "PC Bluetooth", "Knob elsewhere"];
        let rows = ROWS.iter().enumerate().map(|(i, k)| (LABEL[i].to_string(), self.text(k, block))).collect();
        (rows, self.row, self.edit, p::Lighting { bright: self.l.bright, effect: self.l.effect, speed: self.l.speed, hue: self.l.hue, sat: self.l.sat })
    }

    pub fn view(&mut self, block: bool) -> (Vec<String>, Vec<u8>) {
        const LABEL: [&str; 14] = ["Accent colour", "Clock style", "Clock layout", "Clock side", "OS icon", "Effect", "Brightness", "Speed", "Colour", "Saturation", "Sleep after", "Polling rate", "PC Bluetooth", "Knob elsewhere"];
        let top = self.row.saturating_sub(2).min(ROWS.len() - 6);
        let mut f: Vec<String> = (top..top + 6).map(|i| LABEL[i].to_string()).collect();
        f.extend((top..top + 6).map(|i| self.text(ROWS[i], block)));
        f.push(if !self.hint.is_empty() { std::mem::take(&mut self.hint) } else if self.edit { "TURN TO ADJUST - PRESS TO SAVE".into() } else { "TURN TO CHOOSE - PRESS TO CHANGE".into() });
        // + the lighting, halved (kept under 0x80), so the screen can light its own picture of the keyboard
        let l = &self.l;
        (f, vec![(self.row - top) as u8, self.edit as u8, l.effect, l.hue >> 1, l.sat >> 1, l.bright >> 1, l.speed >> 1, 1])
    }
    pub fn key(&mut self, code: u16, value: i32, _m: &mut dyn Media, block: &mut bool) -> bool {
        let Ok(kb) = Device::keyboard() else { return false };
        if code == KEY_VOLUMEUP || code == KEY_VOLUMEDOWN {
            let d: i32 = if code == KEY_VOLUMEUP { 1 } else { -1 };
            if !self.edit { self.row = (self.row as i32 + d).clamp(0, ROWS.len() as i32 - 1) as usize; return true; }
            let l = &mut self.l;
            match ROWS[self.row] {
                "effect" => { l.effect = ((l.effect as i32 + d).rem_euclid(p::RGB_EFFECTS.len() as i32)) as u8; let _ = p::rgb_set(&kb, p::EFFECT, &[l.effect]); }
                "bright" => { l.bright = (l.bright as i32 + d * 13).clamp(0, 255) as u8; let _ = p::rgb_set(&kb, p::BRIGHT, &[l.bright]); }
                "speed" => { l.speed = (l.speed as i32 + d * 13).clamp(0, 255) as u8; let _ = p::rgb_set(&kb, p::SPEED, &[l.speed]); }
                "hue" => { l.hue = (l.hue as i32 + d * 8).rem_euclid(256) as u8; let _ = p::rgb_set(&kb, p::COLOR, &[l.hue, l.sat]); }
                "sat" => { l.sat = (l.sat as i32 + d * 13).clamp(0, 255) as u8; let _ = p::rgb_set(&kb, p::COLOR, &[l.hue, l.sat]); }
                "sleep" => { let i = SLEEP_STEPS.iter().position(|s| *s >= self.sleep).unwrap_or(9) as i32; self.sleep = SLEEP_STEPS[(i + d).clamp(0, 26) as usize]; }
                "poll" => self.poll = (self.poll as i32 + d).clamp(1, 8) as u8,
                "bt" => self.bt = self.bt.map(|b| !b),
                "layout" | "side" | "os" => {                // live: the engine sends the clock its new look
                    let mut c = Config::load();
                    let (key, list): (&str, &[&str]) = match ROWS[self.row] { "layout" => ("layout", &CLOCK_LAYOUTS), "side" => ("side", &CLOCK_SIDES), _ => ("os_icon", &OS_ICONS) };
                    let i = list.iter().position(|x| *x == c.str("clock", key, list[0])).unwrap_or(0) as i32;
                    c.set("clock", key, list[(i + d).rem_euclid(list.len() as i32) as usize]);
                    if c.get("firmware", "order").is_some() { let _ = c.save(); }
                }
                "accent" => {                                // live: the screens pick it up within 2 s
                    let mut c = Config::load();
                    let cur = c.str("firmware", "accent", "#A78BFA").to_uppercase();
                    let i = ACCENTS.iter().position(|a| a.1 == cur).unwrap_or(0) as i32;
                    c.set("firmware", "accent", ACCENTS[(i + d).rem_euclid(ACCENTS.len() as i32) as usize].1);
                    // only save a complete file: one that came back without the screen list was read mid-write
                    if c.get("firmware", "order").is_some() { let _ = c.save(); }
                }
                _ => *block = !*block,
            }
            return true;
        }
        if KNOB_PRESS.contains(&code) && value == 1 {
            if self.edit {
                match ROWS[self.row] {
                    "effect" | "bright" | "speed" | "hue" | "sat" => { let _ = p::rgb_save(&kb); }
                    "sleep" => { let _ = p::kb_setting_set(&kb, 11, self.sleep); }
                    "poll" => { let _ = p::kb_setting_set(&kb, 0, self.poll); }
                    "bt" => self.bt = sysinfo_ext::bluetooth(self.bt),
                    "accent" | "style" | "layout" | "side" | "os" => {}
                    _ => { let _ = store::state_set("knob_mode", (if *block { "block" } else { "volume" }).into()); }
                }
                self.hint = "SAVED".into();
            }
            self.edit = !self.edit;
            return true;
        }
        false
    }
}

/// Recordings/tests only ($ND104_UI_LOG = a file): the pet's / tank's menu after each step, one line
/// "kind|sel|highlighted|first item|count", so a script can pick things by name.
fn ui_log(kind: &str, items: &[String], sel: usize) {
    if let Some(path) = std::env::var_os("ND104_UI_LOG") {
        use std::io::Write;
        let at = |i: usize| items.get(i).cloned().unwrap_or_default();
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{kind}|{sel}|{}|{}|{}", at(sel), at(0), items.len());
        }
    }
}

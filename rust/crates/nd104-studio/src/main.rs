//! ND104 Studio: the cross-platform settings app (Windows, macOS, Linux).
//! Talks to the keyboard through nd104-core; the background engine is the sibling `nd104` program.
#![cfg_attr(windows, windows_subsystem = "windows")]

use eframe::egui::{self, Color32, RichText};
use nd104_core::config::{Config, FirmwareOptions};
use nd104_core::{device, firmware, paths, protocol as p, store, weather};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod controls;
mod effects;
mod gif;
mod showcase;

const APP_NAME: &str = "ND104 Studio";
const GREEN: Color32 = Color32::from_rgb(30, 215, 96);
const AMBER: Color32 = Color32::from_rgb(255, 170, 60);
const RED: Color32 = Color32::from_rgb(255, 90, 90);

/// order key, label, firmware feature key, one-line description
/// The Linux device rules, built in (so the Setup page can install them).
const UDEV_RULES: [(&str, &str); 5] = [
    ("70-nd104.rules", include_str!("../udev/70-nd104.rules")),
    ("71-nd104-dfu.rules", include_str!("../udev/71-nd104-dfu.rules")),
    ("72-nd104-knob.rules", include_str!("../udev/72-nd104-knob.rules")),
    ("73-nd104-typing.rules", include_str!("../udev/73-nd104-typing.rules")),
    ("69-nd104-bluetooth.rules", include_str!("../udev/69-nd104-bluetooth.rules")),
];

const SCREENS: [(&str, &str, &str, &str); 23] = [
    ("clock", "Clock", "clock_page", "The time, set automatically."),
    ("weather", "Weather", "weather_page", "Weather for your town (set in Setup), with an optional 7-day strip."),
    ("nowplaying", "Spotify", "spotify", "What's playing, album art, playlists, search, devices. The knob controls it."),
    ("system", "System", "system", "CPU, memory and temperature."),
    ("drives", "Storage", "drives", "Your drives, space and health."),
    ("wifi", "Wi-Fi", "wifi", "Signal, uptime and downtime."),
    ("pomodoro", "Pomodoro", "pomodoro", "Focus timer; the whole keyboard flashes when a phase ends."),
    ("notes", "Notes", "notes", "Notes with checkboxes; type on the keyboard right on the screen."),
    ("pet", "Pet", "pet", "A little pet to look after, with 6 games, a shop and a traveling merchant."),
    ("radar", "Weather radar", "radar", "Weather radar for your area (RainViewer): turn the knob to scrub the last two hours, press to play or pause."),
    ("dvd", "DVD screensaver", "dvd", "The DVD logo bouncing round, a new rainbow colour at every wall. Game: press the knob as it hits a corner (3 lives, faster every corner), or just watch it while you type. Runs on the screen itself, no computer needed."),
    ("tank", "Fish tank", "tank", "A zen fish tank: fresh or salt water, buy, feed and sell fish, decorate, collect pearls. Neglected fish die."),
    ("app_moon", "Moon", "app_moon", "Moon phase and zodiac sign."),
    ("app_crypto", "Crypto", "app_crypto", "Coin prices."),
    ("app_agenda", "Agenda", "app_agenda", "Your calendar (an .ics link)."),
    ("app_typing", "Typing stats", "app_typing", "Words per minute and key counts (never what you type). Counted by the keyboard itself, computer on or off."),
    ("app_clipboard", "Clipboard", "app_clipboard", "Recent clipboard items."),
    ("app_dice", "Dice", "app_dice", "D6, D20, coin flip, 8-ball, spin the bottle and a picker, all animated. Runs on the keyboard (computer on or off); type picker choices and players' names right on the keyboard."),
    ("app_visualizer", "Visualizer", "app_visualizer", "10 music visualizers: bars to plasma, tunnel, warp and more."),
    ("app_notify", "Notifications", "app_notify", "Your computer's notifications."),
    ("image", "Image", "image_page", "The stock picture page."),
    ("gif", "GIF", "gif_page", "The stock animation page."),
    ("settings", "Settings", "settings", "Keyboard lighting, sleep and more, right on the screen."),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page { Overview, Screens, Live, Setup, Controls, Keyboard, Effects, Backups, Diagnostics, Logs, Firmware, Emulator, Showcase }

/// Pet, Fish tank, Notes (and every other screen's settings) live inside Screens, like the Linux Studio.
const PAGES: [(Page, &str); 13] = [
    (Page::Overview, "🏠  Overview"), (Page::Setup, "🛠  Setup"), (Page::Screens, "🖥  Screens"), (Page::Live, "📷  Live view"),
    (Page::Controls, "🎮  Controls"), (Page::Keyboard, "💡  Keyboard"), (Page::Effects, "✨  Effects"), (Page::Backups, "💾  Backups"), (Page::Diagnostics, "🩺  Diagnostics"), (Page::Logs, "📋  Logs"),
    (Page::Firmware, "⚙  Firmware"), (Page::Emulator, "💻  Emulator"), (Page::Showcase, "🎬  Showcase"),
];

/// Full names of the clock styles (same as the Linux Studio) and their rough program-space cost in KB.
const CLOCK_NAMES: [(&str, &str, u8); 29] = [
    ("classic", "Classic", 0), ("nixie", "Nixie tubes", 4), ("flip", "Flip clock", 4), ("lcd", "Retro LCD", 5), ("pixel", "Pixel", 3),
    ("candy", "Candy", 10), ("doodle", "Doodle", 4), ("binary", "Binary lights", 1), ("ufo", "UFO abduction (a cow beamed up)", 3),
    ("dots", "Dot matrix", 1), ("sixties", "60s Groovy", 2), ("seventies", "70s Sunset", 1),
    ("eighties", "80s Synthwave", 2), ("nineties", "90s Arcade", 2), ("melt", "Psychedelic melt", 1), ("kaleido", "Kaleidoscope trip", 1),
    ("opart", "Op-art illusion", 1), ("blocks3d", "3D blocks illusion", 1), ("lava", "Lava lamp (animated)", 2),
    ("seasons", "Seasons (follows the date)", 3), ("space", "Space (planets are the hands)", 2), ("angel", "Angel numbers", 3),
    ("balloon", "Balloons (foil, floating)", 2), ("neonsign", "Neon sign (glass tubes)", 2), ("stained", "Stained glass", 3),
    ("kawaii", "Kawaii gamer", 3), ("catclock", "Cat clock (wagging tail)", 2), ("circuit", "Circuit board", 2),
    ("skywriter", "Sky writer (a plane writes the time)", 3),
];

fn clock_name(k: &str) -> &'static str { CLOCK_NAMES.iter().find(|c| c.0 == k).map(|c| c.1).unwrap_or("Classic") }

/// Live device status, refreshed by a background thread (USB scans never block the window).
#[derive(Default, Clone)]
struct Status {
    keyboard: bool, screen: bool, dfu: bool, engine: bool, checked: bool,
    /// Windows: an update mode that is plugged in without its driver (USB product id)
    no_driver: Option<u16>,
}

/// A long job (build + install, login, search...) running in the background.
#[derive(Default)]
struct Job { title: String, lines: Vec<String>, progress: Option<u8>, done: Option<Result<String, String>> }

type Shared<T> = Arc<Mutex<T>>;

struct App {
    page: Page,
    cfg: Config,
    opts: FirmwareOptions,
    sel_screen: usize,
    status: Shared<Status>,
    job: Option<Shared<Job>>,
    cancel: Arc<AtomicBool>,
    toast: Option<(String, Instant)>,
    driver_msg: Shared<Option<Result<(), String>>>,
    // setup
    place_query: String,
    places: Shared<Vec<weather::Place>>,
    client_id: String,
    dice_bottle: String,
    dice_picks: String,
    dice_eight: String,
    // keyboard
    light: Option<p::Lighting>,
    bar_light: Option<p::Lighting>,   // the underglow: light bar + the strips underneath
    light_try: Option<Instant>,
    // pet
    pet_name: String,
    pet_species: usize,
    pet_color: usize,
    pet_tex: Option<(String, egui::TextureHandle)>,
    // notes
    notes: Vec<store::Note>,
    new_note: String,
    tank_name: String,
    // diagnostics
    report: Vec<(bool, String, String)>,
    logs: LogView,
    shots: Option<(std::path::PathBuf, usize, u32)>,   // ND104_SHOTS: (folder, page, frames waited)
    tour: Option<Tour>,                                 // ND104_TOUR: every page scrolled through, every screen's settings, as frames
    live: Live,
    /// The built-in keyboard + screen emulator (started the first time it's needed).
    emu: Option<nd104_kbemu::gui::EmuPanel>,
    /// Studio and the engine talk to the emulator instead of the real keyboard.
    target_emu: bool,
    /// 🎬 Showcase: the second emulator (just the screen, everything on, for recording).
    show: showcase::ShowUi,
    /// Why the emulator couldn't start (a firmware file is missing), and the path being typed.
    emu_err: Option<String>,
    emu_fw_input: String,
    scr: ScreensUi,
    /// ✨ Effects: your own lighting effects (effects.rs).
    fx: effects::FxUi,
    listen: Option<controls::Listen>,   // Controls page: a box waiting for a key
    knob_mode: Shared<Option<bool>>,    // Controls page: the knob's own keys go only to the computer (None = not known)
    knob_mode_at: Option<Instant>,
    update_later: Option<String>,                       // the new version the user said "Later" to
}

/// The Screens page's own state: live preview, following the keyboard, dragging, speed test.
struct ScreensUi {
    /// Show the keyboard screen at the top of Screens (on by default, like the Linux Studio).
    live: bool,
    /// The Screens page switched the live grabber on (so it switches it off again when you leave).
    live_mine: bool,
    /// Jump to the screen the keyboard shows.
    follow: bool,
    follow_on: Arc<AtomicBool>,
    follow_thread: bool,
    kb_page: Shared<Option<String>>,
    followed: Option<String>,
    user_at: Option<Instant>,
    drag_from: Option<usize>,
    rows: Vec<egui::Rect>,
    speedtest: Shared<String>,
    speedtest_at: Option<Instant>,
    space: Shared<SpaceState>,
}

/// How full the screen's program space is (measured in the background by compiling, whenever the selection changes).
#[derive(Default)]
struct SpaceState {
    /// The selection the numbers below are for, and whether a measurement is running.
    for_opts: Option<FirmwareOptions>,
    running: bool,
    /// The selection on screen now (a running measurement for another one stops early).
    want: Option<FirmwareOptions>,
    used: Option<usize>,
    /// What each feature takes (kept from the last measurement while a new one runs).
    cost: std::collections::HashMap<String, usize>,
    progress: (usize, usize),
    err: Option<String>,
    /// The screen's free graphics memory (bytes, asked every 10 s), and when it was last asked.
    gfx_free: Option<usize>,
    gfx_at: Option<Instant>,
    /// The accent the screen really uses (asked with the graphics memory): preset index (127 = its own, e.g. its
    /// "Match clock" setting) and colour.
    accent: Option<(u8, u32)>,
}

/// Graphics memory (the screen's 1 MB drawing heap in PSRAM). Same numbers as the old Linux Studio.
const HEAP_TOTAL: usize = 0x100000;
const HEAP_STOCK_EST: usize = 96 * 1024;      // the stock screen's own use, when it can't be asked and no earlier reading is kept
                                               // (emulator 2026-12-13: 32 KB on a bare build; the real screen ~64 KB more)
const HEAP_RESERVE: usize = 128 * 1024;       // always kept free: the screen freezes when it runs out
const HEAP_LIVE: usize = 36 * 1024;           // Studio's live view, while it's used
/// What each screen keeps in graphics memory while it's built in.
fn heap_of(k: &str) -> usize {
    match k {
        "spotify" => 6 * 1024 + 2 * 120 * 120 * 2 + 12 * 40 * 40 * 2,
        "forecast" => 4 * 1024,
        "system" => 4 * 1024 + 296 * 58 * 2,
        "pet" => 6 * 1024 + 9 * 20 * 20 * 2 + 3 * 80 * 80 * 2 + 6 * 40 * 40 * 2,
        "apps" => 6 * 1024 + 2 * 80 * 80 * 2,
        "tank" => 6 * 1024 + 15 * 24 * 24 * 2,
        "dvd" => 76 * 34 * 3,
        "radar" => 2 * 1024 + 160 * 86 * 2,
        "wifi" | "notes" | "drives" | "settings" | "pomodoro" => 3 * 1024,
        _ => 0,
    }
}
/// Buffers that only exist while one screen shows (never two at once): only the biggest counts.
fn heap_brief(k: &str) -> usize {
    // the full-screen picture that drawn pages (Settings, radar, system, ...) share, one at a time, freed on leaving
    match k { "pet" => 300 * 140 * 2, "app_visualizer" => 300 * 100 * 2,
              "tank" | "radar" | "system" | "drives" | "settings" | "wifi" | "apps" | "notes" | "pomodoro" => 320 * 172 * 2, _ => 0 }
}
fn heap_keys() -> [&'static str; 13] { ["spotify", "forecast", "system", "pet", "apps", "tank", "radar", "wifi", "notes", "drives", "settings", "pomodoro", "app_visualizer"] }
fn heap_permanent(on: &dyn Fn(&str) -> bool) -> usize { heap_keys().iter().filter(|k| on(k)).map(|k| heap_of(k)).sum() }
fn heap_transient(on: &dyn Fn(&str) -> bool) -> usize { heap_keys().iter().filter(|k| on(k)).map(|k| heap_brief(k)).max().unwrap_or(0).max(HEAP_LIVE) }

/// A used/free bar: "119.4 KB of 160 KB used".
fn space_meter(ui: &mut egui::Ui, what: &str, used: usize, budget: usize, note: &str) {
    let kb = |b: usize| b as f32 / 1024.0;
    let frac = used as f32 / budget as f32;
    let col = if frac > 1.0 { RED } else if frac > 0.9 { AMBER } else { GREEN };
    ui.horizontal(|ui| {
        ui.label(RichText::new(what).strong());
        let (r, _) = ui.allocate_exact_size(egui::vec2(220.0, 14.0), egui::Sense::hover());
        ui.painter().rect_filled(r, 4.0, Color32::from_gray(0x33));
        let mut f = r; f.set_width(r.width() * frac.min(1.0));
        ui.painter().rect_filled(f, 4.0, col);
        let txt = if used > budget { format!("{:.1} KB of {:.0} KB: {:.1} KB too much", kb(used), kb(budget), kb(used - budget)) }
                  else { format!("{:.1} KB of {:.0} KB used ({:.0}%), {:.1} KB free", kb(used), kb(budget), frac * 100.0, kb(budget - used)) };
        ui.colored_label(if used > budget { RED } else { Color32::WHITE }, txt);
        if !note.is_empty() { ui.label(RichText::new(note).color(SUBTLE)); }
    });
}

fn kb_text(b: usize) -> String { if b < 1024 { "<1 KB".into() } else { format!("{:.1} KB", b as f32 / 1024.0) } }

impl Default for ScreensUi {
    fn default() -> Self {
        ScreensUi { live: true, live_mine: false, follow: true, follow_on: Arc::new(AtomicBool::new(false)), follow_thread: false,
                    kb_page: Default::default(), followed: None, user_at: None, drag_from: None, rows: Vec::new(),
                    speedtest: Default::default(), speedtest_at: None, space: Default::default() }
    }
}

/// Live view: a background thread keeps grabbing the keyboard screen while it's on.
#[derive(Default)]
struct Live {
    on: Arc<AtomicBool>,
    frame: Shared<Option<(image::RgbImage, u64)>>,
    status: Shared<String>,
    shown: u64,
    tex: Option<egui::TextureHandle>,
    recording: Option<Vec<(image::RgbImage, Instant)>>,
    thread: bool,
}

fn main() -> eframe::Result<()> {
    nd104_core::log::panics_to_log(true);
    nd104_core::log::studio(&format!("Studio {} starting on {}", env!("CARGO_PKG_VERSION"), nd104_core::log::os_text()));
    nd104_core::update::cleanup_old();                   // files an update replaced while they were running
    std::thread::spawn(engine_matches_studio);         // an older engine (or one from another folder) still running
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title(APP_NAME).with_inner_size([1120.0, 860.0]).with_min_inner_size([820.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native(APP_NAME, opts, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}

impl App {
    fn new(cc: &eframe::CreationContext) -> App {
        apply_theme(&cc.egui_ctx);
        nd104_kbemu::gui::install_fonts(&cc.egui_ctx);      // symbol fallbacks from the system (Windows: Segoe UI Symbol/Emoji)
        // the showcase emulator only lives while Studio runs: if Studio last ended with it on, the live data goes back
        // to the real keyboard
        if device::emu::target_is_showcase() { let _ = device::emu::set_target_showcase(false); }
        let cfg = Config::load();
        let opts = FirmwareOptions::from_config(&cfg);
        let status: Shared<Status> = Default::default();
        {
            let status = status.clone();
            let ctx = cc.egui_ctx.clone();
            let mut before = None;
            std::thread::spawn(move || loop {
                let drivers = [firmware::KB_DFU_PID, firmware::SCREEN_DFU_PID].map(|p| (p, firmware::update_mode_driver(p)));
                let missing = drivers.iter().find(|d| d.1 == Some(false)).map(|d| d.0);
                let s = Status {
                    // only when it's still missing the second time: Windows takes a moment with a device it already knows
                    no_driver: missing.filter(|_| missing == before),
                    keyboard: device::keyboard_present(), screen: device::screen_present(),
                    #[allow(deprecated)]
                    dfu: device::screen_in_dfu_hid() || drivers[1].1.is_some(), engine: engine_running(), checked: true,
                };
                before = missing;
                *status.lock().unwrap() = s;
                ctx.request_repaint();
                std::thread::sleep(Duration::from_secs(2));
            });
        }
        if std::env::var_os("ND104_SHOTS").is_none() && std::env::var_os("ND104_TOUR").is_none() {   // a new version: at start, then once a day
            let ctx = cc.egui_ctx.clone();
            std::thread::spawn(move || loop {
                if Config::load().bool("updates", "auto", true) { look_for_update(&ctx); }
                std::thread::sleep(Duration::from_secs(24 * 3600));
            });
        }
        let pet = nd104_core::pet::Pet::load();
        let sp = nd104_core::sprites::SPECIES.iter().position(|s| *s == pet.s.species).unwrap_or(0);
        let col = nd104_core::sprites::COLORS.iter().position(|c| c.0 == pet.s.color).unwrap_or(0);
        App {
            page: match std::env::var("ND104_PAGE").as_deref() { Ok("emulator") => Page::Emulator, Ok("firmware") => Page::Firmware, Ok("screens") => Page::Screens, Ok("effects") => Page::Effects, Ok("controls") => Page::Controls, Ok("showcase") => Page::Showcase, _ => Page::Overview },
            client_id: cfg.str("spotify", "client_id", ""),
            dice_bottle: str_list(&cfg, "bottle_names").join("\n"),
            dice_eight: str_list(&cfg, "eight_ball").join("\n"),
            dice_picks: { let l = str_list(&cfg, "pick_list"); if l.is_empty() { "Pizza\nTacos\nSushi\nBurgers".into() } else { l.join("\n") } },
            sel_screen: std::env::var("ND104_SCREEN").ok().and_then(|k| opts.order.iter().position(|o| *o == k)).unwrap_or(0),
            cfg, opts, status, job: None, cancel: Arc::new(AtomicBool::new(false)), toast: None, driver_msg: Default::default(),
            place_query: String::new(), places: Default::default(),
            light: None, bar_light: None, light_try: None,
            pet_name: pet.s.name.clone(), pet_species: sp, pet_color: col, pet_tex: None,
            notes: store::notes_load(), new_note: String::new(), tank_name: String::new(),
            report: Vec::new(),
            logs: LogView::default(),
            shots: std::env::var_os("ND104_SHOTS").map(|d| (d.into(), 0, 0)),
            tour: std::env::var_os("ND104_TOUR").map(|d| Tour { dir: d.into(), step: 0, at: 0, saved: 0 }),
            live: Live::default(),
            emu: None,
            target_emu: device::emu::target_is_emulator() && !device::emu::target_is_showcase(),
            show: Default::default(),
            emu_err: None,
            emu_fw_input: String::new(),
            scr: ScreensUi { follow: std::env::var("ND104_SCREEN").is_err(), ..Default::default() },
            fx: effects::FxUi::load(),
            listen: None,
            knob_mode: Default::default(),
            knob_mode_at: None,
            update_later: None,
        }
    }

    /// Start the emulator if it isn't running yet (and nothing is missing).
    fn ensure_emu(&mut self, ctx: &egui::Context) {
        if self.emu.is_some() || self.emu_err.is_some() {
            return;
        }
        let o = nd104_kbemu::gui::EmuOptions {
            keyboard_fw: emu_keyboard_fw(&self.cfg),
            // the official screen firmware this program carries
            screen_mcu: firmware::official_path().ok().map(|p| p.display().to_string()),
            screen_ui: firmware::official_ui_path().ok().map(|p| p.display().to_string()),
            ..Default::default()
        };
        match nd104_kbemu::gui::EmuPanel::try_new(o) {
            Ok(p) => {
                nd104_kbemu::gui::install_fonts(ctx);
                self.emu = Some(p);
            }
            Err(e) => self.emu_err = Some(e),
        }
    }

    /// Point Studio and the engine at the emulator or the real keyboard.
    fn set_target(&mut self, ctx: &egui::Context, emulator: bool) {
        if emulator { self.ensure_emu(ctx); }
        match device::emu::set_target(emulator) {
            Ok(()) => {
                self.target_emu = emulator;
                self.light = None;
                self.say(if emulator { "Target: the emulator. Studio and the engine now talk to the emulated keyboard; your real keyboard isn't touched." }
                         else { "Target: your real keyboard." });
            }
            Err(e) => self.say(format!("Couldn't switch target: {e}")),
        }
    }

    fn say(&mut self, msg: impl Into<String>) {
        let m = msg.into();
        nd104_core::log::studio(&format!("message: {m}"));
        self.toast = Some((m, Instant::now()));
    }

    fn busy(&self) -> bool { self.job.as_ref().map(|j| j.lock().unwrap().done.is_none()).unwrap_or(false) }

    /// Run `work` in the background with a log; the window shows its progress.
    fn start(&mut self, ctx: &egui::Context, title: &str,
             work: impl FnOnce(&dyn Fn(&str), &dyn Fn(u8), Arc<AtomicBool>) -> Result<String, String> + Send + 'static) {
        if self.busy() { return self.say("Wait for the current job to finish."); }
        let job: Shared<Job> = Arc::new(Mutex::new(Job { title: title.into(), ..Default::default() }));
        self.cancel = Arc::new(AtomicBool::new(false));
        let (j, c, ctx) = (job.clone(), self.cancel.clone(), ctx.clone());
        std::thread::spawn(move || {
            let (j1, ctx1) = (j.clone(), ctx.clone());
            let title = j.lock().unwrap().title.clone();
            nd104_core::log::studio(&format!("[{title}] started"));
            let t1 = title.clone();
            let log = move |s: &str| { nd104_core::log::studio(&format!("[{t1}] {s}")); j1.lock().unwrap().lines.push(s.to_string()); ctx1.request_repaint(); };
            let (j2, ctx2) = (j.clone(), ctx.clone());
            let prog = move |v: u8| { j2.lock().unwrap().progress = Some(v); ctx2.request_repaint(); };
            let r = work(&log, &prog, c);
            match &r { Ok(m) => nd104_core::log::studio(&format!("[{title}] finished: {m}")),
                       Err(e) => nd104_core::log::studio(&format!("[{title}] ✗ FAILED: {e}")) }
            j.lock().unwrap().done = Some(r);
            ctx.request_repaint();
        });
        self.job = Some(job);
    }

    fn save_cfg(&mut self) {
        match self.cfg.save() { Ok(()) => {}, Err(e) => self.say(format!("Couldn't save settings: {e}")) }
    }

    fn save_firmware_opts(&mut self) {
        let o = self.opts.clone();
        for (k, v) in &o.features { self.cfg.set("firmware", k, *v); }
        self.cfg.set("firmware", "order", toml::Value::Array(o.order.iter().map(|s| toml::Value::String(s.clone())).collect()));
        self.cfg.set("firmware", "theme", o.theme.clone());
        self.cfg.set("firmware", "units", o.units.clone());
        self.cfg.set("firmware", "clock", o.clock.clone());
        self.cfg.set("firmware", "clock_style", o.clock_style.clone());
        for (a, k) in nd104_core::controls::ACTIONS.iter().zip(o.controls) { self.cfg.set("controls", a.0, k as i64); }
        self.cfg.set("clock", "style", o.clock_style.clone());                 // the engine shows the same one
        self.cfg.set("weather", "units", o.units.clone());
        self.save_cfg();
    }

    /// What the keyboard has differs from what's set here?
    /// Measure the screen program space again if the selection changed (one background job at a time).
    fn space_check(&mut self, ctx: &egui::Context) {
        let mut st = self.scr.space.lock().unwrap();
        if st.want.as_ref() != Some(&self.opts) { st.want = Some(self.opts.clone()); }
        if st.running { return; }
        if firmware::find_gcc().is_none() { st.for_opts = None; st.err = None; return; }   // measure again once it's downloaded
        if st.for_opts.as_ref() == Some(&self.opts) { return; }
        st.for_opts = Some(self.opts.clone());
        st.err = None;
        st.progress = (0, 0);
        if let Some(c) = firmware::space_cached(&self.opts) { st.used = Some(c.used); st.cost = c.cost; return; }
        st.running = true;
        st.used = None;
        let (o, sp, ctx) = (self.opts.clone(), self.scr.space.clone(), ctx.clone());
        std::thread::spawn(move || {
            let stale = || sp.lock().unwrap().want.as_ref() != Some(&o);
            // the total first (a few seconds), then what each screen costs
            match firmware::measure(&o) {
                Ok(u) if !stale() => { sp.lock().unwrap().used = Some(u); ctx.request_repaint(); }
                Ok(_) => { sp.lock().unwrap().running = false; ctx.request_repaint(); return; }
                Err(e) => {
                    nd104_core::log::studio(&format!("screen space: ERROR couldn't measure: {e}"));
                    let mut s = sp.lock().unwrap(); s.err = Some(e.to_string()); s.running = false; return;
                }
            }
            let r = firmware::space(&o, &|d, t| { sp.lock().unwrap().progress = (d, t); ctx.request_repaint(); }, &stale);
            let mut s = sp.lock().unwrap();
            if let Ok(r) = r { s.used = Some(r.used); s.cost = r.cost; }   // stopped early: the next selection is measured next
            s.running = false;
            ctx.request_repaint();
        });
    }

    /// The screen's program space bar (Screens and Firmware pages).
    fn screen_space(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        self.space_check(ctx);
        let st = self.scr.space.lock().unwrap();
        let budget = firmware::CODE_BUDGET as usize;
        if firmware::find_gcc().is_none() { ui.label(RichText::new("Screen space: shown once the ARM compiler is downloaded (first Apply).").color(SUBTLE)); return; }
        match (st.used, &st.err) {
            (_, Some(e)) => { ui.colored_label(RED, format!("Couldn't measure the screen space: {e}")); }
            (None, _) => { ui.label(RichText::new("Screen program space: measuring…").color(SUBTLE)); }
            (Some(u), _) => {
                let note = if st.running && st.progress.1 > 0 { format!("measuring each screen… {}/{}", st.progress.0, st.progress.1) }
                           else if st.running { "measuring…".into() } else { String::new() };
                space_meter(ui, "Screen program space", u, budget, &note);
                if u > budget { ui.colored_label(RED, "Too much to install: untick some screens or clock styles (each shows its size)."); }
            }
        }
        drop(st);
        self.graphics_space(ui, ctx);
    }

    /// Graphics memory needed for this selection: the screen's real free amount (asked every 10 s) less what the
    /// selection adds over what's installed, keeping the 128 KB reserve; a guess when the keyboard can't be asked.
    fn gfx_used(&self, o: &FirmwareOptions) -> (usize, bool) {
        let st = self.scr.space.lock().unwrap();
        let on = |k: &str| o.on(k);
        match st.gfx_free {
            Some(free) => {
                let inst = firmware::installed().and_then(|v| v.get("options").cloned());
                let inst_on = |k: &str| inst.as_ref().and_then(|v| v.get(k)).and_then(|v| v.as_bool()).unwrap_or(false);
                let delta = heap_permanent(&on).saturating_sub(heap_permanent(&inst_on));
                (HEAP_TOTAL.saturating_sub(free.saturating_sub(delta + heap_transient(&on))) + HEAP_RESERVE, true)
            }
            None => (HEAP_STOCK_EST + HEAP_RESERVE + heap_permanent(&on) + heap_transient(&on), false),
        }
    }

    fn graphics_space(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        {
            let mut st = self.scr.space.lock().unwrap();
            if st.gfx_at.map_or(true, |t| t.elapsed() > Duration::from_secs(10)) {
                st.gfx_at = Some(Instant::now());
                let (sp, ctx) = (self.scr.space.clone(), ctx.clone());
                std::thread::spawn(move || {
                    let mut kb = nd104_core::remote::send("heap").ok().and_then(|r| r.strip_prefix("ok ").and_then(|v| v.trim().parse::<usize>().ok()));
                    // remember the last real reading for the firmware it was read on; use it when the screen can't be asked
                    // (2.4 GHz receiver, unplugged): far closer than a guess
                    let fw = firmware::installed().and_then(|v| v.get("fw_version").and_then(|x| x.as_str()).map(String::from)).unwrap_or_default();
                    let file = nd104_core::paths::config_dir().join("gfx_free.txt");
                    match kb {
                        Some(k) => { let _ = std::fs::write(&file, format!("{k} {fw}")); }
                        None => kb = std::fs::read_to_string(&file).ok().and_then(|t| { let mut it = t.split_whitespace();
                                    let k = it.next()?.parse::<usize>().ok()?; (it.next().unwrap_or("") == fw).then_some(k) }),
                    }
                    let acc = nd104_core::remote::send("accent").ok().and_then(|r| { let mut it = r.strip_prefix("ok ")?.split_whitespace();
                        Some((it.next()?.parse::<u8>().ok()?, u32::from_str_radix(it.next()?, 16).ok()?)) });
                    let mut s = sp.lock().unwrap();
                    if acc.is_some() { s.accent = acc; }
                    if kb.is_some() || s.gfx_free.is_some() { s.gfx_free = kb.map(|k| k * 1024).or(s.gfx_free); }
                    ctx.request_repaint();
                });
            }
        }
        let (used, real) = self.gfx_used(&self.opts.clone());
        space_meter(ui, "Graphics memory     ", used, HEAP_TOTAL, if real { "(128 KB always kept free)" } else { "(estimate: the keyboard couldn't be asked)" });
        if used > HEAP_TOTAL { ui.colored_label(RED, "Not enough graphics memory: the screen could freeze. Untick a screen."); }
    }

    /// Graphics memory left after toggling one feature, for its row ("58 KB graphics left").
    fn gfx_left_after(&self, key: &str) -> String {
        let mut t = self.opts.clone();
        let on = t.on(key);
        t.features.insert(key.into(), !on);
        let (used, _) = self.gfx_used(&t);
        if used > HEAP_TOTAL { "graphics: won't fit".into() } else { format!("{:.0} KB graphics left", (HEAP_TOTAL - used) as f32 / 1024.0) }
    }

    /// What one feature takes ("12.3 KB"), or adds if it's off ("+12.3 KB"), once measured.
    fn cost_of(&self, key: &str) -> Option<String> {
        let st = self.scr.space.lock().unwrap();
        let budget = firmware::CODE_BUDGET as usize;
        st.cost.get(key).map(|&c| if self.opts.on(key) { kb_text(c) } else {
            match st.used {
                Some(u) if u + c > budget => format!("+{}, won't fit", kb_text(c)),
                Some(u) => format!("+{}, {:.0} KB left", kb_text(c), (budget - u - c) as f32 / 1024.0),
                None => format!("+{}", kb_text(c)),
            }
        })
    }

    fn pending(&self) -> Option<String> {
        let rec = firmware::installed();
        let new_fw = rec.as_ref().map(|r| r.get("fw_version").and_then(|v| v.as_str()) != Some(firmware::source_version().as_str())).unwrap_or(false);
        let inst = rec.and_then(|v| v.get("options").cloned());
        let want = self.opts.as_json();
        match inst {
            None => Some("The keyboard doesn't have this app's firmware yet.".into()),
            Some(have) => {
                // what Apply would change, said plainly: screens added, screens taken off, clock styles, other settings
                let name = |k: &str| SCREENS.iter().find(|s| s.2 == k).map(|s| s.1.to_string()).unwrap_or_else(|| k.replace('_', " "));
                let (mut add, mut off, mut other) = (Vec::new(), Vec::new(), Vec::new());
                let (mut clk_add, mut clk_off) = (0, 0);
                if let (Some(a), Some(b)) = (have.as_object(), want.as_object()) {
                    for (k, v) in b {
                        if a.get(k) == Some(v) { continue; }
                        match (v.as_bool(), a.get(k).and_then(|x| x.as_bool()).unwrap_or(false)) {
                            (Some(true), false) if k.starts_with("clock_") && k != "clock_page" => clk_add += 1,
                            (Some(false), true) if k.starts_with("clock_") && k != "clock_page" => clk_off += 1,
                            (Some(true), false) => add.push(name(k)),
                            (Some(false), true) => off.push(name(k)),
                            (Some(_), _) => {}
                            _ => other.push(match k.as_str() { "order" => "screen order".to_string(), "theme" => "theme".into(),
                                "units" => "temperature units".into(), "clock" => "12/24 hour".into(), "controls" => "control keys".into(), k => name(k) }),
                        }
                    }
                }
                let mut parts = Vec::new();
                if new_fw { parts.push("install this version's screen improvements".to_string()); }
                if !add.is_empty() { add.dedup(); parts.push(format!("add {}", add.join(", "))); }
                if !off.is_empty() { off.dedup(); parts.push(format!("take off {}", off.join(", "))); }
                if clk_add > 0 { parts.push(format!("add {clk_add} clock style{}", if clk_add == 1 { "" } else { "s" })); }
                if clk_off > 0 { parts.push(format!("take off {clk_off} clock style{}", if clk_off == 1 { "" } else { "s" })); }
                if !other.is_empty() { parts.push(format!("change {}", other.join(", "))); }
                if parts.is_empty() { None } else { Some(format!("Press Apply to {}. (Nothing is wrong: these are just changes waiting to go on the keyboard.)", parts.join("; "))) }
            }
        }
    }

    /// Write the official fonts & graphics file again (fixes text that shows as empty boxes).
    fn repair_graphics(&mut self, ctx: &egui::Context) {
        self.start(ctx, "Repair fonts & graphics", move |log, prog, cancel| {
            firmware::ensure_tools(&mut |s| log(&s)).map_err(|e| e.to_string())?;
            let ui_file = firmware::official_ui_path().map_err(|e| e.to_string())?;
            let c = cancel.clone();
            firmware::flash(&ui_file, true, &mut |v| prog(v), &mut |s| log(s), &move || c.load(Ordering::Relaxed)).map_err(|e| e.to_string())?;
            firmware::mark_graphics_written();
            log("Waiting for the screen to come back…");
            firmware::wait_for_screen(Duration::from_secs(40));
            Ok("Fonts & graphics written. Text should show normally now.".into())
        });
    }

    /// Build (or take the official file) and install it: on the real keyboard, or on the emulator when Studio is set to
    /// talk to it or `try_emu` (the Screens page's "Try in emulator").
    fn install_firmware(&mut self, ctx: &egui::Context, official: bool, try_emu: bool) {
        let o = self.opts.clone();
        let to_emu = self.target_emu || try_emu;
        if to_emu { self.ensure_emu(ctx); }
        let emu = if to_emu { self.emu.as_ref().map(|e| e.handle()) } else { None };
        if to_emu && emu.is_none() { self.say("The emulator couldn't start: see the Emulator page."); self.page = Page::Emulator; return; }
        self.start(ctx, if official { "Restore official firmware" } else if to_emu { "Try in emulator" } else { "Apply to keyboard" }, move |log, prog, cancel| {
            let file = if official {
                firmware::official_path().map_err(|e| e.to_string())?
            } else {
                firmware::ensure_tools(&mut |s| log(&s)).map_err(|e| e.to_string())?;
                let off = firmware::official_path().map_err(|e| e.to_string())?;
                let out = paths::config_dir().join("firmware").join("nd104-custom.bin");
                log("Building your firmware…");
                let b = firmware::build(&off, &o, &out, &mut |s| log(s)).map_err(|e| e.to_string())?;
                log(&format!("Built: {} KB of new code.", b.patch_bytes / 1024));
                b.file
            };
            if let Some(h) = &emu {
                // target = emulator: install on the emulated screen instead of the real one (no DFU, nothing recorded)
                let bytes = std::fs::read(&file).map_err(|e| e.to_string())?;
                h.install_screen_firmware(&bytes, &mut |s| log(s))?;
                return Ok(if official { "Official firmware restored on the EMULATED screen (Emulator page).".into() } else { "Installed on the EMULATED screen: see the Emulator page. Your real keyboard wasn't touched.".into() });
            }
            if !firmware::find_dfu_util().is_some() {
                firmware::ensure_tools(&mut |s| log(&s)).map_err(|e| e.to_string())?;
            }
            if !firmware::graphics_written() {
                // the fonts and pictures live in a separate graphics file; a keyboard can come with a different set than
                // this firmware expects (text then shows as empty boxes), so the matching official one goes on first, once
                log("First install from this program: putting the matching fonts & graphics on the screen first (once, about 2 minutes)…");
                let ui_file = firmware::official_ui_path().map_err(|e| e.to_string())?;
                let c1 = cancel.clone();
                firmware::flash(&ui_file, true, &mut |v| prog(v), &mut |s| log(s), &move || c1.load(Ordering::Relaxed)).map_err(|e| e.to_string())?;
                firmware::mark_graphics_written();
                log("Fonts & graphics done. Waiting for the screen to come back…");
                firmware::wait_for_screen(Duration::from_secs(40));
            }
            let c2 = cancel.clone();
            firmware::flash(&file, false, &mut |v| prog(v), &mut |s| log(s), &move || c2.load(Ordering::Relaxed))
                .map_err(|e| e.to_string())?;
            log("Waiting for the screen to come back…");
            firmware::wait_for_screen(Duration::from_secs(40));
            if official {
                let _ = std::fs::remove_file(paths::installed_firmware_file());
            } else {
                firmware::record_installed(&o, &file);
            }
            Ok(if official { "Official firmware restored.".into() } else { "Installed! Your screens are on the keyboard.".into() })
        });
    }
}

fn engine_running() -> bool {
    std::fs::read_to_string(paths::heartbeat_file()).ok().and_then(|s| s.trim().parse::<u64>().ok())
        .map(|t| (chrono::Utc::now().timestamp() as u64).saturating_sub(t) < 45).unwrap_or(false)
}

/// The keyboard firmware the emulators run: the file picked on the Emulator page; else the official one, which
/// this program carries (written next to the settings the first time: a fresh install has no keyboard-firmware folder).
pub(crate) fn emu_keyboard_fw(cfg: &Config) -> Option<String> {
    let kb = cfg.str("emulator", "keyboard_fw", "");
    if !kb.is_empty() { return Some(kb); }
    if std::path::Path::new(&nd104_kbemu::fwpaths::stock()).exists() { return None; }   // (the emulator's own default)
    let f = paths::config_dir().join("firmware").join("keyboard-official.bin");
    if std::fs::metadata(&f).map(|m| m.len() as usize) .ok() != Some(nd104_core::kbfirmware::OFFICIAL.len()) {
        let _ = std::fs::create_dir_all(f.parent().unwrap());
        std::fs::write(&f, nd104_core::kbfirmware::OFFICIAL).ok()?;
    }
    Some(f.display().to_string())
}

/// The engine program sits next to this one.
fn engine_exe() -> std::path::PathBuf {
    let me = std::env::current_exe().unwrap_or_default();
    me.with_file_name(if cfg!(windows) { "nd104.exe" } else { "nd104" })
}

/// The Logs page.
#[derive(Default)]
struct LogView { source: u8, problems_only: bool, lines: Vec<String>, problems: usize, at: Option<Instant>, saved: Option<Result<std::path::PathBuf, String>> }

/// An update file being looked at / installed (opened by double-click, drag and drop, or the path box).
#[derive(Default)]
struct UpdState { file: Option<std::path::PathBuf>, checked: Option<Result<(String, String, Vec<String>, bool), String>>,
                  busy: bool, done: Option<Result<String, String>>, path_box: String,
                  picking: bool, no_picker: Option<String> }
static UPD: std::sync::Mutex<Option<UpdState>> = std::sync::Mutex::new(None);
fn upd<R>(f: impl FnOnce(&mut UpdState) -> R) -> R { let mut g = UPD.lock().unwrap(); f(g.get_or_insert_with(Default::default)) }

/// Look at an update file (signature, platform, hashes) in the background.
fn upd_open(p: std::path::PathBuf, ctx: &egui::Context) {
    upd(|u| { u.file = Some(p.clone()); u.checked = None; u.done = None; });
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let r = nd104_core::update::open(&p).map(|x| (x.manifest.version.clone(), x.manifest.notes.clone(), x.manifest.files.keys().cloned().collect(), x.is_newer()))
            .map_err(|e| e.to_string());
        upd(|u| if u.file.as_ref() == Some(&p) { u.checked = Some(r); });
        ctx.request_repaint();
    });
}

/// Looking for a new version on GitHub: how far it got.
#[derive(Clone, Default)]
enum Look { #[default] NotYet, Asking, UpToDate, Downloading(String, u8), Ready(String, std::path::PathBuf), NoFile(String, String), Failed(String) }
static LOOK: std::sync::Mutex<Look> = std::sync::Mutex::new(Look::NotYet);
fn look() -> Look { LOOK.lock().unwrap().clone() }

/// Ask GitHub for a newer version and download its update file for this system; the Setup page then offers to install it.
/// Runs on a thread of its own.
fn look_for_update(ctx: &egui::Context) {
    let set = |l: Look| { *LOOK.lock().unwrap() = l; ctx.request_repaint(); };
    {
        let mut g = LOOK.lock().unwrap();
        if matches!(*g, Look::Asking | Look::Downloading(..)) { return; }     // already at it
        *g = Look::Asking;
    }
    ctx.request_repaint();
    let r = nd104_core::release::latest().and_then(|r| {
        if !r.is_newer() { return Ok(Look::UpToDate); }
        let Some(a) = &r.asset else { return Ok(Look::NoFile(r.version, r.page)) };
        set(Look::Downloading(r.version.clone(), 0));
        let f = nd104_core::release::download(a, &nd104_core::release::downloads_dir(), &mut |p| set(Look::Downloading(r.version.clone(), p)))?;
        Ok(Look::Ready(r.version, f))
    });
    let l = r.unwrap_or_else(|e| Look::Failed(e.to_string()));
    match &l {
        Look::Ready(v, _) => nd104_core::log::studio(&format!("Update: {v} downloaded")),
        Look::NoFile(v, _) => nd104_core::log::studio(&format!("Update: {v} is out, without an update file for {}", nd104_core::update::platform())),
        Look::Failed(e) => nd104_core::log::studio(&format!("Update: {e}")),
        _ => {}
    }
    // show it, unless the user is busy with an update file of their own
    if let Look::Ready(_, f) = &l { if upd(|u| u.file.is_none() && u.done.is_none()) { upd_open(f.clone(), ctx); } }
    set(l);
}

/// This program's file. After an update Linux reports the replaced one (`<name>.old`), which would start the old version again.
fn studio_exe() -> std::io::Result<std::path::PathBuf> {
    let me = std::env::current_exe()?;
    Ok(if me.extension().is_some_and(|e| e == "old") { me.with_extension("") } else { me })
}

/// Stop the running engine (it answers "quit") so the new one can start.
fn stop_engine() {
    #[cfg(target_os = "linux")]
    {
        let unit = paths::config_dir().parent().map(|d| d.join("systemd/user/nd104.service"));
        if unit.map(|u| u.exists()).unwrap_or(false) { return; }   // the service restart handles it
    }
    let _ = nd104_core::remote::send("quit");
    for _ in 0..30 { if !engine_running() { break; } std::thread::sleep(Duration::from_millis(100)); }
}

/// Make sure the engine that runs is this Studio's own: an update swaps the files but the old engine keeps running
/// (James's 1.0.13 Studio still talked to a 1.0.11 engine), and an old copy elsewhere may be in Windows' start-up list.
fn engine_matches_studio() {
    let mine = engine_exe();
    let me = env!("CARGO_PKG_VERSION");
    #[cfg(windows)]
    {   // the start-up entry must start this folder's engine
        let key = r"Software\Microsoft\Windows\CurrentVersion\Run";
        if let Some(v) = nd104_core::winreg::get_str(key, "ND104") {
            if !v.to_lowercase().contains(&mine.display().to_string().to_lowercase()) {
                nd104_core::log::studio(&format!("start-up entry pointed at another engine ({v}); now this one"));
                let _ = set_autostart(true);
            }
        }
    }
    if !engine_running() || !mine.exists() { return; }
    let info = std::fs::read_to_string(paths::engine_info_file()).unwrap_or_default();
    let mut l = info.lines();
    let (ver, exe) = (l.next().unwrap_or("").trim().to_string(), l.next().unwrap_or("").trim().to_string());
    let same_exe = !exe.is_empty() && std::path::Path::new(&exe) == mine;
    if ver == me && same_exe { return; }
    nd104_core::log::studio(&format!("engine running is {} ({}); restarting it with this Studio's {me} ({})",
        if ver.is_empty() { "older than 1.0.14".into() } else { ver }, if exe.is_empty() { "unknown place".into() } else { exe }, mine.display()));
    if let Err(e) = nd104_core::remote::send("quit") { nd104_core::log::studio(&format!("couldn't ask the old engine to stop: {e}")); return; }
    std::thread::sleep(Duration::from_millis(800));
    match start_engine() { Ok(m) => nd104_core::log::studio(&m), Err(e) => nd104_core::log::studio(&format!("couldn't start the engine: {e}")) }
}

fn start_engine() -> Result<String, String> {
    let exe = engine_exe();
    if !exe.exists() { return Err(format!("The engine program wasn't found next to Studio ({}).", exe.display())); }
    #[cfg(target_os = "linux")]
    {
        let unit = paths::config_dir().parent().map(|d| d.join("systemd/user/nd104.service"));
        if unit.map(|u| u.exists()).unwrap_or(false) {
            let ok = std::process::Command::new("systemctl").args(["--user", "restart", "nd104"]).status().map(|s| s.success()).unwrap_or(false);
            if ok { return Ok("Engine restarted.".into()); }
        }
    }
    let mut c = std::process::Command::new(&exe);
    c.arg("daemon").stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000 | 0x0000_0008); }  // no window, detached
    c.spawn().map(|_| "Engine started.".into()).map_err(|e| e.to_string())
}

fn set_autostart(on: bool) -> Result<String, String> {
    let out = nd104_core::proc::command(engine_exe()).args(["autostart", if on { "on" } else { "off" }]).output().map_err(|e| e.to_string())?;
    if out.status.success() { Ok(String::from_utf8_lossy(&out.stdout).trim().to_string()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

/// A filled circle (drawn, so it never depends on a font having the glyph).
fn circle(ui: &mut egui::Ui, color: Color32, r: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(r * 2.0 + 2.0, r * 2.0 + 2.0), egui::Sense::click());
    ui.painter().circle_filled(rect.center(), r, color);
    resp
}

fn dot(ui: &mut egui::Ui, ok: bool, text: &str) {
    ui.horizontal(|ui| {
        circle(ui, if ok { GREEN } else { Color32::from_gray(90) }, 5.0);
        ui.label(text);
    });
}

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(text).size(26.0).strong().color(Color32::WHITE));
    ui.add_space(6.0);
}

// ---------------------------------------------------------------- look: the same Spotify-style dark theme as the Linux Studio
const BG: Color32 = Color32::from_rgb(0x0f, 0x0f, 0x10);
const SIDEBAR: Color32 = Color32::from_rgb(0x05, 0x05, 0x05);
const CARD: Color32 = Color32::from_rgb(0x18, 0x18, 0x18);
const CARD_EDGE: Color32 = Color32::from_rgb(0x24, 0x24, 0x24);
const FIELD: Color32 = Color32::from_rgb(0x12, 0x12, 0x12);
const BUTTON: Color32 = Color32::from_rgb(0x2a, 0x2a, 0x2a);
const TEXT: Color32 = Color32::from_rgb(0xe8, 0xe8, 0xe8);
const SUBTLE: Color32 = Color32::from_rgb(0xb3, 0xb3, 0xb3);

fn apply_theme(ctx: &egui::Context) {
    // always this dark look, whatever the computer's own light/dark setting (on a light Windows or Mac, egui would
    // otherwise switch to its light theme and only part of the style below would apply)
    ctx.set_theme(egui::ThemePreference::Dark);
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.window_stroke = egui::Stroke::new(1.0_f32, Color32::from_gray(0x33));
    v.extreme_bg_color = FIELD;                                   // text fields, progress-bar tracks
    v.faint_bg_color = CARD;
    v.code_bg_color = FIELD;
    v.hyperlink_color = GREEN;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = Color32::from_rgb(0x26, 0x3a, 0x2d);     // selected rows: a dark green tint
    v.selection.stroke = egui::Stroke::new(1.0_f32, Color32::WHITE);
    v.slider_trailing_fill = true;
    let pill = egui::CornerRadius::same(16);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = CARD;
    w.noninteractive.weak_bg_fill = CARD;
    w.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, CARD_EDGE);
    w.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, TEXT);
    w.noninteractive.corner_radius = egui::CornerRadius::same(12);
    for (wv, fill, edge) in [(&mut w.inactive, BUTTON, 0x33u8), (&mut w.hovered, Color32::from_gray(0x33), 0x44), (&mut w.active, Color32::from_gray(0x3a), 0x55), (&mut w.open, Color32::from_gray(0x33), 0x44)] {
        wv.bg_fill = fill;
        wv.weak_bg_fill = fill;
        wv.bg_stroke = egui::Stroke::new(1.0_f32, Color32::from_gray(edge));
        wv.fg_stroke = egui::Stroke::new(1.5_f32, Color32::WHITE);
        wv.corner_radius = pill;
        wv.expansion = 0.0;
    }
    ctx.set_visuals(v);
    ctx.style_mut(|st| {
        st.spacing.item_spacing = egui::vec2(8.0, 8.0);
        st.spacing.button_padding = egui::vec2(14.0, 6.0);
        st.spacing.interact_size.y = 30.0;
        st.spacing.slider_rail_height = 6.0;
        for (ts, size) in [(egui::TextStyle::Body, 14.0), (egui::TextStyle::Button, 14.0), (egui::TextStyle::Small, 11.5)] {
            if let Some(f) = st.text_styles.get_mut(&ts) { f.size = size; }
        }
    });
}

/// The green "do it" button (black bold text), like the Linux Studio's primary buttons.
fn primary(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_string()).strong().color(Color32::from_rgb(0x0b, 0x0b, 0x0b))).fill(GREEN).stroke(egui::Stroke::NONE)
}

fn green_bar(v: f32) -> egui::ProgressBar { egui::ProgressBar::new(v).fill(GREEN).corner_radius(5.0) }

fn card(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new().fill(CARD).stroke(egui::Stroke::new(1.0_f32, CARD_EDGE)).corner_radius(12.0).inner_margin(egui::Margin::symmetric(16, 14)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(title).size(15.0).strong().color(Color32::WHITE));
        ui.add_space(4.0);
        add(ui);
    });
    ui.add_space(10.0);
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        if self.page != Page::Controls { self.listen = None; self.knob_mode_at = None; }
        if let Some(l) = &mut self.listen { l.take_keys(raw); }
        if let Some(t) = &self.tour {   // the tour's scrolling: the mouse over the page, the wheel turning
            if let Some(st) = tour_steps(&self.opts.order).get(t.step) {
                if t.at >= st.hold && t.at < st.hold + st.scroll {
                    raw.events.push(egui::Event::PointerMoved(egui::pos2(660.0, 520.0)));
                    raw.events.push(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -st.speed), modifiers: Default::default() });
                }
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if device::emu::target_is_showcase() { let _ = device::emu::set_target_showcase(false); }   // (showcase closes with Studio)
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        {   // the showcase (every screen, for recording) is got ready in the background as soon as Studio opens
            static PREP: std::sync::Once = std::sync::Once::new();
            PREP.call_once(|| self.show_prepare());
        }
        // it runs while its page is open (or while it records), paused otherwise
        if self.page == Page::Showcase && !self.show_running() { self.show_start(); }
        if self.page != Page::Showcase && self.show_running() && !self.show_recording() { self.show_stop(); }
        {   // an update file: given on the command line (double-click) once, or dropped on the window
            static ARG: std::sync::Once = std::sync::Once::new();
            ARG.call_once(|| {
                if let Some(a) = std::env::args().nth(1).filter(|a| a.to_lowercase().ends_with(&format!(".{}", nd104_core::update::EXT))) {
                    upd_open(std::path::PathBuf::from(a), ctx); self.page = Page::Setup;
                }
            });
            let dropped: Vec<std::path::PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
            if let Some(p) = dropped.into_iter().find(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(nd104_core::update::EXT))) {
                upd_open(p, ctx); self.page = Page::Setup;
            }
        }
        if let Some(mut t) = self.tour.take() {   // ND104_TOUR: one picture a frame (tour-00001.png ...), then close
            let steps = tour_steps(&self.opts.order);
            if let Some(img) = ctx.input(|inp| inp.raw.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None })) {
                let [w, h] = img.size;
                let px: Vec<u8> = img.pixels.iter().flat_map(|c| [c.r(), c.g(), c.b()]).collect();
                t.saved += 1;
                let _ = image::RgbImage::from_raw(w as u32, h as u32, px).map(|im| im.save(t.dir.join(format!("tour-{:05}.png", t.saved))));
                t.at += 1;
                if let Some(st) = steps.get(t.step) { if t.at >= st.hold + st.scroll + st.tail { t.step += 1; t.at = 0; } }
            }
            match steps.get(t.step) {
                None => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                Some(st) => {
                    self.page = st.page;
                    if let Some(i) = st.screen { self.sel_screen = i; self.scr.user_at = Some(Instant::now()); }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                }
            }
            self.tour = Some(t);
            ctx.request_repaint();
        }
        if let Some((dir, i, waited)) = self.shots.clone() {
            let got = ctx.input(|inp| inp.raw.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
            if let Some(img) = got {
                let [w, h] = img.size;
                let px: Vec<u8> = img.pixels.iter().flat_map(|c| [c.r(), c.g(), c.b()]).collect();
                let _ = image::RgbImage::from_raw(w as u32, h as u32, px).map(|im| im.save(dir.join(format!("studio-{i}.png"))));
                if i + 1 >= PAGES.len() { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
                self.shots = Some((dir, i + 1, 0));
            } else if waited == std::env::var("ND104_SHOTS_WAIT").ok().and_then(|v| v.parse().ok()).unwrap_or(40) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                self.shots = Some((dir, i, waited + 1));
            } else {
                self.page = PAGES[i.min(PAGES.len() - 1)].0;
                self.shots = Some((dir, i, waited + 1));
            }
            ctx.request_repaint();
        }
        egui::SidePanel::left("nav").exact_width(214.0).resizable(false)
            .frame(egui::Frame::new().fill(SIDEBAR).inner_margin(egui::Margin { left: 8, right: 8, top: 0, bottom: 6 }))
            .show(ctx, |ui| {
            ui.add_space(18.0);
            ui.label(RichText::new(format!("  {APP_NAME}")).size(16.0).strong().color(Color32::WHITE));
            ui.label(RichText::new("   Keyboard & screen").color(Color32::from_gray(0x6a)));
            ui.add_space(14.0);
            // same buttons as always; if the window is too short for all of them they get a little
            // shorter (never below 28 px) instead of running into the status lights at the bottom
            let footer = 4.0 * (ui.spacing().interact_size.y + ui.spacing().item_spacing.y) + 14.0;
            let room = (ui.available_height() - footer).max(80.0);
            let btn_h = (room / PAGES.len() as f32 - ui.spacing().item_spacing.y).clamp(28.0, 36.0);
            egui::ScrollArea::vertical().id_salt("nav_pages").max_height(room)
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded).auto_shrink([false, true]).show(ui, |ui| {
            for (pg, label) in PAGES {
                let on = self.page == pg;
                let b = egui::Button::new(RichText::new(format!("  {label}")).size(14.0).color(if on { Color32::WHITE } else { SUBTLE }))
                    .fill(if on { Color32::from_gray(0x1f) } else { Color32::TRANSPARENT })
                    .stroke(egui::Stroke::NONE).corner_radius(8.0).min_size(egui::vec2(198.0, btn_h));
                let r = ui.add(b);
                if r.clicked() { self.page = pg; }
            }
            });
            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                ui.add_space(8.0);
                let s = self.status.lock().unwrap().clone();
                ui.label(RichText::new(format!("v{}", env!("CARGO_PKG_VERSION"))).weak());
                dot(ui, s.engine, "Engine");
                dot(ui, s.screen || s.dfu, if s.dfu { "Screen (update mode)" } else { "Screen" });
                dot(ui, s.keyboard, "Keyboard");
            });
        });

        // job panel
        let mut clear_job = false;
        if let Some(job) = self.job.clone() {
            egui::TopBottomPanel::bottom("job").show(ctx, |ui| {
                let j = job.lock().unwrap();
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&j.title).strong());
                    match &j.done {
                        None => { ui.spinner(); if ui.button("Cancel").clicked() { self.cancel.store(true, Ordering::Relaxed); } }
                        Some(Ok(m)) => { ui.colored_label(GREEN, format!("✅ {m}")); if ui.button("Close").clicked() { clear_job = true; } }
                        Some(Err(e)) => { ui.colored_label(RED, format!("✗ {e}")); if ui.button("Close").clicked() { clear_job = true; } }
                    }
                });
                if let Some(pr) = j.progress { ui.add(green_bar(pr as f32 / 100.0).show_percentage()); }
                if let Some(l) = j.lines.last() { ui.label(RichText::new(l).weak()); }
                ui.add_space(6.0);
            });
        }
        if clear_job { self.job = None; }
        if let Some((m, t)) = &self.toast {
            if t.elapsed() < Duration::from_secs(5) {
                egui::TopBottomPanel::top("toast").show(ctx, |ui| { ui.colored_label(AMBER, m); });
                ctx.request_repaint_after(Duration::from_millis(500));
            }
        }

        self.update_banner(ctx);
        self.driver_banner(ctx);

        if self.page != Page::Screens {
            self.scr.follow_on.store(false, Ordering::Relaxed);
            if self.scr.live_mine && self.page != Page::Live { self.live.on.store(false, Ordering::Relaxed); self.scr.live_mine = false; }
        }
        if self.page == Page::Emulator || self.target_emu { self.ensure_emu(ctx); }
        if self.page == Page::Emulator {
            let mut want = None;
            let mut inst: Option<bool> = None;
            let mut go_show = false;
            let busy = self.busy();
            let target_emu = self.target_emu;
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Emulator").size(22.0).strong().color(Color32::WHITE));
                    ui.add_space(16.0);
                    ui.label(RichText::new("Studio talks to:").color(SUBTLE));
                    if ui.add(egui::Button::selectable(!target_emu, "⌨  Real keyboard")).on_hover_text("Studio and the engine talk to the keyboard on your desk").clicked() && target_emu { want = Some(false); }
                    if ui.add(egui::Button::selectable(target_emu, "💻  This emulator")).on_hover_text("Studio and the engine talk to the emulated keyboard + screen below instead: Apply, Restore, live data and settings all go here, the real keyboard isn't touched").clicked() && !target_emu { want = Some(true); }
                    ui.add_space(16.0);
                    if ui.add(egui::Button::new("🎬  Every screen at once: Showcase")).on_hover_text("A separate emulator, just the screen, with EVERY screen and clock face already on it, ready to record").clicked() { go_show = true; }
                    if ui.add_enabled(!busy, primary("⬆  Install my screens")).on_hover_text("Build your screens (the Screens page selection) and install them on this emulated screen, in one click").clicked() { inst = Some(false); }
                    if ui.add_enabled(!busy, egui::Button::new("↺  Original firmware")).on_hover_text("Put the original screen firmware back on this emulated screen").clicked() { inst = Some(true); }
                });
                ui.add_space(4.0);
                if let Some(emu) = self.emu.as_mut() {
                    emu.ui(ui);
                } else if let Some(err) = self.emu_err.clone() {
                    let mut retry = false;
                    card(ui, "The emulator needs the official keyboard firmware", |ui| {
                        ui.label(&err);
                        ui.label("It runs the official keyboard firmware file, VN001_314A108_1V0_RGB_TYPE1_20260710.bin (V3.0.14), \
                                  from the official ND104 download page. The screen firmware is already included with this program.");
                        ui.horizontal(|ui| {
                            ui.label("File:");
                            ui.add(egui::TextEdit::singleline(&mut self.emu_fw_input).desired_width(460.0).hint_text("/path/to/VN001_314A108_1V0_RGB_TYPE1_20260710.bin"));
                            if ui.add(primary("Use this file")).clicked() { retry = true; }
                        });
                    });
                    if retry {
                        self.cfg.set("emulator", "keyboard_fw", self.emu_fw_input.trim().to_string());
                        self.save_cfg();
                        self.emu_err = None;
                    }
                }
            });
            if let Some(w) = want { self.set_target(ctx, w); }
            if let Some(official) = inst { self.install_firmware(ctx, official, true); }
            if go_show { self.page = Page::Showcase; }
            return;
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(ui.available_width().min(980.0));
                match self.page {
                    Page::Overview => self.overview(ui, ctx),
                    Page::Screens => self.screens(ui, ctx),
                    Page::Live => self.live_page(ui, ctx),
                    Page::Setup => self.setup(ui, ctx),
                    Page::Controls => self.controls(ui, ctx),
                    Page::Keyboard => self.keyboard(ui),
                    Page::Effects => self.effects_page(ui, ctx),
                    Page::Backups => self.backups(ui),
                    Page::Diagnostics => self.diagnostics(ui),
                    Page::Logs => self.logs_page(ui),
                    Page::Firmware => self.firmware_page(ui, ctx),
                    Page::Emulator => {}
                    Page::Showcase => self.showcase_page(ui, ctx),
                }
            });
        });
    }
}

fn pictures_dir() -> std::path::PathBuf {
    let base = directories::UserDirs::new().and_then(|u| u.picture_dir().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| paths::config_dir());
    let d = base.join("ND104 Studio");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn stamp() -> String { chrono::Local::now().format("%Y-%m-%d %H.%M.%S").to_string() }

/// Frames (with the time each arrived) to an animated GIF, 2x size so it's crisp when shared.
fn save_gif(frames: Vec<(image::RgbImage, Instant)>, path: std::path::PathBuf) -> Result<String, String> {
    use image::codecs::gif::{GifEncoder, Repeat};
    let f = std::fs::File::create(&path).map_err(|e| e.to_string())?;
    let mut enc = GifEncoder::new_with_speed(f, 10);
    enc.set_repeat(Repeat::Infinite).map_err(|e| e.to_string())?;
    for (i, (img, t)) in frames.iter().enumerate() {
        let next = frames.get(i + 1).map(|n| n.1).unwrap_or(*t + Duration::from_millis(1000));
        let ms = next.duration_since(*t).as_millis().clamp(60, 10_000) as u32;
        let big = image::imageops::resize(img, img.width() * 2, img.height() * 2, image::imageops::FilterType::Nearest);
        let rgba = image::DynamicImage::ImageRgb8(big).to_rgba8();
        enc.encode_frame(image::Frame::from_parts(rgba, 0, 0, image::Delay::from_numer_denom_ms(ms, 1))).map_err(|e| e.to_string())?;
    }
    Ok(format!("Saved {} ({} pictures)", path.display(), frames.len()))
}

// ---------------------------------------------------------------- pages
impl App {
    fn live_page(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        heading(ui, "Live view");
        ui.label("See what the keyboard's screen shows, save pixel-perfect screenshots, or record a GIF to share. \
                  The keyboard's USB link is slow, so this is a slow mirror (about a picture a second on still screens, \
                  slower for the visualizer and games). For smooth video, film the keyboard with a phone.");
        ui.add_space(6.0);
        // remote control: drive the keyboard screen from here, like the real knob
        let mut cmd: Option<String> = None;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Remote").strong());
            for (label, c) in [("◀ Screen", "prev"), ("⟲ Turn", "left"), ("Press", "press"), ("Turn ⟳", "right"), ("Screen ▶", "next")] {
                if ui.button(label).clicked() { cmd = Some(c.into()); }
            }
            egui::ComboBox::from_id_salt("goto").selected_text("Go to screen…").show_ui(ui, |ui| {
                for (key, label, _, _) in SCREENS.iter() {
                    if ui.selectable_label(false, *label).clicked() { cmd = Some(format!("goto {key}")); }
                }
            });
        });
        if let Some(c) = cmd {
            match nd104_core::remote::send(&c) {
                Ok(r) if r.starts_with("err") => self.say(format!("Remote: {}", r.trim_start_matches("err:").trim())),
                Ok(_) => {}
                Err(e) => self.say(format!("Remote: {e}")),
            }
        }
        ui.add_space(4.0);
        let on = self.live.on.load(Ordering::Relaxed);
        ui.horizontal(|ui| {
            let label = if on { "Stop live view" } else { "Start live view" };
            if ui.add(primary(label).min_size(egui::vec2(150.0, 32.0))).clicked() {
                self.live.on.store(!on, Ordering::Relaxed);
                if !on && !self.live.thread { self.start_live_thread(ctx); }
            }
            let have = self.live.frame.lock().unwrap().is_some();
            if ui.add_enabled(have, egui::Button::new("Save screenshot")).clicked() {
                let img = self.live.frame.lock().unwrap().as_ref().map(|f| f.0.clone());
                if let Some(img) = img {
                    let big = image::imageops::resize(&img, 640, 344, image::imageops::FilterType::Nearest);
                    let path = pictures_dir().join(format!("ND104 {}.png", stamp()));
                    self.say(match big.save(&path) { Ok(()) => format!("Saved {}", path.display()), Err(e) => e.to_string() });
                }
            }
            match self.live.recording.as_ref().map(|r| r.len()) {
                None => if ui.add_enabled(on, egui::Button::new("⏺ Record GIF")).clicked() { self.live.recording = Some(Vec::new()); },
                Some(n) => if ui.button(RichText::new(format!("⏹ Stop and save ({n})")).color(RED)).clicked() {
                    let frames = self.live.recording.take().unwrap_or_default();
                    if frames.is_empty() { self.say("Nothing recorded yet."); } else {
                        let path = pictures_dir().join(format!("ND104 {}.gif", stamp()));
                        self.start(ctx, "Saving GIF", move |_, _, _| save_gif(frames, path));
                    }
                },
            }
            if ui.button("Open folder").clicked() { let _ = open::that(pictures_dir()); }
        });
        ui.label(RichText::new(self.live.status.lock().unwrap().clone()).weak());
        ui.add_space(6.0);
        let latest = self.live.frame.lock().unwrap().as_ref().map(|f| f.1).unwrap_or(0);
        if latest != self.live.shown {
            self.live.shown = latest;
            if let Some((img, _)) = self.live.frame.lock().unwrap().as_ref() {
                let ci = egui::ColorImage::from_rgb([img.width() as usize, img.height() as usize], img.as_raw());
                self.live.tex = Some(ctx.load_texture("live", ci, egui::TextureOptions::NEAREST));
                if let Some(rec) = self.live.recording.as_mut() { rec.push((img.clone(), Instant::now())); }
            }
        }
        let (rect, _) = ui.allocate_exact_size(egui::vec2(660.0, 364.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 14.0, Color32::from_gray(30));
        let inner = egui::Rect::from_center_size(rect.center(), egui::vec2(640.0, 344.0));
        match &self.live.tex {
            Some(t) => { egui::Image::new(t).paint_at(ui, inner); }
            None => { ui.painter().text(inner.center(), egui::Align2::CENTER_CENTER, if on { "Waiting for the first picture…" } else { "Press Start live view" },
                                        egui::FontId::proportional(16.0), Color32::GRAY); }
        }
        if on { ctx.request_repaint_after(Duration::from_millis(100)); }
    }

    fn start_live_thread(&mut self, ctx: &egui::Context) {
        self.live.thread = true;
        let (on, frame, status, ctx) = (self.live.on.clone(), self.live.frame.clone(), self.live.status.clone(), ctx.clone());
        std::thread::spawn(move || {
            let mut seq = 0u64;
            let mut times: std::collections::VecDeque<Instant> = Default::default();
            let mut was_on = false;
            loop {
                if !on.load(Ordering::Relaxed) {
                    if was_on { if let Ok(scr) = device::Device::screen() { p::capture_done(&scr); } *status.lock().unwrap() = "Stopped.".into(); was_on = false; ctx.request_repaint(); }
                    std::thread::sleep(Duration::from_millis(200));
                    continue;
                }
                was_on = true;
                if nd104_core::remote::send("busy").map(|r| r == "ok 1").unwrap_or(false) { std::thread::sleep(Duration::from_millis(300)); continue; }   // the screen is animating: wait, then show the result
                let r = device::Device::screen().map_err(|e| anyhow::anyhow!(e.to_string())).and_then(|scr| p::capture(&scr));
                match r {
                    Ok(img) => {
                        seq += 1;
                        *frame.lock().unwrap() = Some((img, seq));
                        times.push_back(Instant::now());
                        while times.len() > 6 { times.pop_front(); }
                        let rate = if times.len() > 1 { (times.len() - 1) as f32 / times.back().unwrap().duration_since(*times.front().unwrap()).as_secs_f32().max(0.01) } else { 0.0 };
                        *status.lock().unwrap() = format!("Live · {rate:.1} pictures a second");
                    }
                    Err(e) => { *status.lock().unwrap() = format!("Can't get a picture: {e}"); std::thread::sleep(Duration::from_millis(1200)); }
                }
                ctx.request_repaint();
            }
        });
    }

    /// "A new version is ready" above every page but Setup, which shows the update itself.
    fn update_banner(&mut self, ctx: &egui::Context) {
        let (ver, page) = match look() { Look::Ready(v, _) => (v, None), Look::NoFile(v, p) => (v, Some(p)), _ => return };
        if self.page == Page::Setup || self.update_later.as_ref() == Some(&ver) || upd(|u| u.done.is_some()) { return; }
        egui::TopBottomPanel::top("new_version").show(ctx, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.colored_label(GREEN, if page.is_none() { format!("ND104 Studio {ver} is downloaded and ready to install.") } else { format!("ND104 Studio {ver} is out.") });
                match &page {
                    None => if ui.add(primary("See and install")).clicked() { self.page = Page::Setup; },
                    Some(p) => if ui.add(primary("Open the download page")).clicked() { let _ = open::that(p); },
                }
                if ui.button("Later").clicked() { self.update_later = Some(ver.clone()); }
            });
            ui.add_space(6.0);
        });
    }

    /// Windows: the keyboard or screen is in update mode and Windows has no driver for it. Installs reach this by
    /// themselves; the banner is for when the Windows prompt was refused, or update mode was started by its keys.
    fn driver_banner(&mut self, ctx: &egui::Context) {
        let installed = self.driver_msg.lock().unwrap().take_if(|r| r.is_ok()).is_some();
        if installed { self.say("USB driver installed."); }
        let Some(pid) = self.status.lock().unwrap().no_driver else { return };
        if firmware::installing_driver() { return; }
        let what = if pid == firmware::KB_DFU_PID { "the keyboard" } else { "the screen" };
        egui::TopBottomPanel::top("no_driver").show(ctx, |ui| {
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(AMBER, format!("Windows has no USB driver for {what}'s update mode yet, so firmware can't be installed."));
                if ui.add(primary("Install USB driver")).on_hover_text("Sets up the driver that comes with Windows. Click Yes when Windows asks.").clicked() {
                    let (msg, ctx) = (self.driver_msg.clone(), ctx.clone());
                    std::thread::spawn(move || {
                        let mut last = String::new();
                        let ok = firmware::auto_driver(pid, what, &mut |s| last = s.to_string());
                        *msg.lock().unwrap() = Some(if ok { Ok(()) } else { Err(last) });
                        ctx.request_repaint();
                    });
                }
            });
            if let Some(Err(m)) = &*self.driver_msg.lock().unwrap() { ui.label(RichText::new(m).weak()); }
            ui.add_space(6.0);
        });
    }

    fn overview(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        heading(ui, "Overview");
        let s = self.status.lock().unwrap().clone();
        card(ui, "Your keyboard", |ui| {
            dot(ui, s.keyboard, if s.keyboard { "Keyboard connected" } else { "Keyboard not found: plug it in with the USB cable" });
            dot(ui, s.screen || s.dfu, if s.dfu { "Screen is in update mode (Fn + F13)" } else if s.screen { "Screen connected" } else { "Screen not found" });
            dot(ui, s.engine, if s.engine { "Engine running: it keeps the time, weather, music and screens up to date" } else { "Engine not running" });
            if !s.keyboard && s.checked && cfg!(target_os = "linux") {
                ui.label(RichText::new("On Linux, install the device rules once (see Diagnostics) so the app may talk to the keyboard.").weak());
            }
        });
        let pend = self.pending();
        card(ui, "Screens", |ui| {
            let on: Vec<&str> = self.opts.order.iter().filter_map(|k| SCREENS.iter().find(|s| s.0 == k))
                .filter(|s| self.opts.on(s.2)).map(|s| s.1).collect();
            ui.label(format!("{} screens on: {}", on.len(), on.join(" · ")));
            match &pend {
                Some(m) => { ui.colored_label(AMBER, m); }
                None => { ui.colored_label(GREEN, "✅ The keyboard is up to date."); }
            }
        });
        let mut action = None;
        card(ui, "Engine", |ui| {
            ui.horizontal(|ui| {
                if ui.button(if s.engine { "Restart engine" } else { "Start engine" }).clicked() { action = Some(0); }
                if ui.button("Start with my computer").clicked() { action = Some(1); }
                if ui.button("Don't start with my computer").clicked() { action = Some(2); }
            });
        });
        match action {
            Some(0) => { let r = start_engine(); self.say(r.unwrap_or_else(|e| e)); }
            Some(n) => { let r = set_autostart(n == 1); self.say(r.unwrap_or_else(|e| e)); }
            None => {}
        }
        let _ = ctx;
    }

    /// "Apply to keyboard" / "Try in emulator", and what's waiting to be applied.
    fn apply_row(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let pend = self.pending();
        ui.horizontal(|ui| {
            let to_kb = if self.target_emu { "Apply to emulator" } else { "Apply to keyboard" };
            let b = ui.add_enabled(!self.busy(), primary(to_kb).min_size(egui::vec2(170.0, 32.0)))
                .on_hover_text(if self.target_emu { "Studio is set to talk to the emulator (Emulator page): this installs there" } else { "Build and install on your real keyboard's screen" });
            let t = ui.add_enabled(!self.busy() && !self.target_emu, egui::Button::new("💻  Try in emulator").min_size(egui::vec2(150.0, 32.0)))
                .on_hover_text("Build the same firmware and install it on the emulated keyboard's screen instead, to test it first. Your real keyboard isn't touched.");
            match &pend { Some(m) => ui.colored_label(AMBER, m), None => ui.colored_label(GREEN, "✅ Up to date") };
            if b.clicked() { self.install_firmware(ctx, false, false); }
            if t.clicked() { self.install_firmware(ctx, false, true); self.page = Page::Emulator; }
        });
    }

    fn screens(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        heading(ui, "Screens");
        ui.label(RichText::new("Drag to set the order the knob goes through, tick what's on, and click a screen to set it up. \
                                Order, look and on/off are part of the firmware: press Apply to put them on the keyboard.").color(SUBTLE));
        ui.add_space(8.0);
        let mut changed = false;
        // ---- look + Apply (one row, like the Linux Studio)
        ui.horizontal_wrapped(|ui| {
            ui.label("Theme");
            egui::ComboBox::from_id_salt("theme").width(80.0).selected_text(&self.opts.theme).show_ui(ui, |ui| {
                changed |= ui.selectable_value(&mut self.opts.theme, "dark".into(), "dark").changed();
                changed |= ui.selectable_value(&mut self.opts.theme, "light".into(), "light").changed();
            });
            ui.label("Temperature");
            egui::ComboBox::from_id_salt("units").width(60.0).selected_text(format!("°{}", self.opts.units)).show_ui(ui, |ui| {
                changed |= ui.selectable_value(&mut self.opts.units, "F".into(), "°F").changed();
                changed |= ui.selectable_value(&mut self.opts.units, "C".into(), "°C").changed();
            });
            ui.label("Clock");
            egui::ComboBox::from_id_salt("clock").width(90.0).selected_text(format!("{}-hour", self.opts.clock)).show_ui(ui, |ui| {
                changed |= ui.selectable_value(&mut self.opts.clock, "12".into(), "12-hour").changed();
                changed |= ui.selectable_value(&mut self.opts.clock, "24".into(), "24-hour").changed();
            });
            // one accent colour for every drawn screen (no install: the engine applies it at once)
            const ACCENTS: [(&str, &str); 8] = [("Purple", "#A78BFA"), ("Green", "#22C55E"), ("Blue", "#38BDF8"), ("Pink", "#F472B6"),
                ("Orange", "#FB923C"), ("Teal", "#2DD4BF"), ("Red", "#F87171"), ("Gold", "#FACC15")];
            let cur = self.cfg.str("firmware", "accent", "#A78BFA").to_uppercase();
            let name = ACCENTS.iter().find(|a| a.1 == cur).map(|a| a.0).unwrap_or("Purple");
            // the keyboard's own Settings can pick a colour of its own ("Match clock" follows the clock face): show that
            let own = self.scr.space.lock().unwrap().accent.filter(|a| a.0 == 127).map(|a| a.1);
            let shown = match own { Some(c) => RichText::new("■ Keyboard's").color(Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)), None => RichText::new(name) };
            ui.label("Accent");
            egui::ComboBox::from_id_salt("accent").width(if own.is_some() { 118.0 } else { 90.0 }).selected_text(shown).show_ui(ui, |ui| {
                for (n, h) in ACCENTS {
                    let c = u32::from_str_radix(&h[1..], 16).unwrap_or(0);
                    let txt = RichText::new(format!("■ {n}")).color(Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8));
                    if ui.selectable_label(cur == h, txt).clicked() { self.cfg.set("firmware", "accent", h); self.save_cfg(); }
                }
            }).response.on_hover_text(if own.is_some() { "The keyboard's own Settings picked this colour (Match clock follows the clock face). Pick one here to use it instead: changes at once, no install." }
                                      else { "The accent colour of all the drawn screens. Changes at once, no install." });
            for (k, label) in [("forecast", "7-day forecast"), ("hide_volume", "Hide knob pop-ups")] {
                let mut v = self.opts.on(k);
                if ui.checkbox(&mut v, label).changed() { self.opts.features.insert(k.into(), v); changed = true; }
            }
        });
        ui.add_space(4.0);
        self.apply_row(ui, ctx);
        ui.add_space(4.0);
        self.screen_space(ui, ctx);
        ui.add_space(10.0);

        // ---- follow the keyboard: which screen it shows (asked of the engine every 1.5 s while Screens is open)
        self.scr.follow_on.store(self.scr.follow, Ordering::Relaxed);
        if self.scr.follow && !self.scr.follow_thread {
            self.scr.follow_thread = true;
            let (on, page, ctx2) = (self.scr.follow_on.clone(), self.scr.kb_page.clone(), ctx.clone());
            std::thread::spawn(move || loop {
                if on.load(Ordering::Relaxed) {
                    let now = nd104_core::remote::send("page").ok().and_then(|r| r.strip_prefix("ok ").map(String::from));
                    let mut p = page.lock().unwrap();
                    if *p != now { *p = now; ctx2.request_repaint(); }
                }
                std::thread::sleep(Duration::from_millis(1500));
            });
        }
        if self.scr.follow && self.scr.user_at.map(|t| t.elapsed() > Duration::from_secs(4)).unwrap_or(true) {
            let kb = self.scr.kb_page.lock().unwrap().clone();
            if kb.is_some() && kb != self.scr.followed {
                if let Some(i) = kb.as_ref().and_then(|k| self.opts.order.iter().position(|o| o == k)) { self.sel_screen = i; }
                self.scr.followed = kb;
            }
        }

        let mut remote: Option<String> = None;
        ui.horizontal_top(|ui| {
            // ---- left: the screens, in knob order
            ui.vertical(|ui| {
                ui.set_width(230.0);
                let n = self.opts.order.len();
                let mut rows = Vec::with_capacity(n);
                let mut drop_at: Option<usize> = None;
                let pointer = ui.ctx().pointer_interact_pos();
                for i in 0..n {
                    let key = self.opts.order[i].clone();
                    let Some(sc) = SCREENS.iter().find(|s| s.0 == key) else { rows.push(egui::Rect::NOTHING); continue };
                    let sel = self.sel_screen == i;
                    let fr = egui::Frame::new().fill(if sel { Color32::from_gray(0x26) } else { Color32::TRANSPARENT })
                        .corner_radius(6.0).inner_margin(egui::Margin::symmetric(6, 3));
                    let r = fr.show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            // grip: two columns of three dots (drawn, so it never depends on the font)
                            let (gr, h) = ui.allocate_exact_size(egui::vec2(12.0, 18.0), egui::Sense::drag());
                            for cx in [gr.left() + 3.0, gr.left() + 9.0] { for cy in [-5.0, 0.0, 5.0] {
                                ui.painter().circle_filled(egui::pos2(cx, gr.center().y + cy), 1.6, SUBTLE);
                            } }
                            let h = h.on_hover_cursor(egui::CursorIcon::Grab).on_hover_text("Drag to reorder");
                            if h.drag_started() { self.scr.drag_from = Some(i); }
                            let mut on = self.opts.on(sc.2);
                            if ui.checkbox(&mut on, "").on_hover_text("On / off").changed() { self.opts.features.insert(sc.2.into(), on); changed = true; }
                            let txt = if on { RichText::new(sc.1).color(Color32::WHITE) } else { RichText::new(sc.1).color(Color32::from_gray(0x77)) };
                            let size = self.cost_of(sc.2);
                            // the name is the click target (nothing laid over the row, so the tick box keeps its clicks)
                            let l = ui.add(egui::Button::new(txt).frame(false).min_size(egui::vec2((ui.available_width() - match &size { Some(t) => 7.0 * t.len() as f32, None => 0.0 }).max(0.0), 0.0)))
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            if let Some(sz) = size {
                                let col = if sz.contains("won't fit") { RED } else { SUBTLE };
                                ui.label(RichText::new(sz).size(11.0).color(col))
                                    .on_hover_text(if on { "Program space unticking this screen would free (code it shares with other ticked screens stays)" }
                                                   else { "Program space ticking this screen would add, and what would be left free after" })
                                    .on_hover_text(if on { String::new() } else { self.gfx_left_after(sc.2) });
                            }
                            if l.clicked() { self.sel_screen = i; self.scr.user_at = Some(Instant::now()); }
                        });
                    }).response;
                    rows.push(r.rect);
                }
                // dragging: a line shows where it lands; letting go moves it there
                if let (Some(from), Some(p)) = (self.scr.drag_from, pointer) {
                    let to = rows.iter().position(|r| p.y < r.center().y).unwrap_or(n);
                    let y = if to < n { rows[to].top() - 1.0 } else { rows.last().map(|r| r.bottom() + 1.0).unwrap_or(0.0) };
                    let x = rows.first().map(|r| r.x_range()).unwrap_or(egui::Rangef::new(0.0, 230.0));
                    ui.painter().hline(x, y, egui::Stroke::new(2.0_f32, GREEN));
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    if ui.input(|i| i.pointer.any_released()) { drop_at = Some(to); }
                    let _ = from;
                }
                if let (Some(from), Some(to)) = (self.scr.drag_from, drop_at) {
                    self.scr.drag_from = None;
                    let to = if to > from { to - 1 } else { to };
                    if to != from && from < n {
                        let sel_key = self.opts.order.get(self.sel_screen).cloned();
                        let k = self.opts.order.remove(from);
                        self.opts.order.insert(to.min(self.opts.order.len()), k);
                        if let Some(sk) = sel_key { self.sel_screen = self.opts.order.iter().position(|o| *o == sk).unwrap_or(0); }
                        changed = true;
                    }
                }
                if !ui.input(|i| i.pointer.any_down()) && drop_at.is_none() { self.scr.drag_from = None; }
                self.scr.rows = rows;
                ui.add_space(4.0);
                ui.label(RichText::new("Drag the dots to reorder · tick = on").color(SUBTLE));
            });
            ui.add_space(14.0);

            // ---- right: the keyboard screen, the remote, and this screen's own settings
            let right_w = ui.available_width().max(360.0);
            ui.vertical(|ui| {
                ui.set_max_width(right_w);
                let latest = self.live.frame.lock().unwrap().as_ref().map(|f| f.1).unwrap_or(0);
                if latest != self.live.shown {
                    self.live.shown = latest;
                    if let Some((img, _)) = self.live.frame.lock().unwrap().as_ref() {
                        let ci = egui::ColorImage::from_rgb([img.width() as usize, img.height() as usize], img.as_raw());
                        self.live.tex = Some(ctx.load_texture("live", ci, egui::TextureOptions::NEAREST));
                    }
                }
                // the screen is 320x172: shown pixel for pixel inside a dark bezel
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(332.0, 184.0), egui::Sense::click());
                ui.painter().rect_filled(rect, 8.0, Color32::from_gray(0x2b));
                let inner = egui::Rect::from_center_size(rect.center(), egui::vec2(320.0, 172.0));
                ui.painter().rect_filled(inner, 2.0, Color32::BLACK);
                match (&self.live.tex, self.scr.live) {
                    (Some(t), true) => { egui::Image::new(t).paint_at(ui, inner); }
                    _ => { ui.painter().text(inner.center(), egui::Align2::CENTER_CENTER, if self.scr.live { "Waiting for the keyboard…" } else { "Live is off" },
                                             egui::FontId::proportional(14.0), Color32::GRAY); }
                }
                let resp = resp.on_hover_text("Live keyboard screen: click = press the knob, scroll = turn it");
                if resp.clicked() { remote = Some("press".into()); }
                if resp.hovered() {
                    let dy = ui.input(|i| i.raw_scroll_delta.y);
                    if dy > 0.5 { remote = Some("right".into()); } else if dy < -0.5 { remote = Some("left".into()); }
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new(self.live.status.lock().unwrap().clone()).color(SUBTLE));
                    ui.checkbox(&mut self.scr.live, "Live").on_hover_text("Mirror the keyboard screen here (about one picture a second)");
                    ui.checkbox(&mut self.scr.follow, "Follow the keyboard")
                        .on_hover_text("When you change screens on the keyboard, jump to that section here (not while you're using this list)");
                });
                ui.horizontal_wrapped(|ui| {
                    for (label, c, tip) in [("◀ Screen", "prev", "Previous screen"), ("⟲ Turn", "left", "Turn the knob left"), ("Press", "press", "Press the knob"),
                                            ("Turn ⟳", "right", "Turn the knob right"), ("Screen ▶", "next", "Next screen")] {
                        if ui.button(label).on_hover_text(tip).clicked() { remote = Some(c.into()); }
                    }
                    let key = self.opts.order.get(self.sel_screen).cloned();
                    if ui.add(primary("Show this screen on the keyboard")).clicked() {
                        if let Some(k) = key { remote = Some(format!("goto {k}")); self.scr.user_at = Some(Instant::now()); }
                    }
                });
                ui.add_space(6.0);
                if let Some(sc) = self.opts.order.get(self.sel_screen).and_then(|k| SCREENS.iter().find(|s| s.0 == k)).copied() {
                    ui.label(RichText::new(sc.1).size(18.0).strong().color(Color32::WHITE));
                    ui.add_space(2.0);
                    changed |= self.screen_panel(ui, ctx, sc);
                }
            });
        });
        if let Some(c) = remote {
            match nd104_core::remote::send(&c) {
                Ok(r) if r.starts_with("err") => self.say(format!("Remote: {}", r.trim_start_matches("err:").trim())),
                Ok(_) => {}
                Err(e) => self.say(format!("Remote: {e} (is the engine running?)")),
            }
        }
        // the live preview uses the same grabber as Live view
        if self.scr.live && !self.live.on.load(Ordering::Relaxed) {
            self.live.on.store(true, Ordering::Relaxed);
            self.scr.live_mine = true;
            if !self.live.thread { self.start_live_thread(ctx); }
        } else if !self.scr.live && self.scr.live_mine {
            self.live.on.store(false, Ordering::Relaxed);
            self.scr.live_mine = false;
        }
        if self.scr.live || self.scr.follow { ctx.request_repaint_after(Duration::from_millis(300)); }
        if changed { self.save_firmware_opts(); }
    }

    /// The selected screen's own settings, under the preview. Returns true if a firmware option changed.
    fn screen_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, sc: (&str, &str, &str, &str)) -> bool {
        let mut changed = false;
        let mut go: Option<Page> = None;
        match sc.0 {
            "clock" => changed = self.clock_panel(ui),
            "pet" => { ui.label(RichText::new(sc.3).color(SUBTLE)); ui.add_space(4.0); self.pet(ui, ctx); }
            "tank" => self.tank_page(ui),
            "gif" => self.gif_panel(ui, ctx),
            "notes" => self.notes_page(ui),
            "pomodoro" => {
                ui.label(RichText::new("The timer runs on the keyboard itself, computer on or off: turn the knob to pick a timer, press to start / pause, Calc to reset. Your own times below are sent to the keyboard when you change them:").color(SUBTLE));
                let mut save = false;
                let mut mins = [("focus", "Focus", 25), ("short_break", "Short break", 5), ("long_break", "Long break", 15)]
                    .map(|(k, l, d)| (k, l, self.cfg.int("pomodoro", k, d).clamp(1, 99)));
                ui.horizontal(|ui| {
                    for (_, l, v) in mins.iter_mut() {
                        ui.label(*l);
                        save |= ui.add(egui::DragValue::new(v).range(1..=99).suffix(" min")).changed();
                    }
                });
                let mut op = None;
                ui.horizontal(|ui| {
                    for (label, o) in [("Start / pause", 0u8), ("Skip", 2), ("Reset", 1)] { if ui.button(label).clicked() { op = Some(o); } }
                });
                if save {
                    for (k, _, v) in mins { self.cfg.set("pomodoro", k, v); }
                    self.save_cfg();
                    let a: Vec<u8> = mins.iter().map(|m| m.2 as u8).collect();
                    let _ = device::Device::keyboard().map(|kb| p::pomodoro(&kb, 3, &a));
                }
                if let Some(o) = op {
                    if let Err(e) = device::Device::keyboard().map_err(|e| e.to_string()).and_then(|kb| p::pomodoro(&kb, o, &[]).map_err(|e| e.to_string())) {
                        self.say(format!("Pomodoro: {e}"));
                    }
                }
            }
            "wifi" => {
                ui.label(RichText::new("Signal, time connected and today's downtime. Press the knob on the Wi-Fi screen (or the button) for a speed test: \
                                        ping, download and upload against Cloudflare's public speed test.").color(SUBTLE));
                let mut run = false;
                ui.horizontal(|ui| {
                    run = ui.add(primary("Run speed test")).clicked();
                    ui.label(self.scr.speedtest.lock().unwrap().clone());
                });
                if run {
                    match nd104_core::remote::send("speedtest") {
                        Ok(r) if r.starts_with("err") => self.say(r.trim_start_matches("err:").trim().to_string()),
                        Ok(_) => {}
                        Err(e) => self.say(format!("Speed test: {e} (is the engine running?)")),
                    }
                    self.scr.speedtest_at = None;
                }
                if self.scr.speedtest_at.map(|t| t.elapsed() > Duration::from_secs(1)).unwrap_or(true) {
                    self.scr.speedtest_at = Some(Instant::now());
                    let (out, ctx2) = (self.scr.speedtest.clone(), ctx.clone());
                    std::thread::spawn(move || {
                        let r = nd104_core::remote::send("speedtest-status").unwrap_or_default();
                        let w: Vec<&str> = r.split_whitespace().collect();
                        let txt = if w.len() >= 7 && w[0] == "ok" {
                            let v = |s: &str| s.parse::<f64>().ok().filter(|x| *x >= 0.0);
                            if w[1] == "true" { format!("Running: {} {:.0} Mbit/s…", w[2], v(w[3]).unwrap_or(0.0)) } else {
                                match (v(w[4]), v(w[5]), v(w[6])) {
                                    (Some(d), Some(u), Some(pi)) => format!("Last test: ↓ {d:.0} Mbit/s · ↑ {u:.0} Mbit/s · ping {pi:.0} ms"),
                                    _ => String::new(),
                                }
                            }
                        } else { String::new() };
                        *out.lock().unwrap() = txt;
                        ctx2.request_repaint();
                    });
                }
            }
            "drives" => {
                ui.label(RichText::new(sc.3).color(SUBTLE));
                let mut k = self.cfg.bool("storage", "knob", true);
                if ui.checkbox(&mut k, "Use the knob here: turn to pick a drive, press for Eject / Mount, Open, Scan and live speed")
                    .on_hover_text("Off: the knob changes the volume on this screen as before. Changes at once, no install.").changed() {
                    self.cfg.set("storage", "knob", k); self.save_cfg();
                }
            }
            "settings" => {
                ui.label(RichText::new(sc.3).color(SUBTLE));
                if ui.button("Open the Keyboard page").clicked() { go = Some(Page::Keyboard); }
            }
            "weather" | "radar" | "nowplaying" | "app_crypto" | "app_agenda" | "app_dice" => {
                ui.label(RichText::new(sc.3).color(SUBTLE));
                let what = match sc.0 { "weather" | "radar" => "Your town and the radar map are set in Setup.",
                                        "nowplaying" => "Log in to Spotify in Setup for playlists, likes, search and devices.",
                                        _ => "This app's settings are in Setup." };
                ui.horizontal(|ui| { ui.label(what); if ui.button("Open Setup").clicked() { go = Some(Page::Setup); } });
            }
            _ => { ui.label(RichText::new(sc.3).color(SUBTLE)); }
        }
        if let Some(pg) = go { self.page = pg; }
        changed
    }

    /// Clock: which styles go into the firmware, which it starts in, and the live layout.
    fn clock_panel(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        ui.label(RichText::new("The clock. 12/24-hour is in the row at the top; the time is set automatically every hour. \
                                Pick extra styles for the time below: only the time changes, the rest of the page stays the same.").color(SUBTLE));
        ui.add_space(4.0);
        card(ui, "Clock styles (built into the firmware: press Apply after changing)", |ui| {
            egui::Grid::new("clock_styles").num_columns(2).spacing([24.0, 6.0]).show(ui, |ui| {
                for (i, (k, label, kb)) in CLOCK_NAMES[1..].iter().enumerate() {
                    let key = format!("clock_{k}");
                    let mut on = self.opts.on(&key);
                    let size = self.cost_of(&key).unwrap_or_else(|| format!("~{kb} KB"));
                    if ui.checkbox(&mut on, format!("{label}   ({size})")).changed() { self.opts.features.insert(key, on); changed = true; }
                    if i % 2 == 1 { ui.end_row(); }
                }
            });
        });
        let mut start = self.opts.clock_style.clone();
        ui.horizontal(|ui| {
            ui.label("Starts in");
            egui::ComboBox::from_id_salt("clock_start").width(260.0).selected_text(clock_name(&start)).show_ui(ui, |ui| {
                for (k, label, _) in CLOCK_NAMES {
                    if k == "classic" || self.opts.on(&format!("clock_{k}")) { ui.selectable_value(&mut start, k.to_string(), label); }
                }
            });
        });
        if start != "classic" && !self.opts.on(&format!("clock_{start}")) { start = "classic".into(); }
        if start != self.opts.clock_style { self.opts.clock_style = start; changed = true; }
        ui.add_space(4.0);
        card(ui, "Layout (changes at once, no Apply)", |ui| {
            egui::Grid::new("clock_look").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                for (key, label, opts) in [
                    ("layout", "Layout", &[("classic", "Classic"), ("big", "Big: time on one side, date under a line"), ("banner", "Banner: date on top, icons along the bottom")][..]),
                    ("side", "Icons on the", &[("left", "Left"), ("right", "Right")][..]),
                    ("os_icon", "OS icon", &[("windows", "Windows"), ("linux", "Linux"), ("apple", "Apple")][..]),
                ] {
                    ui.label(label);
                    let cur = self.cfg.str("clock", key, opts[0].0);
                    let shown = opts.iter().find(|o| o.0 == cur).map(|o| o.1).unwrap_or(opts[0].1);
                    let mut pick = None;
                    egui::ComboBox::from_id_salt(("clock_look", key)).width(320.0).selected_text(shown).show_ui(ui, |ui| {
                        for (v, t) in opts { if ui.selectable_label(cur == *v, *t).clicked() { pick = Some(*v); } }
                    });
                    if let Some(v) = pick { self.cfg.set("clock", key, v); self.save_cfg(); }   // the engine sends it within 30 s
                    ui.end_row();
                }
                ui.label("Motion");
                let mut anim = !self.cfg.bool("clock", "still", false);
                if ui.checkbox(&mut anim, "Animated faces (untick to keep them still)").changed() { self.cfg.set("clock", "still", !anim); self.save_cfg(); }
                ui.end_row();
            });
        });
        ui.label(RichText::new("On the keyboard: Settings > Clock style shows each style live as you turn through them \
                                (press to pick, turn, press to keep). On the clock page the knob is just the volume.").color(SUBTLE));
        changed
    }

    fn setup(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        heading(ui, "Setup");
        card(ui, "Updates", |ui| {
            use nd104_core::update;
            ui.label(format!("This is ND104 Studio {}.", update::current_version()));
            let l = look();
            ui.horizontal(|ui| {
                let busy = matches!(l, Look::Asking | Look::Downloading(..));
                if ui.add_enabled(!busy, egui::Button::new("Look for a new version")).clicked() {
                    let ctx = ctx.clone();
                    std::thread::spawn(move || look_for_update(&ctx));
                }
                let off = !self.cfg.bool("updates", "auto", true);
                if ui.add(egui::Button::new(if off { "Automatic updates are off" } else { "Turn off automatic updates" }).selected(off))
                    .on_hover_text(if off { "Press to turn them on again" } else { "Studio looks for a new version when it starts and downloads it; you choose when to install it" }).clicked() {
                    self.cfg.set("updates", "auto", off);
                    self.save_cfg();
                    if off && !busy {   // on again: look right away
                        let ctx = ctx.clone();
                        std::thread::spawn(move || look_for_update(&ctx));
                    }
                }
                if busy { ui.spinner(); }
            });
            ui.horizontal(|ui| {
                match &l {
                    Look::NotYet => {}
                    Look::Asking => { ui.label("Asking GitHub…"); }
                    Look::UpToDate => { ui.colored_label(GREEN, "✅ You have the newest version."); }
                    Look::Downloading(v, p) => { ui.label(format!("Downloading {v}: {p}%")); }
                    Look::Ready(v, f) => {
                        ui.colored_label(GREEN, format!("{v} is downloaded."));
                        if upd(|u| u.file.is_none() && u.done.is_none()) && ui.button("Show it").clicked() { upd_open(f.clone(), ctx); }
                    }
                    Look::NoFile(v, page) => {
                        ui.colored_label(AMBER, format!("{v} is out, but it has no update file for this system."));
                        if ui.button("Open the download page").clicked() { let _ = open::that(page); }
                    }
                    Look::Failed(e) => { ui.colored_label(AMBER, format!("Couldn't look for a new version: {e}.")); }
                }
            });
            ui.add_space(4.0);
            ui.label(format!("You can also double-click an .{} file you were sent, drop it on this window, or press Open to find it:", update::EXT));
            let (file, checked, busy, done) = upd(|u| (u.file.clone(), u.checked.clone(), u.busy, u.done.clone()));
            ui.horizontal(|ui| {
                let mut pb = upd(|u| u.path_box.clone());
                let r = ui.add(egui::TextEdit::singleline(&mut pb).hint_text(if cfg!(windows) { format!("C:\\Users\\you\\Downloads\\ND104-Studio-1.1.0.{}", update::EXT) } else { format!("~/Downloads/ND104-Studio-1.1.0.{}", update::EXT) }).desired_width(420.0));
                upd(|u| u.path_box = pb.clone());
                let picking = upd(|u| u.picking);
                let open = ui.add_enabled(!picking && !busy, egui::Button::new(if picking { "Choosing…" } else { "Open" })).clicked();
                if open && pb.trim().is_empty() {   // nothing typed: choose it in the system's file window
                    upd(|u| { u.picking = true; u.no_picker = None; });
                    let ctx = ctx.clone();
                    std::thread::spawn(move || {
                        let p = gif::pick_file("Pick the ND104 Studio update", "ND104 Studio updates", &[update::EXT]);
                        upd(|u| u.picking = false);
                        match p { Ok(Some(p)) => upd_open(p, &ctx), Ok(None) => {}, Err(e) => upd(|u| u.no_picker = Some(e)) }
                        ctx.request_repaint();
                    });
                }
                if (open || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))) && !pb.trim().is_empty() {
                    {
                        let t = pb.trim().trim_matches('"').trim_matches('\'');
                        let path = match (t.strip_prefix("~/"), std::env::var_os("HOME")) { (Some(r), Some(h)) => std::path::PathBuf::from(h).join(r), _ => std::path::PathBuf::from(t) };
                        upd_open(path, ctx);
                    }
                }
            });
            if let Some(e) = upd(|u| u.no_picker.clone()) { ui.colored_label(AMBER, format!("{e}. You can paste where the file is instead.")); }
            if let Some(f) = &file {
                ui.add_space(4.0);
                match &checked {
                    None => { ui.horizontal(|ui| { ui.spinner(); ui.label(format!("Checking {}…", f.display())); }); }
                    Some(Err(e)) => { ui.colored_label(RED, format!("Can't install {}: {e}", f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())); }
                    Some(Ok((ver, notes, files, newer))) => {
                        ui.label(RichText::new(format!("ND104 Studio {ver}: genuine (signed by the author), every file checked.")).strong().color(GREEN));
                        if !notes.is_empty() { ui.label(format!("What's new: {notes}")); }
                        ui.label(RichText::new(format!("Replaces {} file(s): {}", files.len(), files.join(", "))).color(SUBTLE));
                        if !newer { ui.colored_label(AMBER, format!("This isn't newer than what you have ({}).", update::current_version())); }
                        match &done {
                            Some(Ok(m)) => {
                                ui.colored_label(GREEN, m);
                                if ui.button("Restart ND104 Studio now").clicked() {
                                    stop_engine();
                                    let _ = start_engine();
                                    if let Ok(exe) = studio_exe() { let _ = std::process::Command::new(exe).spawn(); }
                                    std::process::exit(0);
                                }
                            }
                            Some(Err(e)) => { ui.colored_label(RED, format!("Not installed: {e}")); }
                            None => {
                                ui.horizontal(|ui| {
                                    let label = if *newer { format!("Install {ver}") } else { format!("Install {ver} anyway") };
                                    if ui.add_enabled(!busy, egui::Button::new(label)).clicked() {
                                        let (f, force, ctx2) = (f.clone(), !*newer, ctx.clone());
                                        upd(|u| u.busy = true);
                                        std::thread::spawn(move || {
                                            let r = update::open(&f).and_then(|x| { let dir = update::program_dir()?; x.install_into(&dir, force) })
                                                .inspect(|_| if engine_running() { stop_engine(); let _ = start_engine(); })
                                                .map(|n| format!("Installed ({} file(s)). Restart Studio to use the new version; then press Apply on the \
                                                                  Screens page if it brings new screen features.", n.len()))
                                                .map_err(|e| e.to_string());
                                            upd(|u| { u.busy = false; u.done = Some(r); });
                                            ctx2.request_repaint();
                                        });
                                    }
                                    if ui.button("Cancel").clicked() { upd(|u| { u.file = None; u.checked = None; }); }
                                    if busy { ui.spinner(); }
                                });
                            }
                        }
                    }
                }
            }
            if let Some(v) = update::rollback_available() {
                if ui.small_button(format!("Go back to {v}")).on_hover_text("Undo the last update").clicked() {
                    let m = match update::rollback() { Ok(v) => format!("Back to {v}. Restart Studio."), Err(e) => format!("Couldn't go back: {e}") };
                    upd(|u| { u.done = Some(Ok(m)); });
                }
            }
        });
        // Bluetooth: pair the keyboard with this PC in one click (the screen puts the keyboard into pairing mode)
        static BT: std::sync::OnceLock<std::sync::Mutex<(bool, Vec<String>)>> = std::sync::OnceLock::new();
        let bt = BT.get_or_init(|| std::sync::Mutex::new((false, vec![])));
        card(ui, "Bluetooth (no cable needed for the widgets)", |ui| {
            let (busy, lines) = { let g = bt.lock().unwrap(); (g.0, g.1.clone()) };
            static ST: std::sync::Mutex<Option<(std::time::Instant, Option<(String, bool)>)>> = std::sync::Mutex::new(None);
            let paired = {   // asked of BlueZ at most every 5 s (it's a separate program)
                let mut g = ST.lock().unwrap();
                if g.as_ref().is_none_or(|(t, _)| t.elapsed().as_secs() >= 5) {
                    let p = nd104_core::bluetooth::paired_keyboard().map(|m| { let c = nd104_core::bluetooth::connected(&m); (m, c) });
                    *g = Some((std::time::Instant::now(), p));
                }
                g.as_ref().unwrap().1.clone()
            };
            ui.label(match &paired {
                Some((m, c)) => format!("Paired ({m}), {}. Unplug the cable any time: the widgets keep updating over Bluetooth.", if *c { "connected" } else { "not connected right now" }),
                None => "Not paired with this PC yet.".into(),
            });
            ui.horizontal(|ui| {
                for slot in 1..=3u8 {
                    if ui.add_enabled(!busy, egui::Button::new(format!("Pair as Bluetooth {slot}"))).clicked() {
                        bt.lock().unwrap().0 = true; bt.lock().unwrap().1.clear();
                        let ctx2 = ctx.clone();
                        std::thread::spawn(move || {
                            let r = nd104_core::bluetooth::pair(slot, &mut |l| { BT.get().unwrap().lock().unwrap().1.push(l.to_string()); ctx2.request_repaint(); });
                            let mut g = BT.get().unwrap().lock().unwrap();
                            if let Err(e) = r { g.1.push(format!("Didn't work: {e}")); }
                            g.0 = false; ctx2.request_repaint();
                        });
                    }
                }
                if busy { ui.spinner(); }
            });
            for l in lines { ui.label(RichText::new(l).color(SUBTLE)); }
        });
        let mut search = false;
        let mut pick: Option<weather::Place> = None;
        card(ui, "Weather location", |ui| {
            ui.label(format!("Now: {}", self.cfg.str("weather", "name", "not set")));
            ui.horizontal(|ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut self.place_query).hint_text("Town, city or ZIP code").desired_width(260.0));
                if ui.button("Search").clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) { search = true; }
            });
            for pl in self.places.lock().unwrap().iter() {
                if ui.button(format!("{} — {}", pl.name, pl.detail)).clicked() { pick = Some(pl.clone()); }
            }
            ui.label(RichText::new("Only the town's approximate position is saved, never an address.").weak());
        });
        if search && !self.place_query.trim().is_empty() {
            let (q, out, c) = (self.place_query.clone(), self.places.clone(), ctx.clone());
            std::thread::spawn(move || { if let Ok(v) = weather::geocode(&q) { *out.lock().unwrap() = v; c.request_repaint(); } });
        }
        if let Some(pl) = pick {
            self.cfg.set("weather", "name", pl.name.clone());
            self.cfg.set("weather", "lat", (pl.lat * 100.0).round() / 100.0);
            self.cfg.set("weather", "lon", (pl.lon * 100.0).round() / 100.0);
            self.save_cfg();
            self.places.lock().unwrap().clear();
            self.say(format!("Weather set to {}. The engine picks it up within a few minutes.", pl.name));
        }

        let mut login = false;
        card(ui, "Spotify", |ui| {
            let logged = paths::spotify_token_file().exists();
            dot(ui, logged, if logged { "Logged in" } else { "Not logged in" });
            ui.label("Make a free app at developer.spotify.com (Dashboard, then Create app), add this Redirect URI, then paste its Client ID here:");
            ui.code(nd104_core::spotify::REDIRECT);
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.client_id).hint_text("Client ID").desired_width(320.0));
                if ui.add(primary("Log in to Spotify")).clicked() { login = true; }
                if ui.link("Open the Spotify dashboard").clicked() { let _ = open::that("https://developer.spotify.com/dashboard"); }
            });
        });
        if login {
            let cid = self.client_id.trim().to_string();
            if cid.is_empty() { self.say("Paste your Client ID first."); } else {
                self.cfg.set("spotify", "client_id", cid.clone());
                self.save_cfg();
                self.start(ctx, "Spotify login", move |log, _, _| {
                    log("Your browser opens: log in and press Agree…");
                    match nd104_core::spotify::login(&cid, Duration::from_secs(240)) {
                        Ok(true) => Ok("Logged in to Spotify.".into()),
                        Ok(false) => Err("The login didn't finish in time.".into()),
                        Err(e) => Err(e.to_string()),
                    }
                });
            }
        }

        let mut dice_changed = false;
        card(ui, "Dice screen", |ui| {
            ui.label("The dice run on the keyboard itself, computer on or off: press the knob to switch between D6, D20, coin, \
                      8-ball, spin the bottle and the picker, turn it to play. On the Dice screen you can also type on the keyboard: \
                      a picker choice or a player's name + Enter adds it, Backspace on an empty line removes the last one, Esc clears; \
                      on the 8-ball, type your question and press Enter. The keyboard keeps the lists after power-off.");
            let keys = [("d6", "Dice (6 sides)"), ("d20", "D20"), ("coin", "Coin flip"), ("8ball", "Magic 8-ball"), ("bottle", "Spin the bottle"), ("picker", "Picker")];
            let on: Vec<String> = keys.iter().map(|k| k.0.to_string()).collect();   // the keyboard's dice have all six
            if on.iter().any(|x| x == "bottle") {
                ui.label(RichText::new("Spin the bottle: players (one per line, up to 8). Empty = it points at dots.").strong());
                if ui.add(egui::TextEdit::multiline(&mut self.dice_bottle).hint_text("Alex\nSam\nJordan").desired_rows(4).desired_width(320.0)).changed() { dice_changed = true; }
            }
            if on.iter().any(|x| x == "picker") {
                ui.label(RichText::new("Picker: choices (one per line): dinner, movie, who pays...").strong());
                if ui.add(egui::TextEdit::multiline(&mut self.dice_picks).desired_rows(4).desired_width(320.0)).changed() { dice_changed = true; }
            }
            ui.label(RichText::new("Names longer than 15 letters are cut. The 8-ball uses its built-in 20 answers.").color(SUBTLE));
            if ui.add(primary("Send the lists to the keyboard")).on_hover_text("Puts these picker choices and players on the keyboard's Dice screen (replacing what was typed there)").clicked() {
                let lines = |t: &str| -> Vec<String> { t.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect() };
                let (picks, players) = (lines(&self.dice_picks), lines(&self.dice_bottle));
                let r = device::Device::keyboard().map_err(|e| e.to_string()).and_then(|kb| {
                    let a = p::dice_list(&kb, 0, &picks).map_err(|e| e.to_string())?;
                    let b = p::dice_list(&kb, 1, &players).map_err(|e| e.to_string())?;
                    Ok(a && b)
                });
                self.say(match r { Ok(true) => format!("Sent {} choices and {} players to the keyboard's Dice screen.", picks.len().min(8), players.len().min(8)),
                                   Ok(false) => "The keyboard didn't take the lists: install the latest screen firmware (Screens -> Apply) first.".into(),
                                   Err(e) => format!("Couldn't reach the keyboard: {e}") });
            }
            if dice_changed {
                self.cfg.set("apps", "eight_ball", toml::Value::Array(self.dice_eight.lines().map(str::trim).filter(|l| !l.is_empty()).map(|l| toml::Value::String(l.chars().take(24).collect())).collect()));
                let lines = |t: &str| -> Vec<toml::Value> { t.lines().map(str::trim).filter(|l| !l.is_empty()).map(|l| toml::Value::String(l.into())).collect() };
                let order: Vec<toml::Value> = keys.iter().filter(|k| on.iter().any(|x| x == k.0)).map(|k| toml::Value::String(k.0.into())).collect();
                self.cfg.set("apps", "dice_modes", toml::Value::Array(order));
                self.cfg.set("apps", "bottle_names", toml::Value::Array(lines(&self.dice_bottle).into_iter().take(8).collect()));
                self.cfg.set("apps", "pick_list", toml::Value::Array(lines(&self.dice_picks)));
            }
        });
        if dice_changed { self.save_cfg(); }

        card(ui, "Music & knob", |ui| {
            let mut np = self.cfg.bool("nowplaying", "enabled", true);
            let mut art = self.cfg.bool("nowplaying", "art", true);
            let mut knob = self.cfg.str("nowplaying", "knob_mode", "block");
            let mut ch = ui.checkbox(&mut np, "Show what's playing").changed();
            ch |= ui.checkbox(&mut art, "Album art").changed();
            ui.horizontal(|ui| {
                ui.label("Knob on the computer:");
                ch |= ui.radio_value(&mut knob, "block".into(), "only controls the screen").changed();
                ch |= ui.radio_value(&mut knob, "volume".into(), "also changes the computer's volume").changed();
            });
            if ch {
                self.cfg.set("nowplaying", "enabled", np); self.cfg.set("nowplaying", "art", art); self.cfg.set("nowplaying", "knob_mode", knob);
                self.save_cfg();
            }
        });
    }

    fn keyboard(&mut self, ui: &mut egui::Ui) {
        heading(ui, "Keyboard lighting");
        if self.light.is_none() {
            let due = self.light_try.map(|t| t.elapsed() > Duration::from_secs(3)).unwrap_or(true);
            if ui.button("Read the keyboard's lighting").clicked() || (due && self.status.lock().unwrap().keyboard) {
                self.light_try = Some(Instant::now());     // never more than once every 3 s: a failed read must not stall the window
                if let Ok(kb) = device::Device::keyboard() {
                    self.light = p::lighting_get(&kb).ok().flatten();
                    self.bar_light = p::bar_lighting_get(&kb).ok().flatten();
                }
            }
            ui.ctx().request_repaint_after(Duration::from_secs(3));
            if self.light.is_none() { ui.label("Plug the keyboard in to change its lighting."); return; }
        }
        use nd104_kbemu::customfx::Target;
        let mut failed = false;
        if let Some(before) = self.light {
            let mut l = before;
            card(ui, "Keys", |ui| light_controls(ui, "keys", &mut l, &p::RGB_EFFECTS, &effects::installed_names(Target::Keys)));
            if l != before {
                failed |= !send_lighting(&before, &l, p::rgb_set);
                self.light = Some(l);
            }
        }
        card(ui, "Underglow: the light bar above the arrow keys and the strips underneath", |ui| {
            let Some(before) = self.bar_light else { ui.label("The keyboard didn't answer about its underglow."); return; };
            let mut l = before;
            ui.label(RichText::new("The bar and the strips are one light with its own settings; the ones for the keys don't change it.").weak());
            light_controls(ui, "underglow", &mut l, &p::BAR_EFFECTS, &effects::installed_names(Target::Underglow));
            if p::bar_own_colours(l.effect) {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(AMBER, "This effect uses its own colours, so Colour does nothing here.");
                    if ui.button("Use one solid colour").clicked() { l.effect = 1; }
                });
            }
            if l != before {
                failed |= !send_lighting(&before, &l, p::bar_set);
                self.bar_light = Some(l);
            }
        });
        if failed {
            self.light = None;      // read again what the keyboard really shows
            self.bar_light = None;
            self.say("Couldn't reach the keyboard, so that change wasn't made.");
        }
        if ui.button("Save on the keyboard").clicked() {
            let bar = self.bar_light.is_some();
            let ok = device::Device::keyboard().map(|kb| p::rgb_save(&kb).is_ok() && (!bar || p::bar_save(&kb).is_ok())).unwrap_or(false);
            self.say(if ok { "Saved: the keyboard keeps these after a restart." } else { "Couldn't reach the keyboard." });
        }
    }

    fn pet(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let pet = nd104_core::pet::Pet::load();
        let s = &pet.s;
        let sp = nd104_core::sprites::SPECIES[self.pet_species];
        let col = nd104_core::sprites::COLORS[self.pet_color].0;
        let key = format!("{sp}-{col}");
        if self.pet_tex.as_ref().map(|t| t.0 != key).unwrap_or(true) {
            let img = nd104_core::sprites::frame(sp, nd104_core::pet::stage_for(1e9), nd104_core::sprites::IDLE, col);
            let ci = egui::ColorImage::from_rgb([img.width() as usize, img.height() as usize], img.as_raw());
            self.pet_tex = Some((key, ctx.load_texture("pet", ci, egui::TextureOptions::NEAREST)));
        }
        ui.horizontal(|ui| {
            if let Some((_, t)) = &self.pet_tex { ui.add(egui::Image::new(t).fit_to_exact_size(egui::vec2(160.0, 160.0))); }
            ui.vertical(|ui| {
                ui.label(RichText::new(&s.name).size(20.0).strong());
                ui.label(format!("{} · {:.0} g · bond {:.0}% · discipline {:.0}%", pet.stage(), s.weight, s.bond, s.discipline));
                for (n, v) in [("Food", s.food), ("Fun", s.fun), ("Energy", s.energy), ("Clean", s.clean)] {
                    ui.add(green_bar((v / 100.0) as f32).text(format!("{n} {v:.0}%")).desired_width(280.0));
                }
                ui.label(format!("{} coins · {} toys · {}", s.coins, s.toys.len() + 1, if s.sick { "sick!" } else if s.asleep { "asleep" } else { "awake" }));
                if pet.traveler_here() { ui.colored_label(AMBER, "A traveling merchant is visiting!"); }
            });
        });
        ui.add_space(8.0);
        let mut recolor = false;
        let mut fresh = false;
        card(ui, "Look & new pet", |ui| {
            egui::ComboBox::from_label("Species").selected_text(nd104_core::sprites::SPECIES_NAMES[self.pet_species]).show_ui(ui, |ui| {
                for (i, n) in nd104_core::sprites::SPECIES_NAMES.iter().enumerate() { ui.selectable_value(&mut self.pet_species, i, *n); }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Colour");
                for (i, (n, rgb, _)) in nd104_core::sprites::COLORS.iter().enumerate() {
                    let r = circle(ui, Color32::from_rgb(rgb[0], rgb[1], rgb[2]), 12.0).on_hover_text(*n);
                    if self.pet_color == i { ui.painter().circle_stroke(r.rect.center(), 14.0, egui::Stroke::new(2.0_f32, Color32::WHITE)); }
                    if r.clicked() { self.pet_color = i; }
                }
            });
            ui.horizontal(|ui| {
                if ui.button("Use this colour for my pet").clicked() { recolor = true; }
                ui.separator();
                ui.add(egui::TextEdit::singleline(&mut self.pet_name).hint_text("Name").desired_width(140.0));
                if ui.button("Start a new pet").clicked() { fresh = true; }
            });
            ui.label(RichText::new("Feed, play, shop and the 6 games happen on the keyboard: turn the knob on the Pet screen.").weak());
        });
        if recolor || fresh {
            let mut pet = nd104_core::pet::Pet::load();
            if fresh {
                let name = if self.pet_name.trim().is_empty() { "Pal".to_string() } else { self.pet_name.trim().chars().take(12).collect() };
                pet.s = nd104_core::pet::new_state(&name, sp, col);
            } else {
                pet.s.species = sp.into();
                pet.s.color = col.into();
            }
            pet.save();
            self.say(if fresh { "New pet made! It hatches on the keyboard within a minute." } else { "Updated: the keyboard shows it within a minute." });
        }
    }

    fn tank_page(&mut self, ui: &mut egui::Ui) {
        use nd104_core::tank;
        ui.label("Turn the knob to the Fish tank and press it for the menu: FEED, COLLECT, CLEAN, SHOP, SELL, LIGHT. Happy fish leave \
                  coins, shells and pearls on the sand; grown fish sell for more; a collector sometimes pays triple; typing earns \
                  a coin every 250 keys. Hungry fish in dirty water get sick and die.");
        ui.add_space(6.0);
        let mut t = tank::Tank::load();
        let s = t.s.clone();
        card(ui, &format!("{} · {}", s.name, if s.water == "salt" { "Saltwater" } else { "Freshwater" }), |ui| {
            ui.label(format!("{} coins · food for {} feedings · water {:.0}% clean · {} finds on the sand", s.coins, s.food, s.clean, s.finds.len()));
            if s.clean < 30.0 { ui.colored_label(RED, "The water is dirty: clean it from the keyboard menu."); }
            ui.add(green_bar((s.clean / 100.0) as f32).text(format!("Water {:.0}%", s.clean)).desired_width(320.0));
            if !s.decor.is_empty() { ui.label(format!("Decorations: {}", s.decor.join(", "))); }
            if s.graveyard > 0 { ui.label(RichText::new(format!("Fish lost: {}", s.graveyard)).color(SUBTLE)); }
            ui.add_space(4.0);
            if s.fish.is_empty() { ui.label("No fish yet: SHOP on the keyboard."); }
            egui::Grid::new("fish").striped(true).spacing([18.0, 6.0]).show(ui, |ui| {
                for f in &s.fish {
                    ui.label(&f.name); ui.label(&f.species);
                    ui.add(green_bar((f.full / 100.0) as f32).text(format!("full {:.0}%", f.full)).desired_width(120.0));
                    let c = if f.health > 60.0 { GREEN } else if f.health > 30.0 { AMBER } else { RED };
                    ui.add(egui::ProgressBar::new((f.health / 100.0) as f32).fill(c).text(format!("health {:.0}%", f.health)).desired_width(120.0));
                    ui.label(if tank::Tank::adult(f) { "grown".to_string() } else { format!("growing {:.0}%", f.grown_h * 100.0 / 48.0) });
                    ui.end_row();
                }
            });
        });
        let mut new_water = None;
        let mut rename = false;
        card(ui, "Name and water", |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.tank_name).hint_text(&s.name).desired_width(200.0));
                if ui.button("Rename").clicked() { rename = true; }
            });
            ui.horizontal(|ui| {
                if ui.button("New freshwater tank").clicked() { new_water = Some("fresh"); }
                if ui.button("New saltwater tank").clicked() { new_water = Some("salt"); }
            });
            ui.label(RichText::new("A new tank starts empty (your coins are kept).").color(SUBTLE));
        });
        if rename && !self.tank_name.trim().is_empty() {
            t.s.name = self.tank_name.trim().chars().take(20).collect();
            t.save();
            self.say("Renamed: the keyboard shows it within a few seconds.");
        }
        if let Some(w) = new_water {
            let mut n = tank::new_tank(&if self.tank_name.trim().is_empty() { s.name.clone() } else { self.tank_name.trim().to_string() }, w);
            n.coins = n.coins.max(s.coins); n.food = n.food.max(s.food); n.keys_seen = s.keys_seen;
            t.s = n;
            t.save();
            self.say(format!("New {} tank! Visit the SHOP on the keyboard for fish.", if w == "salt" { "saltwater" } else { "freshwater" }));
        }
        ui.ctx().request_repaint_after(Duration::from_secs(5));
    }

    fn notes_page(&mut self, ui: &mut egui::Ui) {
        ui.label("These show on the Notes screen. You can also type them right on the keyboard there.");
        let mut del = None;
        let mut changed = false;
        for (i, n) in self.notes.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                changed |= ui.checkbox(&mut n.done, "").changed();
                changed |= ui.add(egui::TextEdit::singleline(&mut n.text).desired_width((ui.available_width() - 64.0).max(200.0))).lost_focus();
                if ui.button("🗑").clicked() { del = Some(i); }
            });
        }
        if let Some(i) = del { self.notes.remove(i); changed = true; }
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut self.new_note).hint_text("New note").desired_width((ui.available_width() - 80.0).max(200.0)));
            if (ui.button("Add").clicked() || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))) && !self.new_note.trim().is_empty() {
                self.notes.push(store::Note { text: self.new_note.trim().into(), done: false });
                self.new_note.clear();
                changed = true;
            }
        });
        if changed {
            if let Err(e) = store::notes_save(&self.notes) { self.say(format!("Couldn't save: {e}")); }
        }
    }

    fn backups(&mut self, ui: &mut egui::Ui) {
        heading(ui, "Backups");
        ui.label("Your settings, notes, pet and scores are backed up automatically. You can also make one now or go back to one.");
        if ui.button("Back up now").clicked() {
            let r = store::backup_now(30);
            self.say(match r { Ok(Some(p)) => format!("Backed up to {}", p.display()), Ok(None) => "Nothing to back up yet.".into(), Err(e) => e.to_string() });
        }
        ui.add_space(6.0);
        let snaps = store::snapshots();
        if snaps.is_empty() { ui.label(RichText::new("No backups yet.").weak()); }
        let mut restore = None;
        for s in snaps.iter().rev().take(30) {
            ui.horizontal(|ui| {
                let name = s.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let nice = chrono::NaiveDateTime::parse_from_str(&name, "%Y%m%d-%H%M%S").map(|d| d.format("%a %b %e, %Y  %l:%M %p").to_string()).unwrap_or(name);
                ui.label(nice);
                if ui.button("Restore").clicked() { restore = Some(s.clone()); }
            });
        }
        if let Some(s) = restore {
            let _ = store::backup_now(30);
            let msg = match store::restore_snapshot(&s) {
                Ok(()) => {
                    self.notes = store::notes_load(); self.cfg = Config::load(); self.opts = FirmwareOptions::from_config(&self.cfg);
                    "Restored. (Your files from just before are backed up too.)".to_string()
                }
                Err(e) => e.to_string(),
            };
            self.say(msg);
        }
        ui.add_space(8.0);
        if ui.button("Open the settings folder").clicked() { let _ = open::that(paths::config_dir()); }
    }

    /// Logs: what Studio and the engine wrote (errors highlighted), and Save, which makes one file to send for help.
    fn logs_page(&mut self, ui: &mut egui::Ui) {
        heading(ui, "Logs");
        ui.label(RichText::new("Everything Studio and the background engine do is written here: installs, builds, the knob, the visualizer, errors. \
            If something doesn't work, press Save log file and send that file to the developer.").color(SUBTLE));
        ui.add_space(6.0);
        let lv = &mut self.logs;
        if lv.at.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
            lv.at = Some(Instant::now());
            // a line without a time belongs to the one above it (tool output): it keeps that line's time
            let tag = |who: &str, v: Vec<String>| {
                let mut at = String::new();
                v.into_iter().map(|l| {
                    if let Some(t) = l.get(..25).filter(|t| chrono::DateTime::parse_from_rfc3339(t).is_ok()) { at = t.to_string(); }
                    (at.clone(), format!("[{who}] {l}"))
                }).collect::<Vec<_>>()
            };
            let mut all = Vec::new();
            if lv.source != 2 { all.extend(tag("studio", nd104_core::log::tail(&nd104_core::log::studio_file(), 1500))); }
            if lv.source != 1 { all.extend(tag("engine", nd104_core::log::tail(&nd104_core::log::log_file(), 1500))); }
            all.sort_by(|a, b| a.0.cmp(&b.0));                     // by time (a stable sort: tool output stays in order)
            lv.problems = all.iter().filter(|(_, l)| nd104_core::log::is_problem(l)).count();
            lv.lines = all.into_iter().map(|x| x.1).filter(|l| !lv.problems_only || nd104_core::log::is_problem(l)).collect();
        }
        let mut save = false;
        ui.horizontal_wrapped(|ui| {
            if ui.add(primary("💾 Save log file")).on_hover_text("One text file with both logs, versions and what's connected (private settings hidden)").clicked() { save = true; }
            if ui.button("Copy to clipboard").clicked() {
                ui.ctx().copy_text(nd104_core::log::report(env!("CARGO_PKG_VERSION"), &self.report_lines()));
                self.toast = Some(("Copied the whole log report.".into(), Instant::now()));
            }
            if ui.button("Open the log folder").clicked() { let _ = open::that(paths::config_dir()); }
        });
        let lv = &mut self.logs;
        ui.horizontal(|ui| {
            let before = (lv.source, lv.problems_only);
            ui.selectable_value(&mut lv.source, 0, "Both");
            ui.selectable_value(&mut lv.source, 1, "Studio");
            ui.selectable_value(&mut lv.source, 2, "Engine");
            ui.separator();
            ui.checkbox(&mut lv.problems_only, format!("Only problems ({})", lv.problems));
            if before != (lv.source, lv.problems_only) { lv.at = None; }
        });
        if let Some(r) = &lv.saved {
            match r {
                Ok(p) => { ui.horizontal_wrapped(|ui| {
                    ui.colored_label(GREEN, format!("Saved: {}", p.display()));
                    if ui.button("Show it").clicked() { let _ = open::that(p.parent().unwrap_or(p)); }
                }); }
                Err(e) => { ui.colored_label(RED, format!("Couldn't save: {e}")); }
            }
        }
        ui.add_space(4.0);
        let lines = lv.lines.clone();
        egui::Frame::new().fill(Color32::from_rgb(14, 16, 18)).corner_radius(6.0).inner_margin(8.0).show(ui, |ui| {
            egui::ScrollArea::both().stick_to_bottom(true).auto_shrink([false, false]).show_rows(ui, 16.0, lines.len(), |ui, range| {
                for l in &lines[range] {
                    let c = if nd104_core::log::is_problem(l) { RED } else if l.starts_with("[studio]") { Color32::from_gray(210) } else { Color32::from_gray(160) };
                    ui.label(RichText::new(l).monospace().size(12.0).color(c));
                }
            });
        });
        if save {
            let r = self.save_log_report();
            self.logs.saved = Some(r);
        }
    }

    /// What the checks on the Diagnostics page found, for the log report.
    fn report_lines(&mut self) -> Vec<String> {
        if self.report.is_empty() { return vec!["(Diagnostics checks not run)".into()]; }
        let s = self.status.lock().unwrap().clone();
        let mut v = vec![format!("engine running: {}   screen in update mode: {}", s.engine, s.dfu), "diagnostics checks:".to_string()];
        v.extend(self.report.iter().map(|(ok, n, h)| format!("  {} {n} {h}", if *ok { "OK  " } else { "FAIL" })));
        v
    }

    /// Write the log report to the Desktop (else Documents, else the settings folder).
    fn save_log_report(&mut self) -> Result<std::path::PathBuf, String> {
        let text = nd104_core::log::report(env!("CARGO_PKG_VERSION"), &self.report_lines());
        let ud = directories::UserDirs::new();
        let dir = ud.as_ref().and_then(|u| u.desktop_dir().or(u.document_dir()).map(|d| d.to_path_buf())).filter(|d| d.is_dir())
            .unwrap_or_else(paths::config_dir);
        let file = dir.join(format!("ND104-log-{}.txt", chrono::Local::now().format("%Y%m%d-%H%M%S")));
        std::fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
        nd104_core::log::studio(&format!("log report saved to {}", file.display()));
        Ok(file)
    }

    fn diagnostics(&mut self, ui: &mut egui::Ui) {
        heading(ui, "Diagnostics");
        if ui.button("Run checks").clicked() || self.report.is_empty() {
            let s = self.status.lock().unwrap().clone();
            let mut r = Vec::new();
            r.push((s.keyboard, "Keyboard connected".to_string(), if s.keyboard { String::new() } else if cfg!(target_os = "linux") {
                "Not found. Plug it in by cable; on Linux install the device rules (README → Linux).".into() } else { "Not found. Plug it in by cable (not 2.4 GHz or Bluetooth).".into() }));
            r.push((s.screen || s.dfu, "Screen connected".into(), String::new()));
            let kb_ok = device::Device::keyboard().map(|kb| p::via_protocol(&kb).ok().flatten().is_some()).unwrap_or(false);
            r.push((kb_ok, "Keyboard answers".into(), if kb_ok { String::new() } else { "Couldn't talk to it. Another app (VIA, the official web driver) may be using it.".into() }));
            r.push((s.engine, "Engine running".into(), if s.engine { String::new() } else { "Overview → Start engine.".into() }));
            r.push((engine_exe().exists(), "Engine program next to Studio".into(), engine_exe().display().to_string()));
            let fw_inst = firmware::installed().is_some();
            r.push((fw_inst, "Custom firmware installed".into(), if fw_inst { String::new() } else { "Screens → Apply to keyboard.".into() }));
            r.push((firmware::find_dfu_util().is_some(), "Update tool (dfu-util)".into(), "Downloaded automatically on first Apply (Linux: install the dfu-util package).".into()));
            r.push((firmware::find_gcc().is_some(), "ARM compiler".into(), "Downloaded automatically on first Apply.".into()));
            r.push((self.cfg.float("weather", "lat").is_some(), "Weather location set".into(), "Setup → Weather location.".into()));
            r.push((paths::spotify_token_file().exists(), "Spotify logged in (optional)".into(), "Setup → Spotify.".into()));
            for (ok, n, h) in &r { nd104_core::log::studio(&format!("check: {} {n} {h}", if *ok { "OK" } else { "FAIL" })); }
            self.report = r;
        }
        for (ok, name, hint) in &self.report {
            ui.horizontal(|ui| {
                ui.label(RichText::new(if *ok { "✅" } else { "⚠" }).color(if *ok { GREEN } else { AMBER }));
                ui.label(name);
                if !ok && !hint.is_empty() { ui.label(RichText::new(hint).weak()); }
            });
        }
        ui.add_space(8.0);
        if ui.button("Save the full log file (Logs page)").clicked() { self.page = Page::Logs; }
        if ui.button("Copy a report to share").clicked() {
            let txt = format!("{APP_NAME} v{} on {}\n{}", env!("CARGO_PKG_VERSION"), std::env::consts::OS,
                self.report.iter().map(|(ok, n, _)| format!("{} {n}", if *ok { "OK  " } else { "FAIL" })).collect::<Vec<_>>().join("\n"));
            ui.ctx().copy_text(txt);
            self.say("Copied. Paste it into a GitHub issue or Discord.");
        }
        if cfg!(target_os = "linux") {
            let mut install = false;
            card(ui, "Linux: device rules", |ui| {
                let missing: Vec<&str> = UDEV_RULES.iter().filter(|(n, body)| std::fs::read_to_string(format!("/etc/udev/rules.d/{n}")).ok().as_deref() != Some(*body)).map(|r| r.0).collect();
                ui.label("Linux needs one-time rules so you (not only root) may talk to the keyboard: by cable, 2.4 GHz and Bluetooth, the knob, and update mode.");
                if missing.is_empty() { dot(ui, true, "All installed"); } else {
                    dot(ui, false, &format!("Missing or old: {}", missing.join(", ")));
                    if ui.add(primary("Install device rules")).clicked() { install = true; }
                    ui.label(RichText::new("Asks for your password once.").weak());
                }
            });
            if install {
                let dir = std::env::temp_dir().join("nd104-rules");
                let _ = std::fs::create_dir_all(&dir);
                for (n, body) in UDEV_RULES { let _ = std::fs::write(dir.join(n), body); }
                let cmd = format!("cp {}/*.rules /etc/udev/rules.d/ && udevadm control --reload && udevadm trigger", dir.display());
                let ok = std::process::Command::new("pkexec").args(["sh", "-c", &cmd]).status().is_ok_and(|s| s.success());
                self.say(if ok { "Device rules installed. Unplug and replug (or reconnect Bluetooth) if it still isn't found." } else { "Not installed (cancelled?)." });
            }
        }
        if cfg!(windows) {
            card(ui, "Windows: update-mode driver", |ui| {
                ui.label("Installing firmware needs Windows' own WinUSB driver on the keyboard's and screen's update mode, once each (Linux and macOS don't). This program sets it up by itself: the first time you install, Windows asks \"Do you want to allow this app to make changes?\" - click Yes. Nothing else to do.");
                ui.label("If that prompt was refused, press \"Install USB driver\" at the top of this window (it shows while the keyboard or screen is in update mode without its driver). If that fails too, do it by hand with Zadig (the install shows these steps when needed): Options -> List All Devices, pick USB ID 5542 0104 (keyboard update mode) or 5542 1000 (screen update mode, \"DFU bootloader\"), WinUSB, Install Driver. Never pick 5542 0001 (\"ND104 screen\") or 6D67 016C (the keyboard): those are the normal connections.");
                ui.label(RichText::new("Zadig is the standard free tool for this (it's what most keyboard and microcontroller tools use).").weak());
                if ui.link("Get Zadig").clicked() { let _ = open::that("https://zadig.akeo.ie/"); }
            });
        }
    }

    fn firmware_page(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        heading(ui, "Firmware");
        card(ui, "How full", |ui| {
            self.screen_space(ui, ctx);
            ui.label(RichText::new("The screen: your selection on the Screens page (sizes next to each screen there).").color(SUBTLE));
            use nd104_core::kbfirmware::Which;
            let (u, b) = Which::Bridge.space();
            let (o, _) = Which::Official.space();
            space_meter(ui, "Keyboard chip program space", u, b, "");
            ui.label(RichText::new(format!("The keyboard chip (keys, lights, Bluetooth): screen-link firmware {}, the original {}; the screen-link part adds {}.",
                                           kb_text(u), kb_text(o), kb_text(u.saturating_sub(o)))).color(SUBTLE));
        });
        card(ui, "Official screen firmware", |ui| {
            ui.colored_label(GREEN, "✅ Included with the program: the official screen firmware V1.2.2");
            ui.label("Custom builds start from it, and Restore puts it back exactly as it came.");
        });
        let inst = firmware::installed();
        let mut dfu = false;
        card(ui, "Update mode", |ui| {
            ui.label("Installing puts the screen into update mode by itself. To do it by hand (same as holding Fn + F13):");
            if ui.button("Put the screen in update mode").clicked() { dfu = true; }
        });
        if dfu {
            let ok = nd104_core::device::Device::screen().is_ok_and(|scr| nd104_core::protocol::enter_update_mode(&scr));
            self.say(if ok { "The screen is going into update mode (it shows \"DFU bootloader\")." } else { "The screen didn't answer: hold Fn + F13 instead." });
        }
        card(ui, "On the keyboard", |ui| {
            match &inst {
                Some(v) => {
                    let t = v.get("time").and_then(|t| t.as_f64()).map(|t| t as i64).and_then(|t| chrono::DateTime::from_timestamp(t, 0))
                        .map(|d| d.with_timezone(&chrono::Local).format("%b %e %Y, %l:%M %p").to_string()).unwrap_or_default();
                    ui.label(format!("Custom firmware from this app, installed {t}."));
                }
                None => { ui.label("The official firmware (or one this app didn't install)."); }
            }
            ui.horizontal(|ui| {
                if ui.add_enabled(!self.busy(), egui::Button::new("Restore official firmware")).clicked() { self.install_firmware(ctx, true, false); }
                if ui.add_enabled(!self.busy(), egui::Button::new("Repair fonts & graphics")).on_hover_text("Text or the clock digits show as empty boxes? This writes the official fonts & pictures file again (about 2 minutes; a copy of the old one is saved first when possible).").clicked() { self.repair_graphics(ctx); }
            });
            ui.label(RichText::new("You'll hold Fn + F13 until the screen says \"DFU bootloader\". The update mode can't be overwritten, \
                                    so a failed install is always fixable by doing it again.").weak());
        });
        // the keyboard's own chip (keys, lights, Bluetooth / 2.4G): both firmwares are included with the program
        use nd104_core::kbfirmware::{self, Which};
        let mut kb_go: Option<Which> = None;
        card(ui, "Keyboard firmware (keys, lights, Bluetooth)", |ui| {
            match kbfirmware::installed() {
                Some((w, t)) => {
                    let name = if w == "bridge" { Which::Bridge.name() } else { Which::Official.name() };
                    let when = chrono::DateTime::from_timestamp(t, 0).map(|d| d.with_timezone(&chrono::Local).format("%b %e %Y, %l:%M %p").to_string()).unwrap_or_default();
                    ui.label(format!("Installed by this app: {name}, {when}."));
                }
                None => { ui.label("Not installed by this app yet (the original firmware, unless you changed it elsewhere)."); }
            }
            ui.label("Screen-link: the screen's Settings can change the lighting, connection (USB, Bluetooth 1-3, 2.4G; a Bluetooth slot keeps searching until a computer pairs), Win/Mac, Win lock, NKRO and sleep time with no computer, so you never need the key combinations. Original: the official V3.0.14, exactly as it came.");
            ui.horizontal(|ui| {
                if ui.add_enabled(!self.busy(), egui::Button::new("Install the screen-link firmware")).clicked() { kb_go = Some(Which::Bridge); }
                if ui.add_enabled(!self.busy(), egui::Button::new("Restore the original firmware")).clicked() { kb_go = Some(Which::Official); }
            });
            ui.label(RichText::new("Each install is first run through the built-in emulator's safety check (boots, USB, every key, the knob, \
                                    and Left Shift + Right Shift + B still reaching update mode). The keyboard then goes into update mode by itself (keep the USB cable in); \
                                    only if it doesn't, you're asked to press Left Shift + Right Shift + B. \
                                    The bootloader and your saved settings are never written, so you can always switch back.").weak());
        });
        if let Some(w) = kb_go { self.install_keyboard(ctx, w); }
    }

    fn install_keyboard(&mut self, ctx: &egui::Context, w: nd104_core::kbfirmware::Which) {
        use nd104_core::kbfirmware::{self, Which};
        self.start(ctx, if w == Which::Bridge { "Install keyboard firmware (screen-link)" } else { "Restore the original keyboard firmware" }, move |log, prog, cancel| {
            log("Checking it in the emulator first (about 20 s)...");
            let current = match kbfirmware::installed() { Some((k, _)) if k == "bridge" => Which::Bridge, _ => Which::Official };
            let mut running = nd104_kbemu::session::Session::new(current.bytes());
            let (rep, _) = nd104_kbemu::flash::simulate(&mut running, w.bytes(), w.key(), &mut |l| if l.starts_with("FAIL") || l.starts_with("==") { log(l) });
            if !rep.safe { return Err("The emulator safety check failed, so nothing was installed.".into()); }
            log("Emulator check passed.");
            kbfirmware::flash(w, &mut |p| prog(p), &mut |s| log(s), &|| cancel.load(std::sync::atomic::Ordering::Relaxed)).map_err(|e| e.to_string())?;
            Ok(format!("{} is installed.", w.name()))
        });
    }
}

/// Brightness, effect, speed and colour of one light (the keys or the underglow). `mine` = the user's own effects, which
/// come after the official ones.
fn light_controls(ui: &mut egui::Ui, id: &str, l: &mut p::Lighting, effects: &[&str], mine: &[String]) {
    ui.push_id(id, |ui| {
        ui.add(egui::Slider::new(&mut l.bright, 0..=255).text("Brightness"));
        let name_of = |e: u8| -> String { effects.get(e as usize).map(|s| s.to_string()).or_else(|| mine.get((e as usize).wrapping_sub(effects.len())).map(|n| format!("✨ {n}"))).unwrap_or_else(|| format!("Effect {e}")) };
        egui::ComboBox::from_label("Effect").selected_text(name_of(l.effect)).show_ui(ui, |ui| {
            for (i, n) in effects.iter().enumerate() { ui.selectable_value(&mut l.effect, i as u8, *n); }
            for (k, n) in mine.iter().enumerate() { ui.selectable_value(&mut l.effect, (effects.len() + k) as u8, format!("✨ {n}")); }
        });
        ui.add(egui::Slider::new(&mut l.speed, 0..=255).text("Speed"));
        ui.add(egui::Slider::new(&mut l.hue, 0..=255).text("Colour"));
        ui.add(egui::Slider::new(&mut l.sat, 0..=255).text("Saturation"));
        let (r, g, b) = hsv(l.hue, l.sat);
        ui.horizontal(|ui| { ui.label("Colour:"); ui.label(RichText::new("■■■■■").color(Color32::from_rgb(r, g, b)).size(22.0)); });
    });
}

/// Send only what changed, with `set` = p::rgb_set (keys) or p::bar_set (underglow). False = the keyboard wasn't reached.
fn send_lighting<E>(before: &p::Lighting, l: &p::Lighting, set: impl Fn(&device::Device, u8, &[u8]) -> Result<(), E>) -> bool {
    let Ok(kb) = device::Device::keyboard() else { return false };
    let mut ok = true;
    if l.bright != before.bright { ok &= set(&kb, p::BRIGHT, &[l.bright]).is_ok(); }
    if l.effect != before.effect { ok &= set(&kb, p::EFFECT, &[l.effect]).is_ok(); }
    if l.speed != before.speed { ok &= set(&kb, p::SPEED, &[l.speed]).is_ok(); }
    if l.hue != before.hue || l.sat != before.sat { ok &= set(&kb, p::COLOR, &[l.hue, l.sat]).is_ok(); }
    ok
}

fn hsv(h: u8, s: u8) -> (u8, u8, u8) {
    let (h, s) = (h as f32 / 255.0 * 6.0, s as f32 / 255.0);
    let i = h.floor() as i32 % 6;
    let f = h - h.floor();
    let (p, q, t) = (1.0 - s, 1.0 - s * f, 1.0 - s * (1.0 - f));
    let (r, g, b) = match i { 0 => (1.0, t, p), 1 => (q, 1.0, p), 2 => (p, 1.0, t), 3 => (p, q, 1.0), 4 => (t, p, 1.0), _ => (1.0, p, q) };
    ((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
}


fn str_list(cfg: &Config, key: &str) -> Vec<String> {
    cfg.get("apps", key).and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}

/// ND104_TOUR: where the tour is.
struct Tour { dir: std::path::PathBuf, step: usize, at: u32, saved: u32 }
/// One tour step: show `page` (and screen), still for `hold` frames, scroll down `scroll` frames at `speed`, still `tail`.
struct TourStep { page: Page, screen: Option<usize>, hold: u32, scroll: u32, speed: f32, tail: u32 }
fn tour_steps(order: &[String]) -> Vec<TourStep> {
    let mut v = Vec::new();
    for (pg, _) in PAGES {
        if pg == Page::Screens {
            for i in 0..order.len() { v.push(TourStep { page: pg, screen: Some(i), hold: 14, scroll: 30, speed: 45.0, tail: 6 }); }
        } else {
            v.push(TourStep { page: pg, screen: None, hold: 20, scroll: 45, speed: 45.0, tail: 10 });
        }
    }
    v
}

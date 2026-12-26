//! 🎬 Showcase: a second emulator, just the screen, that always runs the latest firmware with EVERY screen and clock
//! face (no program-space limit: that build only fits the emulator, which has more flash than the real screen). While
//! it runs, the engine's live data (time, weather, music, radar...) goes to it. Record it, and drive it from here.
//! The main Emulator page (Chilkey's original firmware by default) is a separate emulator and isn't touched.

use super::*;
use std::sync::{Arc, Mutex};
use nd104_core::config;

/// Where the showcase firmware is kept, and the source version it was built from.
fn fw_file() -> std::path::PathBuf { paths::config_dir().join("firmware").join("nd104-showcase.bin") }
fn fw_stamp() -> std::path::PathBuf { paths::config_dir().join("firmware").join("nd104-showcase.version") }

#[derive(Default)]
pub struct ShowUi {
    /// The showcase emulator (made the first time its page opens; paused while the page is closed).
    panel: Option<nd104_kbemu::gui::EmuPanel>,
    running: bool,
    /// What's happening (building, installing, errors).
    status: Arc<Mutex<String>>,
    busy: Arc<std::sync::atomic::AtomicBool>,
    /// The open showcase, for a background build to put the newest firmware on.
    handle: Arc<Mutex<Option<nd104_kbemu::gui::EmuHandle>>>,
    /// The clock face shown by "Next clock face".
    face: u8,
    /// Scrolling on the screen picture, gathered until it makes a knob step.
    scroll: f32,
    rec_msg: Option<String>,
}

/// Every screen and clock face on (your own ticks on the Screens page stay as they are).
fn everything(o: &config::FirmwareOptions) -> config::FirmwareOptions {
    let mut o = o.clone();
    for (k, v) in o.features.iter_mut() { if k != "storage" { *v = true; } }
    for k in config::ORDER_CODES.iter().map(|c| c.0.to_string()) { if !o.order.contains(&k) { o.order.push(k); } }
    o
}

fn up_to_date() -> bool {
    std::fs::read_to_string(fw_stamp()).ok().map(|v| v.trim().to_string()) == Some(firmware::source_version()) && fw_file().exists()
}

impl App {
    /// Make sure the latest everything-on build exists (built in the background when the source changed), and put it
    /// on the showcase screen once the showcase is open. Called when Studio starts, so it's ready before it's opened.
    pub(crate) fn show_prepare(&mut self) {
        if up_to_date() || self.show.busy.swap(true, Ordering::AcqRel) { return; }
        let (status, busy, handle) = (self.show.status.clone(), self.show.busy.clone(), self.show.handle.clone());
        let o = everything(&self.opts);
        std::thread::spawn(move || {
            let say = |m: &str| *status.lock().unwrap() = m.to_string();
            let r = (|| -> Result<(), String> {
                say("Getting every screen and clock face ready (about a minute, only after an update)…");
                firmware::ensure_tools(&mut |_s| {}).map_err(|e| e.to_string())?;
                let off = firmware::official_path().map_err(|e| e.to_string())?;
                firmware::build_unlimited(&off, &o, &fw_file(), &mut |_| {}).map_err(|e| e.to_string())?;
                let _ = std::fs::write(fw_stamp(), firmware::source_version());
                let h = handle.lock().unwrap().clone();
                if let Some(h) = h {                          // the showcase is already open: put it on now
                    say("Putting every screen on the showcase…");
                    h.install_screen_firmware(&std::fs::read(fw_file()).map_err(|e| e.to_string())?, &mut |_| {})?;
                }
                Ok(())
            })();
            match r { Ok(()) => say(""), Err(e) => say(&format!("Couldn't get every screen ready: {e}")) }
            busy.store(false, Ordering::Release);
        });
    }

    /// Opening the Showcase page: run it (made the first time, resumed after), with the live data going to it.
    pub(crate) fn show_start(&mut self) {
        if self.show.panel.is_none() {
            let ready = up_to_date();
            let o = nd104_kbemu::gui::EmuOptions {
                keyboard_fw: emu_keyboard_fw(&self.cfg),
                // every screen when the build is ready; until then Chilkey's screen firmware (show_prepare swaps it)
                screen_mcu: if ready { Some(fw_file().display().to_string()) } else { firmware::official_path().ok().map(|p| p.display().to_string()) },
                screen_ui: firmware::official_ui_path().ok().map(|p| p.display().to_string()),
                profile: Some("showcase".into()),
                port: Some(device::emu::SHOWCASE_PORT),
            };
            match nd104_kbemu::gui::EmuPanel::try_new(o) {
                Ok(p) => { *self.show.handle.lock().unwrap() = Some(p.handle()); self.show.panel = Some(p); }
                Err(e) => { *self.show.status.lock().unwrap() = format!("The showcase couldn't start: {e}"); return; }
            }
            if !ready && !self.show.busy.load(Ordering::Relaxed) {
                // (a build that finished before the showcase existed: put it on)
                if up_to_date() { if let Some(h) = self.show.handle.lock().unwrap().clone() { let f = fw_file(); std::thread::spawn(move || { if let Ok(b) = std::fs::read(f) { let _ = h.install_screen_firmware(&b, &mut |_| {}); } }); } }
                else { self.show_prepare(); }
            }
        } else if let Some(p) = &self.show.panel {
            p.set_paused(false);
            if !up_to_date() { self.show_prepare(); }      // the source changed since: the newest goes on when built
        }
        self.show.running = true;
        // live data goes to the showcase now (the engine notices within a second)
        let _ = device::emu::set_target_showcase(true);
        self.target_emu = false;
    }

    /// Leaving the Showcase page: pause it (no CPU) and give the live data back to the real keyboard.
    pub(crate) fn show_stop(&mut self) {
        if let Some(p) = &self.show.panel { p.set_paused(true); }
        self.show.running = false;
        let _ = device::emu::set_target_showcase(false);
    }

    pub(crate) fn show_running(&self) -> bool { self.show.running }

    /// Recording right now (then it keeps running even off its page).
    pub(crate) fn show_recording(&self) -> bool { self.show.panel.as_ref().is_some_and(|p| p.record_now().is_some()) }

    pub(crate) fn showcase_page(&mut self, ui: &mut egui::Ui, _ctx: &egui::Context) {
        ui.label(RichText::new("Showcase").size(22.0).strong().color(Color32::WHITE));
        ui.label(RichText::new("Every screen and clock face, ready to go and to record. This is its own emulator (separate from the Emulator page) \
                                that always has your newest screens on it, all at once. Drive it with the buttons or the arrow keys, press Record, done.").color(SUBTLE));
        ui.add_space(8.0);
        let busy = self.show.busy.load(Ordering::Relaxed);
        if !self.show.running {
            let st = self.show.status.lock().unwrap().clone();
            ui.colored_label(AMBER, if st.is_empty() { "Starting…".to_string() } else { st });
            return;
        }
        let mut goto: Option<&str> = None;
        let mut page_step: Option<bool> = None;
        // the keyboard drives it too (handy while recording): arrows left/right = screen, up/down = turn, Enter = press,
        // Backspace / Esc = Calc
        let (k_left, k_right, k_up, k_down, k_enter, k_back) = ui.input(|i| (i.key_pressed(egui::Key::ArrowLeft), i.key_pressed(egui::Key::ArrowRight),
            i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown), i.key_pressed(egui::Key::Enter),
            i.key_pressed(egui::Key::Backspace) || i.key_pressed(egui::Key::Escape)));
        // S = screenshot, G = start a GIF, V = start a video (a recording is stopped with its button, or the same key)
        let (k_shot, k_gif, k_video) = if ui.ctx().wants_keyboard_input() { (false, false, false) } else {
            ui.input(|i| (i.key_pressed(egui::Key::S), i.key_pressed(egui::Key::G), i.key_pressed(egui::Key::V))) };
        if k_left { page_step = Some(false); }
        if k_right { page_step = Some(true); }
        let mut face = false;
        // as big as fits with the buttons and the screen list still in view
        let room_h = ui.ctx().content_rect().height() - 420.0;
        let w = ui.available_width().min(960.0).min((room_h * 320.0 / 172.0).max(480.0));
        let s = self.show.status.lock().unwrap().clone();
        if let Some(p) = self.show.panel.as_mut() {
            let resp = p.screen_view(ui, w).on_hover_text("Scroll = turn the knob, click = press it. Keys: ← → screen, ↑ ↓ turn, Enter press, Backspace Calc, S screenshot, G GIF, V video");
            if resp.hovered() {
                self.show.scroll += ui.input(|i| i.smooth_scroll_delta.y);
                while self.show.scroll >= 30.0 { self.show.scroll -= 30.0; p.knob_turn(-1); }
                while self.show.scroll <= -30.0 { self.show.scroll += 30.0; p.knob_turn(1); }
            } else { self.show.scroll = 0.0; }
            if k_up { p.knob_turn(-1); }
            if k_down { p.knob_turn(1); }
            if k_enter { p.knob_click_now(); }
            if k_back { p.calc_tap(); }
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button("◀  Screen").on_hover_text("The previous screen (key ←)").clicked() { page_step = Some(false); }
                if ui.button("Screen  ▶").on_hover_text("The next screen (key →)").clicked() { page_step = Some(true); }
                ui.add_space(8.0);
                if ui.button("⟲  Turn").on_hover_text("Turn the knob left (key ↑)").clicked() { p.knob_turn(-1); }
                if ui.button("Press").on_hover_text("Press the knob (key Enter)").clicked() { p.knob_click_now(); }
                if ui.button("Turn  ⟳").on_hover_text("Turn the knob right (key ↓)").clicked() { p.knob_turn(1); }
                if ui.button("Calc").on_hover_text("The Calc key: back (key Backspace)").clicked() { p.calc_tap(); }
                ui.add_space(12.0);
                match p.record_now() {
                    Some((f, secs, _)) => {
                        let what = if f.extension().is_some_and(|e| e == "gif") { "GIF" } else { "video" };
                        if ui.add(egui::Button::new(RichText::new(format!("⏹  Stop the {what} ({secs:.0} s)")).color(Color32::from_rgb(255, 110, 110))).min_size(egui::vec2(200.0, 30.0))).clicked()
                            || k_gif || k_video { p.record_stop(); }
                    }
                    None => {
                        if ui.add_enabled(!busy, primary("⏺  Record video").min_size(egui::vec2(130.0, 30.0))).on_hover_text("A video of the screen: MP4, 1280 x 688, real speed, saved in your Videos folder (key V)").clicked() || (k_video && !busy) {
                            p.record_start(nd104_kbemu::gui::recording_path());
                        }
                        if ui.add_enabled(!busy, egui::Button::new("⏺  Record GIF").min_size(egui::vec2(110.0, 30.0))).on_hover_text("An animated GIF of the screen: 640 x 344, 25 frames a second, for GitHub. Saved in your Videos folder (key G)").clicked() || (k_gif && !busy) {
                            p.record_start(nd104_kbemu::gui::gif_path());
                        }
                    }
                }
                if ui.add(egui::Button::new("📷  Screenshot").min_size(egui::vec2(110.0, 30.0))).on_hover_text("Save what the screen shows now as a PNG (1280 x 688, sharp pixels) in your Pictures folder (key S)").clicked() || k_shot {
                    self.show.rec_msg = Some(p.screenshot(&nd104_kbemu::gui::screenshot_path(), 4).unwrap_or_else(|e| format!("Screenshot failed: {e}")));
                }
                ui.add_space(12.0);
                ui.label(RichText::new("It pauses when you leave this page (the live data goes back to your keyboard).").color(SUBTLE));
            });
            if let Some(r) = p.record_result() { self.show.rec_msg = Some(match r { Ok(m) => m, Err(e) => format!("Recording failed: {e}") }); }
            if let (Some(h), _) = p.screen_status() { ui.colored_label(RED, format!("The emulated screen stopped: {h}")); }
        }
        let mut private = self.cfg.bool("showcase", "hide_personal", false);
        if ui.checkbox(&mut private, "Hide my personal details while recording").on_hover_text("The Wi-Fi screen shows \"Home Wi-Fi\" and a made-up address instead of your network's name and IP. Your weather town comes from Setup.").changed() {
            self.cfg.set("showcase", "hide_personal", private);
            let _ = self.cfg.save();
        }
        if !s.is_empty() { ui.colored_label(AMBER, s); }
        if let Some(m) = &self.show.rec_msg { ui.colored_label(GREEN, m); }
        ui.add_space(8.0);
        ui.label(RichText::new("Go to a screen").strong());
        ui.label(RichText::new("Tip: screens the computer draws (System, Wi-Fi, Pet, the apps...) take 2-5 s to appear here: the emulated keyboard link is \
                                slower than a real cable. Switch, wait for the drawing, then show it (trim the wait out later). Give it a minute after \
                                starting for the pictures (album art, map, pet) to arrive. The pet, fish tank and notes here are your real ones (the same engine \
                                feeds both): what you do to them here happens to them.").color(SUBTLE));
        ui.horizontal_wrapped(|ui| {
            for (key, name, _, _) in SCREENS {
                if ui.button(name).clicked() { goto = Some(key); }
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button("Next clock face ▶").on_hover_text("Shows the clock with the next of all the faces").clicked() { face = true; }
            ui.label(RichText::new(format!("face {} of {}", self.show.face as usize + 1, CLOCK_NAMES.len())).color(SUBTLE));
        });
        if let Some(next) = page_step {
            // the engine switches screens (it's pointed at the showcase while it runs)
            std::thread::spawn(move || { let _ = nd104_core::remote::send(if next { "next" } else { "prev" }); });
        }
        if let Some(k) = goto {
            // the engine knows how to switch screens (it's pointed at the showcase while it runs)
            let k = k.to_string();
            std::thread::spawn(move || { let _ = nd104_core::remote::send(&format!("goto {k}")); });
        }
        if face {
            self.show.face = (self.show.face + 1) % CLOCK_NAMES.len() as u8;
            let key = CLOCK_NAMES[self.show.face as usize].0;
            let n = config::CLOCK_STYLES.iter().position(|k| *k == key).unwrap_or(0) as u8;
            std::thread::spawn(move || {
                let _ = nd104_core::remote::send("goto clock");
                if let Ok(kb) = device::Device::keyboard() { let _ = kb.np(&[30, n, 0, 0, 0, 0]); }
            });
        }
    }
}

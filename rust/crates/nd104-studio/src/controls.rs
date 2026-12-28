//! The Controls page: which keys control the screens, for a knob that was remapped. Click a box, then turn the knob or
//! press the key: it's heard by the screen (it knows exactly what the keyboard sent) and by this window.
use super::*;
use nd104_core::controls::{self, ACTIONS};

/// What a box shows when it isn't changed: what the keyboard comes with.
const DEFAULTS: [&str; 6] = ["Volume down (default)", "Volume up (default)", "Mute (default)", "Calculator (default)", "Fn + knob (default)", "Fn + knob (default)"];
const LISTEN_FOR: Duration = Duration::from_secs(15);

/// A box is waiting for a key.
pub struct Listen {
    row: usize,
    since: Instant,
    /// what the screen heard (Err = a key that can't be used); its thread stops when `on` goes false
    screen: Shared<Option<Result<u8, ()>>>,
    screen_answers: Arc<AtomicBool>,
    on: Arc<AtomicBool>,
    /// what this window heard. It can mix up the number pad with the digits, so the screen gets a moment to say it better.
    window: Option<(u8, Instant)>,
}

impl Drop for Listen { fn drop(&mut self) { self.on.store(false, Ordering::Relaxed); } }

impl Listen {
    fn start(row: usize, ctx: &egui::Context) -> Listen {
        let l = Listen { row, since: Instant::now(), screen: Default::default(), screen_answers: Default::default(), on: Arc::new(AtomicBool::new(true)), window: None };
        let _ = controls::computer_key();                       // forget what was pressed before the click
        let (heard, answers, on, ctx) = (l.screen.clone(), l.screen_answers.clone(), l.on.clone(), ctx.clone());
        std::thread::spawn(move || {
            let Ok(dev) = device::Device::screen_or_keyboard() else { return };
            let Some(before) = p::last_key(&dev) else { return };
            answers.store(true, Ordering::Relaxed);
            while on.load(Ordering::Relaxed) {
                if let Some(now) = p::last_key(&dev) {
                    if now != before {
                        *heard.lock().unwrap() = Some(controls::from_frame(now.1).ok_or(()));
                        ctx.request_repaint();
                        return;
                    }
                }
                std::thread::sleep(Duration::from_millis(30));
            }
        });
        l
    }

    /// Takes the keys away from the window (Space or Enter would press buttons) and notes the first one.
    pub fn take_keys(&mut self, raw: &mut egui::RawInput) {
        let mut got = controls::computer_key();                 // first: on Windows it tells the number pad apart
        raw.events.retain(|e| match e {
            egui::Event::Key { key, physical_key, pressed, .. } => {
                if *pressed && got.is_none() { got = controls::from_name(physical_key.unwrap_or(*key).name()); }
                false
            }
            egui::Event::Text(_) | egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_) => false,
            _ => true,
        });
        if let (None, Some(k)) = (self.window, got) { self.window = Some((k, Instant::now())); }
    }

    /// The key, once it's certain. Err = heard one that can't be used.
    fn heard(&self) -> Option<Result<u8, ()>> {
        if let Some(k) = *self.screen.lock().unwrap() { return Some(k); }
        let wait = if self.screen_answers.load(Ordering::Relaxed) { Duration::from_millis(1200) } else { Duration::ZERO };
        self.window.filter(|w| w.1.elapsed() >= wait).map(|w| Ok(w.0))
    }
}

impl App {
    /// Asks the keyboard now and then who gets the knob's own keys (it can change with Calculator + knob press).
    fn ask_knob_mode(&mut self, ctx: &egui::Context) {
        if self.listen.is_some() || self.knob_mode_at.is_some_and(|t| t.elapsed() < Duration::from_secs(4)) { return; }
        self.knob_mode_at = Some(Instant::now());
        let (mode, ctx) = (self.knob_mode.clone(), ctx.clone());
        std::thread::spawn(move || {
            let now = device::Device::keyboard().ok().and_then(|kb| controls::computer_mode(&kb).ok().flatten());
            *mode.lock().unwrap() = now;
            ctx.request_repaint_after(Duration::from_secs(4));
        });
    }

    /// The knob press (Mute) and Calculator never reach the screen: say so, with the button that changes it.
    fn knob_mode_notice(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        card(ui, "The knob press and Calculator don't reach the screen", |ui| {
            ui.colored_label(AMBER, "The keyboard now sends Volume, Mute and Calculator only to the computer, so they do nothing in the menus.");
            ui.label("If you give them to the screen, the computer stops getting them. Press Calculator and the knob together to switch back, any time.");
            ui.add_space(4.0);
            if ui.button("Use them on the screen").clicked() {
                let done = device::Device::keyboard().ok().and_then(|kb| controls::use_screen_mode(&kb).ok()) == Some(true);
                if done { *self.knob_mode.lock().unwrap() = Some(false); }
                self.say(if done { "Done: the knob press and Calculator now work on the screen." } else { "The keyboard didn't answer. Press Calculator and the knob together instead." });
            }
        });
    }

    pub(super) fn controls(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        heading(ui, "Controls");
        ui.label(RichText::new("✅ Recommended: use the knob.").color(GREEN).strong());
        ui.label("Turn it to move, press it to select, press Calculator to go back, and hold Fn while turning to change screens. \
                  With the keys the keyboard comes with, there's nothing to set here.");
        ui.add_space(4.0);
        ui.label("If you gave the knob other keys, start with the big button: it finds them for you. \
                  To set one yourself, click its box, then turn the knob or press the key you want. The keys keep doing their job on the computer too, also while you're in a menu.");
        ui.add_space(8.0);
        self.ask_knob_mode(ctx);
        let mut keys = self.opts.controls;
        if let Some(l) = &self.listen {
            let row = l.row;
            match l.heard() {
                Some(Ok(k)) => { keys[row] = controls::unless_default(row, k); self.listen = None; }
                Some(Err(())) => { self.listen = None; self.say("The screens can't use that one. Pick a single key, not a shortcut or a macro."); }
                None if l.since.elapsed() > LISTEN_FOR => { self.listen = None; self.say("Nothing was heard. Click the box and try again."); }
                None => ctx.request_repaint_after(Duration::from_millis(50)),
            }
        }
        // the first thing to press: big, and in a colour nothing else here has
        if ui.add_sized([420.0, 48.0], egui::Button::new(RichText::new("⌨  Read them from the keyboard").size(18.0).strong().color(Color32::BLACK)).fill(AMBER)).on_hover_text("Looks up which keys the knob and the Calculator button send now, and fills them in").clicked() {
            self.listen = None;
            match device::Device::keyboard().ok().and_then(|kb| controls::read_keyboard(&kb, keys).ok().flatten()) {
                None => self.say("Couldn't read the keyboard. Plug its cable in and try again."),
                Some(f) => {
                    keys = f.keys;
                    self.say(if f.unusable.is_empty() { "Read from the keyboard. Press Apply to put it on the screen.".to_string() }
                             else { format!("Read, but the screens can't use what's set for: {}. Pick a single key for it in your key map.", f.unusable.join(", ")) });
                }
            }
        }
        let to_computer = *self.knob_mode.lock().unwrap() == Some(true);
        if to_computer && controls::needs_screen_mode(&keys) { self.knob_mode_notice(ui); }
        ui.add_space(8.0);
        card(ui, "Control keys", |ui| {
            egui::Grid::new("controls").num_columns(4).spacing([18.0, 8.0]).show(ui, |ui| {
                for (i, (_, label, what)) in ACTIONS.iter().enumerate() {
                    ui.label(RichText::new(*label).strong());
                    let on = self.listen.as_ref().is_some_and(|l| l.row == i);
                    let text = if on { RichText::new(if i < 2 { "Turn the knob…" } else { "Press the key…" }).color(Color32::BLACK) }
                               else { RichText::new(controls::key_name(keys[i]).unwrap_or(DEFAULTS[i])) };
                    let mut b = egui::Button::new(text).min_size(egui::vec2(230.0, 30.0));
                    if on { b = b.fill(GREEN); }
                    let r = ui.add(b).on_hover_text(if on { "Click again to stop" } else { "Click, then turn the knob or press the key" });
                    if r.clicked() { self.listen = if on { None } else { Some(Listen::start(i, ctx)) }; }
                    r.surrender_focus();                       // the key itself must not press the box again
                    if ui.add_enabled(keys[i] != 0, egui::Button::new("Default")).clicked() { keys[i] = 0; self.listen = None; }
                    ui.label(*what);
                    ui.end_row();
                }
            });
            ui.add_space(6.0);
            if ui.button("All back to default").clicked() { keys = [0; 6]; self.listen = None; }
        });
        if (0..6).any(|i| keys[i] != 0 && keys[..i].contains(&keys[i])) { ui.colored_label(AMBER, "The same key is set twice: only the first one will work."); }
        if keys.iter().any(|k| controls::is_typing_key(*k)) { ui.colored_label(AMBER, "You set a key you type with: you won't be able to type it on the Notes and Dice screens."); }
        if keys != [0; 6] && !self.opts.on("hide_volume") { ui.colored_label(AMBER, "These need \"Hide knob pop-ups\" turned on (Screens page)."); }
        if keys != self.opts.controls { self.opts.controls = keys; self.save_firmware_opts(); }
        ui.add_space(8.0);
        self.apply_row(ui, ctx);
        ui.add_space(4.0);
        ui.label("If the keys do nothing on the keyboard, turn on \"typed keys on screen\" with Fn + Right Shift + Delete.");
    }
}

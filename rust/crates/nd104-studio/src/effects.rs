//! ✨ Effects: design your own lighting effects for the keys and the underglow, preview them live, try them in the
//! emulator and install them on the keyboard chip (custom-fx: nd104-kbemu src/customfx.rs + src/patches/custom-fx.S).
//! They become part of the keyboard's own effect lists, after the official ones: keys 51, 52, ... (Fn + ]) and underglow
//! 44, 45, ... (Fn + Right Shift + ]), so they work with no computer, saved like any other effect.
use super::*;
use nd104_kbemu::customfx::{self, Design, Light, Pattern, Target};

const SAVED: &str = "lighting_effects.json";
const INSTALLED: &str = "lighting_effects_installed.json";

pub struct FxUi {
    pub designs: Vec<Design>,
    sel: usize,
    /// What's on the keyboard (the list at the last install), None = never installed from here.
    installed: Option<Vec<Design>>,
    paint_color: [u8; 3],
    /// Preview: the keyboard's brightness, speed and colour settings, and the clock.
    pv_bright: u8,
    pv_speed: u8,
    pv_hue: u8,
    t0: Instant,
    preset: usize,
    saved_at: Option<Instant>,
    dirty: bool,
    /// An install job was started: re-read what is on the keyboard when it ends.
    pending: bool,
    /// The emulator's keyboard drawing (preview mode: nothing runs), and which side it shows.
    view: Option<nd104_kbemu::gui::EmuPanel>,
    underside: bool,
}

fn load<T: serde::de::DeserializeOwned>(name: &str) -> Option<T> {
    serde_json::from_str(&std::fs::read_to_string(paths::config_dir().join(name)).ok()?).ok()
}
fn store_json<T: serde::Serialize>(name: &str, v: &T) -> Result<(), String> {
    let s = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    paths::write_atomic(&paths::config_dir().join(name), s.as_bytes()).map_err(|e| e.to_string())
}

impl FxUi {
    pub fn load() -> FxUi {
        let designs: Vec<Design> = load(SAVED).unwrap_or_else(|| {
            // first visit: two to play with
            let p = customfx::presets();
            vec![p[0].clone(), p[12].clone()]
        });
        FxUi { designs, sel: std::env::var("ND104_FX_SEL").ok().and_then(|v| v.parse().ok()).unwrap_or(0), installed: load(INSTALLED), paint_color: [255, 60, 160], pv_bright: 255, pv_speed: 128, pv_hue: 0,
               t0: Instant::now(), preset: 0, saved_at: None, dirty: false, pending: false, view: None, underside: std::env::var("ND104_FX_BACK").is_ok() }
    }

    /// Keyboard effect number of design `i` (keys from 51, underglow from 44), in list order per light.
    fn number(list: &[Design], i: usize) -> u8 {
        let t = list[i].target;
        let k = list[..i].iter().filter(|d| d.target == t).count() as u8;
        if t == Target::Keys { customfx::KEYS_FIRST + k } else { customfx::BAR_FIRST + k }
    }

    fn split(list: &[Design]) -> (Vec<customfx::FxData>, Vec<customfx::FxData>) {
        (list.iter().filter(|d| d.target == Target::Keys).map(|d| d.compile()).collect(),
         list.iter().filter(|d| d.target == Target::Underglow).map(|d| d.compile()).collect())
    }

    /// The installed effect number for a design with this name and light, if it's on the keyboard.
    fn installed_number(&self, d: &Design) -> Option<u8> {
        let inst = self.installed.as_ref()?;
        let i = inst.iter().position(|x| x.name == d.name && x.target == d.target)?;
        Some(Self::number(inst, i))
    }
}

/// Names of the custom effects on the keyboard (for the Keyboard page's effect list), keys or underglow.
pub fn installed_names(t: Target) -> Vec<String> {
    let inst: Vec<Design> = load(INSTALLED).unwrap_or_default();
    if !matches!(nd104_core::kbfirmware::installed(), Some((k, _)) if k == nd104_core::kbfirmware::CUSTOM_KEY) { return vec![]; }
    inst.into_iter().filter(|d| d.target == t).map(|d| d.name).collect()
}



impl App {
    pub(crate) fn effects_page(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        heading(ui, "Lighting effects");
        ui.label(RichText::new("Make your own effects for the keys and the underglow (light bar + the strips underneath). They're stored on the keyboard \
                                itself, after the official ones: Fn + ] steps through the key effects, Fn + Right Shift + ] the underglow ones. They work with \
                                no computer, and the keyboard's brightness, speed and colour keys still apply.").color(SUBTLE));
        ui.add_space(8.0);
        if self.fx.pending && !self.busy() { self.fx.installed = load(INSTALLED); self.fx.pending = false; }
        if self.fx.designs.is_empty() { self.fx.designs.push(Design::default()); }
        self.fx.sel = self.fx.sel.min(self.fx.designs.len() - 1);
        let before = self.fx.designs.clone();

        ui.horizontal_top(|ui| {
            // ---- the list
            ui.vertical(|ui| {
                ui.set_width(250.0);
                card(ui, "Your effects", |ui| {
                    for (t, title) in [(Target::Keys, "Keys"), (Target::Underglow, "Underglow")] {
                        ui.label(RichText::new(title).color(SUBTLE).small());
                        let mut any = false;
                        for i in 0..self.fx.designs.len() {
                            if self.fx.designs[i].target != t { continue; }
                            any = true;
                            let d = &self.fx.designs[i];
                            let n = FxUi::number(&self.fx.designs, i);
                            let on_kb = self.fx.installed_number(d) == Some(n) && self.fx.installed.as_ref().is_some_and(|l| l.iter().any(|x| x == d));
                            let txt = format!("{n:>3}  {}{}", d.name, if on_kb { "" } else { "  •" });
                            if ui.add(egui::Button::selectable(self.fx.sel == i, txt)).on_hover_text(if on_kb { "On the keyboard" } else { "Not on the keyboard yet (or changed since): Install to put it there" }).clicked() {
                                self.fx.sel = i;
                            }
                        }
                        if !any { ui.label(RichText::new("none yet").weak()); }
                        ui.add_space(4.0);
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("+ New").clicked() {
                            let t = self.fx.designs[self.fx.sel].target;
                            let n = self.fx.designs.len() + 1;
                            self.fx.designs.push(Design { name: format!("My effect {n}"), target: t, ..Design::default() });
                            self.fx.sel = self.fx.designs.len() - 1;
                        }
                        if ui.button("Duplicate").clicked() {
                            let mut d = self.fx.designs[self.fx.sel].clone();
                            d.name.push_str(" copy");
                            self.fx.designs.insert(self.fx.sel + 1, d);
                            self.fx.sel += 1;
                        }
                        if ui.add_enabled(self.fx.designs.len() > 1, egui::Button::new("Delete")).clicked() {
                            self.fx.designs.remove(self.fx.sel);
                            self.fx.sel = self.fx.sel.saturating_sub(1);
                        }
                        if ui.button("Move up").on_hover_text("Earlier in the keyboard's list").clicked() && self.fx.sel > 0 {
                            self.fx.designs.swap(self.fx.sel, self.fx.sel - 1);
                            self.fx.sel -= 1;
                        }
                        if ui.button("Move down").on_hover_text("Later in the keyboard's list").clicked() && self.fx.sel + 1 < self.fx.designs.len() {
                            self.fx.designs.swap(self.fx.sel, self.fx.sel + 1);
                            self.fx.sel += 1;
                        }
                    });
                    ui.add_space(6.0);
                    let presets = customfx::presets();
                    ui.label(RichText::new("Start from a ready-made one").color(SUBTLE).small());
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("fxpreset").width(150.0).selected_text(presets[self.fx.preset.min(presets.len() - 1)].name.clone()).show_ui(ui, |ui| {
                            for (i, p) in presets.iter().enumerate() { ui.selectable_value(&mut self.fx.preset, i, p.name.clone()); }
                        });
                        if ui.button("Add").clicked() {
                            let p = presets[self.fx.preset.min(presets.len() - 1)].clone();
                            self.fx.designs.push(p);
                            self.fx.sel = self.fx.designs.len() - 1;
                        }
                    });
                });
            });
            // ---- preview + editor
            ui.vertical(|ui| {
                let sel = self.fx.sel;
                let fx = self.fx.designs[sel].compile();
                let num = FxUi::number(&self.fx.designs, sel);
                let d = self.fx.designs[sel].clone();
                let painting = d.pattern == Pattern::Paint;
                let mut clicked_led: Option<usize> = None;
                card(ui, &format!("{}  ·  {} effect {num}", d.name, if d.target == Target::Keys { "key" } else { "underglow" }), |ui| {
                    let ms = self.fx.t0.elapsed().as_millis() as u32;
                    let cols = customfx::render(&fx, ms, self.fx.pv_bright, self.fx.pv_speed, self.fx.pv_hue);
                    // the same drawing as the Emulator page; LEDs as the keyboard drives them (USB: a third)
                    let mut leds = vec![[0u8; 3]; 130];
                    let first = if d.target == Target::Keys { 0 } else { 115 };
                    for (j, c) in cols.iter().enumerate() { leds[first + j] = customfx::on_usb(*c); }
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::selectable(!self.fx.underside, "Top")).clicked() { self.fx.underside = false; }
                        if ui.add(egui::Button::selectable(self.fx.underside, "Underside")).on_hover_text("The two light strips underneath").clicked() { self.fx.underside = true; }
                        ui.label(RichText::new(if painting { "Click keys, the light bar or the strips to paint them" } else { "Choose \"Paint keys\" to colour each light yourself" }).color(SUBTLE));
                    });
                    let view = self.fx.view.get_or_insert_with(nd104_kbemu::gui::EmuPanel::preview);
                    let hit = view.draw_leds(ui, &leds, self.fx.underside);
                    clicked_led = if !painting { None } else if d.target == Target::Keys { hit.filter(|&i| i < 115) } else { hit.filter(|&i| i >= 115).map(|i| i - 115) };
                    if painting && d.target == Target::Keys && hit.is_some_and(|i| i >= 115) { self.say("That's the underglow: make an Underglow effect to colour it."); }
                    if painting && d.target == Target::Underglow && hit.is_some_and(|i| i < 115) { self.say("That's a key: make a Keys effect to colour the keys."); }
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Preview as if the keyboard's").color(SUBTLE));
                        ui.add(egui::Slider::new(&mut self.fx.pv_bright, 0..=255).text("brightness").show_value(false));
                        ui.add(egui::Slider::new(&mut self.fx.pv_speed, 0..=255).text("speed").show_value(false));
                        if d.hue_follow { ui.add(egui::Slider::new(&mut self.fx.pv_hue, 0..=255).text("colour").show_value(false)); }
                    });
                    ctx.request_repaint_after(Duration::from_millis(33));
                });
                if let Some(i) = clicked_led {
                    let n = self.fx.designs[sel].leds();
                    let first = self.fx.designs[sel].colors.first().copied().unwrap_or([255, 255, 255]);
                    let dd = &mut self.fx.designs[sel];
                    if dd.paint.len() != n { dd.paint = vec![first; n]; }
                    dd.paint[i] = self.fx.paint_color;
                }
                card(ui, "Design", |ui| self.fx_editor(ui));
            });
        });

        if self.fx.designs != before { self.fx.dirty = true; self.fx.saved_at = Some(Instant::now()); }
        if self.fx.dirty && self.fx.saved_at.is_some_and(|t| t.elapsed() > Duration::from_millis(600)) {
            if let Err(e) = store_json(SAVED, &self.fx.designs) { self.say(format!("Couldn't save your effects: {e}")); }
            self.fx.dirty = false;
        }
        self.fx_install_card(ui, ctx);
    }

    fn fx_editor(&mut self, ui: &mut egui::Ui) {
        let sel = self.fx.sel;
        let paint_color = &mut self.fx.paint_color;
        let d = &mut self.fx.designs[sel];
        egui::Grid::new("fxgrid").num_columns(2).spacing([14.0, 10.0]).show(ui, |ui| {
            ui.label("Name");
            ui.add(egui::TextEdit::singleline(&mut d.name).desired_width(260.0).char_limit(28));
            ui.end_row();

            ui.label("Lights");
            ui.horizontal(|ui| {
                if ui.add(egui::Button::selectable(d.target == Target::Keys, "Keys")).clicked() { d.target = Target::Keys; }
                if ui.add(egui::Button::selectable(d.target == Target::Underglow, "Underglow")).on_hover_text("The light bar and the two strips underneath").clicked() { d.target = Target::Underglow; }
            });
            ui.end_row();

            ui.label("Pattern");
            ui.horizontal_wrapped(|ui| {
                for p in Pattern::ALL {
                    if ui.add(egui::Button::selectable(d.pattern == p, p.name())).on_hover_text(p.help()).clicked() {
                        if p == Pattern::Paint && d.paint.len() != d.leds() {      // start from what the pattern shows now
                            let fx = d.compile();
                            d.paint = (0..d.leds()).map(|i| fx.palette[fx.cplace[i] as usize]).collect();
                        }
                        d.pattern = p;
                    }
                }
            });
            ui.end_row();

            if d.pattern == Pattern::Wave {
                ui.label("Direction");
                ui.horizontal_wrapped(|ui| {
                    for (a, arrow) in [(0, "Right"), (45, "Up-right"), (90, "Up"), (135, "Up-left"), (180, "Left"), (225, "Down-left"), (270, "Down"), (315, "Down-right")] {
                        if ui.add(egui::Button::selectable(d.angle.rem_euclid(360) == a, arrow)).clicked() { d.angle = a; }
                    }
                    ui.add(egui::DragValue::new(&mut d.angle).range(0..=359).suffix("°"));
                });
                ui.end_row();
            }

            if d.pattern == Pattern::Paint {
                ui.label("Paint");
                ui.horizontal_wrapped(|ui| {
                    ui.color_edit_button_srgb(paint_color);
                    ui.label(RichText::new("pick a colour, then click lights in the preview").color(SUBTLE));
                    if d.paint.len() != d.leds() { d.paint = vec![*paint_color; d.leds()]; }
                    if ui.button("Fill all").clicked() { d.paint = vec![*paint_color; d.leds()]; }
                    if d.target == Target::Underglow {
                        if ui.button("Fill light bar").on_hover_text("The front light bar (under Delete / End / Page Down)").clicked() { for i in 0..5 { d.paint[i] = *paint_color; } }
                        if ui.button("Fill strips").on_hover_text("The two strips underneath").clicked() { for i in 5..15 { d.paint[i] = *paint_color; } }
                    }
                });
                ui.end_row();
            } else {
                ui.label("Colours");
                ui.horizontal_wrapped(|ui| {
                    let mut remove = None;
                    let n = d.colors.len();
                    for (i, c) in d.colors.iter_mut().enumerate() {
                        let r = ui.color_edit_button_srgb(c);
                        if n > 1 && r.secondary_clicked() { remove = Some(i); }
                        r.on_hover_text("Click to change, right-click to remove");
                    }
                    if let Some(i) = remove { d.colors.remove(i); }
                    if d.colors.len() < 8 && ui.button("+").on_hover_text("Add a colour").clicked() {
                        let last = *d.colors.last().unwrap_or(&[255, 255, 255]);
                        d.colors.push([last[2], last[0], last[1]]);
                    }
                    if d.colors.len() > 1 && ui.button("Remove last").clicked() { d.colors.pop(); }
                });
                ui.end_row();

                ui.label("Blend");
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::selectable(!d.stripes, "Smooth")).clicked() { d.stripes = false; }
                    if ui.add(egui::Button::selectable(d.stripes, "Stripes")).clicked() { d.stripes = true; }
                    if !matches!(d.pattern, Pattern::Whole | Pattern::Confetti) {
                        ui.add_space(10.0);
                        ui.add(egui::Slider::new(&mut d.repeat, 1..=6).text("repeats"));
                    }
                });
                ui.end_row();

                ui.label("Colour motion");
                ui.horizontal(|ui| {
                    let dir = if d.speed == 0 { "still" } else if d.speed < 0 { "backwards" } else { "forwards" };
                    ui.add(egui::Slider::new(&mut d.speed, -100..=100).text(dir));
                    if ui.small_button("stop").clicked() { d.speed = 0; }
                });
                ui.end_row();
            }

            ui.label("Brightness");
            ui.horizontal_wrapped(|ui| {
                for l in Light::ALL {
                    if ui.add(egui::Button::selectable(d.light == l, l.name())).clicked() { d.light = l; }
                }
            });
            ui.end_row();
            if d.light != Light::Steady {
                ui.label("");
                ui.horizontal(|ui| {
                    ui.add(egui::Slider::new(&mut d.light_speed, 0..=100).text("speed"));
                    ui.add(egui::Slider::new(&mut d.floor, 0..=100).text("darkest %"));
                });
                ui.end_row();
            }

            ui.label("Colour keys");
            ui.checkbox(&mut d.hue_follow, "The keyboard's colour setting (its Fn keys, the screen's Colour row or the Keyboard page) turns the colours");
            ui.end_row();
        });
    }

    fn fx_install_card(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        use nd104_core::kbfirmware::{self, Which};
        let (keys, bar) = FxUi::split(&self.fx.designs);
        let (nk, nb) = (keys.len(), bar.len());
        let space = customfx::space(&keys, &bar);
        let base = Which::Bridge.space().0;
        let room = (customfx::FLASH_END - 0x6000) as usize;
        let installed_here = matches!(kbfirmware::installed(), Some((k, _)) if k == kbfirmware::CUSTOM_KEY);
        let same = installed_here && self.fx.installed.as_ref() == Some(&self.fx.designs);
        let mut go_emu = false;
        let mut go_kb = false;
        let mut remove = false;
        let mut use_now: Option<(Target, u8)> = None;
        card(ui, "Put them on the keyboard", |ui| {
            space_meter(ui, "Keyboard chip program space", base + space, room, "");
            ui.label(RichText::new(format!("{nk} key effect{} ({}), {nb} underglow effect{} ({}); they take {}.",
                if nk == 1 { "" } else { "s" }, if nk > 0 { format!("{}–{}", customfx::KEYS_FIRST, customfx::KEYS_FIRST as usize + nk - 1) } else { "none".into() },
                if nb == 1 { "" } else { "s" }, if nb > 0 { format!("{}–{}", customfx::BAR_FIRST, customfx::BAR_FIRST as usize + nb - 1) } else { "none".into() },
                kb_text(space))).color(SUBTLE));
            if nk > customfx::MAX_EACH || nb > customfx::MAX_EACH { ui.colored_label(RED, format!("At most {} of each.", customfx::MAX_EACH)); }
            ui.add_space(4.0);
            if same { ui.colored_label(GREEN, "✅ These effects are on the keyboard."); }
            else if installed_here { ui.colored_label(AMBER, "You've changed your effects since they were installed: Install again to update the keyboard."); }
            else { ui.label("Not on the keyboard yet."); }
            ui.horizontal_wrapped(|ui| {
                let ok = nk <= customfx::MAX_EACH && nb <= customfx::MAX_EACH && !self.busy();
                if ui.add_enabled(ok, egui::Button::new("💻  Try in the emulator")).on_hover_text("Install them on the built-in emulated keyboard (with every safety check) and show the selected one").clicked() { go_emu = true; }
                if ui.add_enabled(ok, primary("Install on the keyboard")).clicked() { go_kb = true; }
                let d = &self.fx.designs[self.fx.sel];
                if let Some(n) = self.fx.installed_number(d) {
                    if ui.button(format!("Use \"{}\" now", d.name)).on_hover_text("Switch the keyboard to this effect and save it").clicked() { use_now = Some((d.target, n)); }
                }
                if installed_here && ui.add_enabled(!self.busy(), egui::Button::new("Remove my effects")).on_hover_text("Back to the screen-link firmware without custom effects").clicked() { remove = true; }
            });
            ui.label(RichText::new("Installing first runs the new firmware through the built-in emulator's safety check (boots, USB, every key, the knob, \
                                    and Left Shift + Right Shift + B still reaching update mode); only a firmware that passes is installed. It includes the \
                                    screen-link firmware (the screen's Settings, knob & Calc switch). Your keymap and saved settings are kept.").weak());
        });
        if go_emu { self.fx_try_emulator(ctx); }
        if go_kb { self.fx_install(ctx, false); }
        if remove { self.fx_install(ctx, true); }
        if let Some((t, n)) = use_now {
            let ok = device::Device::keyboard().map(|kb| if t == Target::Keys { p::rgb_set(&kb, p::EFFECT, &[n]).and_then(|_| p::rgb_save(&kb)).is_ok() }
                                                         else { p::bar_set(&kb, p::EFFECT, &[n]).and_then(|_| p::bar_save(&kb)).is_ok() }).unwrap_or(false);
            self.say(if ok { format!("The keyboard shows effect {n} now.") } else { "Couldn't reach the keyboard (plug it in with the cable).".into() });
            self.light = None;
        }
    }

    fn fx_image(&self) -> Result<Vec<u8>, String> {
        let (keys, bar) = FxUi::split(&self.fx.designs);
        customfx::build(nd104_core::kbfirmware::BRIDGE, &keys, &bar)
    }

    fn fx_try_emulator(&mut self, ctx: &egui::Context) {
        let img = match self.fx_image() { Ok(i) => i, Err(e) => return self.say(format!("Couldn't build it: {e}")) };
        self.ensure_emu(ctx);
        let d = self.fx.designs[self.fx.sel].clone();
        let n = FxUi::number(&self.fx.designs, self.fx.sel);
        let Some(emu) = self.emu.as_mut() else { self.page = Page::Emulator; return };
        // show it at full brightness, like the preview
        let pick = if d.target == Target::Keys { vec![vec![7, 3, 2, n], vec![7, 3, 1, 255]] } else { vec![vec![7, 2, 2, n], vec![7, 2, 1, 255]] };
        emu.flash_image("your lighting effects", img, &pick);
        emu.show_underside(d.target == Target::Underglow);
        self.page = Page::Emulator;
        self.say(format!("Installing on the emulated keyboard (safety checks run first), then showing effect {n}."));
    }

    fn fx_install(&mut self, ctx: &egui::Context, remove: bool) {
        use nd104_core::kbfirmware::{self, Which};
        let designs = self.fx.designs.clone();
        let img = if remove { Which::Bridge.bytes().to_vec() } else { match self.fx_image() { Ok(i) => i, Err(e) => return self.say(format!("Couldn't build it: {e}")) } };
        let title = if remove { "Remove the custom lighting effects" } else { "Install your lighting effects on the keyboard" };
        self.start(ctx, title, move |log, prog, cancel| {
            log("Checking it in the emulator first (about 20 s)...");
            let current = kbfirmware::installed_bytes();
            let mut running = nd104_kbemu::session::Session::new(&current);
            let (rep, _) = nd104_kbemu::flash::simulate(&mut running, &img, "lighting effects", &mut |l| if l.starts_with("FAIL") || l.starts_with("==") { log(l) });
            if !rep.safe { return Err("The emulator safety check failed, so nothing was installed.".into()); }
            log("Emulator check passed.");
            let key = if remove { Which::Bridge.key() } else { kbfirmware::CUSTOM_KEY };
            kbfirmware::flash_image(&img, key, &mut |p| prog(p), &mut |s| log(s), &|| cancel.load(Ordering::Relaxed)).map_err(|e| e.to_string())?;
            if remove {
                let _ = std::fs::remove_file(paths::config_dir().join(INSTALLED));
                return Ok("Removed: the keyboard has the screen-link firmware without custom effects.".into());
            }
            store_json(INSTALLED, &designs)?;
            let (nk, nb) = (designs.iter().filter(|d| d.target == Target::Keys).count(), designs.iter().filter(|d| d.target == Target::Underglow).count());
            Ok(format!("Installed: {nk} key effect(s) after the official ones (Fn + ] past \"Fixed blue\") and {nb} underglow effect(s) (Fn + Right Shift + ])."))
        });
        self.fx.pending = true;
    }
}


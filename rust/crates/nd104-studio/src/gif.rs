//! Screens ▸ GIF: your own animation on the stock GIF screen, or the stock teddy bear back.

use super::*;

/// What the background file picker chose (it runs on its own thread so the window keeps drawing).
static PICKED: Mutex<Option<String>> = Mutex::new(None);
static PICKING: AtomicBool = AtomicBool::new(false);

const KINDS: [&str; 5] = ["gif", "png", "jpg", "jpeg", "bmp"];

/// A path as people paste it: Explorer's "Copy as path" adds quotes, some apps give file:// links.
fn clean_path(s: &str) -> String {
    let t = s.trim().trim_matches(|c| c == '"' || c == '\'').trim();
    let t = t.strip_prefix("file:///").map(|r| if cfg!(windows) { r.to_string() } else { format!("/{r}") })
        .or_else(|| t.strip_prefix("file://").map(str::to_string)).unwrap_or_else(|| t.to_string());
    t.replace("%20", " ")
}

fn is_picture(p: &std::path::Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| KINDS.iter().any(|k| e.eq_ignore_ascii_case(k)))
}

/// The system's Open dialog: Windows' and macOS' own; on Linux kdialog or zenity. `exts` without the dot. Ok(None) =
/// closed without a file, Err = this system has no dialog to show. Waits for the user: call it on its own thread.
pub(crate) fn pick_file(title: &str, what: &str, exts: &[&str]) -> Result<Option<std::path::PathBuf>, String> {
    let stars = |sep: &str| exts.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(sep);
    #[cfg(windows)]
    { Ok(nd104_core::winreg::pick_file(title, &[(what, &stars(";")), ("All files", "*.*")])) }
    #[cfg(not(windows))]
    {
        let home = std::env::var("HOME").unwrap_or_default();
        let tries: Vec<(&str, Vec<String>)> = if cfg!(target_os = "macos") {
            vec![("osascript", vec!["-e".into(), format!("POSIX path of (choose file with prompt \"{title}\")")])]
        } else {
            vec![("kdialog", vec!["--title".into(), title.into(), "--getopenfilename".into(), home, format!("{}|{what}", stars(" "))]),
                 ("zenity", vec!["--file-selection".into(), format!("--title={title}"), format!("--file-filter={what} | {}", stars(" "))])]
        };
        for (prog, args) in tries {
            if let Ok(o) = nd104_core::proc::command(prog).args(&args).output() {
                let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
                return Ok((o.status.success() && !s.is_empty()).then(|| s.into()));
            }
        }
        Err("no file window on this system (install zenity or kdialog)".into())
    }
}

impl App {
    /// Screens ▸ GIF: put an animation (or a picture) of your own on the stock GIF screen, or the teddy bear back.
    pub(crate) fn gif_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.label(RichText::new("Your own animation on the GIF screen (it plays there by itself, computer on or off). Any .gif works, or a picture; it's fitted to the screen. Keep the USB cable in while it's sent.").color(SUBTLE));
        let mut path = self.cfg.str("gif", "file", "");
        let set = |app: &mut App, p: String| { app.cfg.set("gif", "file", p.clone()); app.save_cfg(); p };
        if let Some(p) = PICKED.lock().unwrap().take() { path = set(self, p); }
        let dropped: Vec<std::path::PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if let Some(p) = dropped.into_iter().find(|p| is_picture(p)) { path = set(self, p.display().to_string()); }

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label("File");
            let r = ui.add(egui::TextEdit::singleline(&mut path).desired_width(360.0).hint_text("Browse… or drop a .gif on this window"));
            if r.changed() { path = set(self, path.clone()); }
            if r.lost_focus() { let c = clean_path(&path); if c != path { path = set(self, c); } }
            let picking = PICKING.load(Ordering::Relaxed);
            if ui.add_enabled(!picking, egui::Button::new(if picking { "Choosing…" } else { "Browse…" })).clicked() {
                PICKING.store(true, Ordering::Relaxed);
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    let p = pick_file("Pick a GIF or picture for the GIF screen", "GIFs and pictures", &KINDS)
                        .unwrap_or_else(|e| { nd104_core::log::studio(&format!("GIF screen: {e}")); None });
                    *PICKED.lock().unwrap() = p.map(|p| p.display().to_string());
                    PICKING.store(false, Ordering::Relaxed);
                    ctx.request_repaint();
                });
            }
        });
        let file = std::path::PathBuf::from(clean_path(&path));
        let ok = file.is_file();
        if !path.trim().is_empty() && !ok {
            ui.label(RichText::new("⚠ That file wasn't found. Use Browse… to pick it (no quotes needed).").color(egui::Color32::from_rgb(230, 160, 60)));
        } else if ok && !is_picture(&file) {
            ui.label(RichText::new("⚠ That doesn't look like a GIF or picture (.gif .png .jpg .bmp).").color(egui::Color32::from_rgb(230, 160, 60)));
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.add_enabled(!self.busy() && ok, primary("Put it on the GIF screen")).clicked() {
                let p = file.clone();
                self.start(ctx, "GIF screen", move |log, prog, _| {
                    log(&format!("Sending {} (keep the cable in)...", p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()));
                    let (frames, delays) = nd104_core::protocol::load_frames(&p, false).map_err(|e| format!("couldn't read that file: {e}"))?;
                    let n = frames.len();
                    log(&format!("{n} frame(s), sending..."));
                    nd104_core::protocol::upload_frames(&frames, &delays, |i, t| prog((i * 100 / t.max(1)) as u8)).map_err(|e| e.to_string())?;
                    Ok(format!("{n} frame(s) on the GIF screen."))
                });
            }
            if ui.add_enabled(!self.busy(), egui::Button::new("🧸 Put the teddy bear back"))
                .on_hover_text("The GIF screen's original teddy-bear animation, from the official graphics.").clicked() {
                self.start(ctx, "GIF screen", move |log, prog, _| {
                    let frames = nd104_core::firmware::bear_jpegs();
                    if frames.len() != nd104_core::firmware::BEAR_FRAMES { return Err("the built-in teddy bear frames are missing".into()); }
                    log("Putting the teddy bear back (keep the cable in)...");
                    let delays = vec![nd104_core::firmware::BEAR_FRAME_MS; frames.len()];
                    nd104_core::protocol::upload_jpegs(&frames, &delays, |i, t| prog((i * 100 / t.max(1)) as u8)).map_err(|e| e.to_string())?;
                    Ok("The teddy bear is back on the GIF screen.".into())
                });
            }
        });
        ui.label(RichText::new("Not seeing it? Turn to the GIF screen on the keyboard; it's in Screens only if the GIF screen is switched on there (then Apply).").color(SUBTLE).small());
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn pasted_paths_are_cleaned() {
        assert_eq!(super::clean_path("  \"C:\\Users\\a\\b c.gif\" "), "C:\\Users\\a\\b c.gif");
        assert_eq!(super::clean_path("'/home/x/a.gif'"), "/home/x/a.gif");
        if !cfg!(windows) { assert_eq!(super::clean_path("file:///home/x/my%20cat.gif"), "/home/x/my cat.gif"); }
    }
}

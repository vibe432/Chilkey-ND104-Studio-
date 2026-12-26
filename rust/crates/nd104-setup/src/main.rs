//! "ND104 Studio Setup.exe": installs Chilkey ND104 Studio and its engine for this Windows user (no admin needed).
//! The two programs sit next to this one in the download (it copies them; it never carries programs inside itself,
//! and it uses only Windows' own APIs - no PowerShell, reg.exe or taskkill - so antivirus programs have less to dislike).
//!
//! It puts them in %LOCALAPPDATA%\Programs\ND104 Studio, adds Start menu (and, if wanted, Desktop) shortcuts,
//! makes .nd104update files open in Studio, lists the app under Settings > Apps (uninstall = `nd104.exe uninstall`),
//! optionally starts the engine with Windows, then starts the engine and opens Studio. Running it again updates
//! an existing install the same way (the running programs are stopped first).
#![cfg_attr(windows, windows_subsystem = "windows")]
use eframe::egui::{self, Color32, RichText};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Where the download was unpacked: the programs to install are next to this one.
fn source_dir() -> PathBuf { std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)).unwrap_or_else(|| PathBuf::from(".")) }
const GREEN: Color32 = Color32::from_rgb(30, 215, 96);
const RED: Color32 = Color32::from_rgb(255, 90, 90);
const SUBTLE: Color32 = Color32::from_gray(0x9A);

fn install_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("Programs").join("ND104 Studio")
}

/// Write a file even if an older copy is running: the old one is moved aside first.
fn put(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut tmp = path.as_os_str().to_owned(); tmp.push(".new");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, data)?;
    if path.exists() {
        let mut old = path.as_os_str().to_owned(); old.push(".old");
        let old = PathBuf::from(old);
        let _ = std::fs::remove_file(&old);
        std::fs::rename(path, &old)?;
    }
    std::fs::rename(&tmp, path)
}

#[cfg(windows)]
fn shortcut(lnk: &Path, target: &Path, dir: &Path) -> bool { nd104_core::winreg::shortcut(lnk, target, dir).is_ok() }
#[cfg(not(windows))]
fn shortcut(_: &Path, _: &Path, _: &Path) -> bool { false }
#[cfg(windows)]
fn reg_str(key: &str, name: Option<&str>, data: &str) -> bool { nd104_core::winreg::set_str(key, name, data).is_ok() }
#[cfg(not(windows))]
fn reg_str(_: &str, _: Option<&str>, _: &str) -> bool { false }
#[cfg(windows)]
fn reg_dword(key: &str, name: &str, v: u32) -> bool { nd104_core::winreg::set_dword(key, name, v).is_ok() }
#[cfg(not(windows))]
fn reg_dword(_: &str, _: &str, _: u32) -> bool { false }
/// Close our programs if they're running (an update replaces their files).
fn close_running() {
    let sys = sysinfo::System::new_with_specifics(sysinfo::RefreshKind::new().with_processes(sysinfo::ProcessRefreshKind::new()));
    for p in sys.processes().values() {
        let n = p.name().to_string_lossy().to_ascii_lowercase();
        if n == "nd104-studio.exe" || n == "nd104.exe" { p.kill(); }
    }
}

#[derive(Default)]
struct Job { log: Vec<(String, bool)>, done: bool, failed: bool }

fn install(desktop: bool, autostart: bool, job: Arc<Mutex<Job>>, ctx: egui::Context) {
    let say = |m: &str, ok: bool| { job.lock().unwrap().log.push((m.to_string(), ok)); ctx.request_repaint(); };
    let dir = install_dir();
    let (studio, engine) = (dir.join("nd104-studio.exe"), dir.join("nd104.exe"));
    let src = source_dir();
    let read = |n: &str| std::fs::read(src.join(n));
    let (Ok(st), Ok(en)) = (read("nd104-studio.exe"), read("nd104.exe")) else {
        say("nd104-studio.exe and nd104.exe must be in the same folder as this Setup: unzip the whole download first.", false);
        job.lock().unwrap().failed = true;
        return;
    };
    let readme = read("README.txt").unwrap_or_default();
    // 1. a running copy would hold its files: ask it to stop
    close_running();
    std::thread::sleep(std::time::Duration::from_millis(800));
    // 2. the programs
    if let Err(e) = std::fs::create_dir_all(&dir) { say(&format!("Couldn't make {}: {e}", dir.display()), false); job.lock().unwrap().failed = true; return; }
    for (name, data) in [("nd104-studio.exe", &st), ("nd104.exe", &en), ("README.txt", &readme)] {
        match put(&dir.join(name), data) {
            Ok(()) => say(&format!("Copied {name}"), true),
            Err(e) => { say(&format!("Couldn't write {name}: {e}"), false); job.lock().unwrap().failed = true; return; }
        }
    }
    // 3. shortcuts
    let start = PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join(r"Microsoft\Windows\Start Menu\Programs\ND104 Studio.lnk");
    say("Start menu shortcut", shortcut(&start, &studio, &dir));
    if desktop {
        let desk = PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join("Desktop").join("ND104 Studio.lnk");
        say("Desktop shortcut", shortcut(&desk, &studio, &dir));
    }
    // 4. update files open in Studio
    let open = format!("\"{}\" \"%1\"", studio.display());
    let ok = reg_str(r"Software\Classes\.nd104update", None, "ND104.Update")
        && reg_str(r"Software\Classes\ND104.Update", None, "ND104 Studio update")
        && reg_str(r"Software\Classes\ND104.Update\DefaultIcon", None, &format!("\"{}\",0", studio.display()))
        && reg_str(r"Software\Classes\ND104.Update\shell\open\command", None, &open);
    say("Update files (.nd104update) open in ND104 Studio", ok);
    // 5. Settings > Apps entry (uninstall)
    let u = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\ND104Studio";
    let ok = reg_str(u, Some("DisplayName"), "ND104 Studio")
        && reg_str(u, Some("DisplayVersion"), VERSION)
        && reg_str(u, Some("Publisher"), "ND104 Studio")
        && reg_str(u, Some("DisplayIcon"), &format!("\"{}\"", studio.display()))
        && reg_str(u, Some("InstallLocation"), &dir.display().to_string())
        && reg_str(u, Some("UninstallString"), &format!("\"{}\" uninstall", engine.display()))
        && reg_dword(u, "NoModify", 1) && reg_dword(u, "NoRepair", 1);
    say("Listed in Settings > Apps (uninstall from there)", ok);
    // 6. the engine: with Windows if wanted, and now
    let auto = {
        let mut c = std::process::Command::new(&engine);
        c.args(["autostart", if autostart { "on" } else { "off" }]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        #[cfg(windows)]
        { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); }   // (our own program: no console window)
        c.status().map(|s| s.success()).unwrap_or(false)
    };
    say(if autostart { "Engine starts with Windows" } else { "Engine doesn't start with Windows" }, auto);
    let mut c = std::process::Command::new(&engine);
    c.arg("daemon").current_dir(&dir).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000 | 0x0000_0008); }   // no window, detached
    say("Engine started", c.spawn().is_ok());
    job.lock().unwrap().done = true;
    ctx.request_repaint();
}

struct App { desktop: bool, autostart: bool, job: Option<Arc<Mutex<Job>>> }

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().frame(egui::Frame::default().fill(Color32::from_gray(0x12)).inner_margin(24.0)).show(ctx, |ui| {
            ui.label(RichText::new("ND104 Studio").size(28.0).color(Color32::WHITE));
            ui.label(RichText::new(format!("Version {VERSION}  ·  for the Chilkey ND104 keyboard and its screen")).color(SUBTLE));
            ui.add_space(14.0);
            let installed = install_dir().join("nd104-studio.exe").exists();
            match self.job.clone() {
                None => {
                    ui.label(if installed { "ND104 Studio is already on this computer: this updates it (your settings are kept)." }
                             else { "This sets up ND104 Studio for you (no administrator needed)." });
                    ui.label(RichText::new(format!("Folder: {}", install_dir().display())).color(SUBTLE));
                    ui.add_space(10.0);
                    ui.checkbox(&mut self.desktop, "Put a shortcut on the Desktop");
                    ui.checkbox(&mut self.autostart, "Start the ND104 engine with Windows (keeps the time, weather and music on the screen up to date)");
                    ui.add_space(14.0);
                    let b = egui::Button::new(RichText::new(if installed { "  Update  " } else { "  Install  " }).size(18.0).color(Color32::BLACK)).fill(GREEN);
                    if ui.add(b).clicked() {
                        let job = Arc::new(Mutex::new(Job::default()));
                        self.job = Some(job.clone());
                        let (d, a, c) = (self.desktop, self.autostart, ctx.clone());
                        std::thread::spawn(move || install(d, a, job, c));
                    }
                }
                Some(job) => {
                    let j = job.lock().unwrap();
                    for (m, ok) in &j.log { ui.label(RichText::new(format!("{}  {m}", if *ok { "✔" } else { "✖" })).color(if *ok { Color32::WHITE } else { RED })); }
                    if j.failed {
                        ui.add_space(10.0);
                        ui.colored_label(RED, "Setup couldn't finish. Close ND104 Studio if it's open and run this again.");
                    } else if j.done {
                        ui.add_space(12.0);
                        ui.label(RichText::new("All set.").size(18.0).color(GREEN));
                        ui.label("Plug the keyboard in by cable the first time; after that Bluetooth works too.");
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.add(egui::Button::new(RichText::new("  Open ND104 Studio  ").size(16.0).color(Color32::BLACK)).fill(GREEN)).clicked() {
                                let _ = std::process::Command::new(install_dir().join("nd104-studio.exe")).current_dir(install_dir()).spawn();
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                            if ui.button("Close").clicked() { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
                        });
                    } else {
                        ui.add_space(6.0);
                        ui.spinner();
                    }
                }
            }
        });
    }
}

fn main() -> eframe::Result<()> {
    // `--install` (silent install, for scripts and testing): same steps, no window; the log goes to install.log
    if std::env::args().any(|a| a == "--install") {
        let job = Arc::new(Mutex::new(Job::default()));
        install(!std::env::args().any(|a| a == "--no-desktop"), !std::env::args().any(|a| a == "--no-autostart"), job.clone(), egui::Context::default());
        let j = job.lock().unwrap();
        let text: String = j.log.iter().map(|(m, ok)| format!("{} {m}\r\n", if *ok { "ok  " } else { "FAIL" })).collect();
        let _ = std::fs::write(install_dir().join("install.log"), &text);
        std::process::exit(if j.failed { 1 } else { 0 });
    }
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("ND104 Studio Setup").with_inner_size([620.0, 420.0]).with_resizable(false),
        ..Default::default()
    };
    eframe::run_native("ND104 Studio Setup", opts, Box::new(|cc| {
        cc.egui_ctx.set_theme(egui::ThemePreference::Dark);   // dark whatever Windows' own light/dark setting
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        Ok(Box::new(App { desktop: true, autostart: true, job: None }))
    }))
}

//! nd104: the background engine (and a few command-line tools).
//!   nd104 daemon      keep the screen in sync, drive the knob, pages and games
//!   nd104 diagnose    check everything, write a bug report
//!   nd104 time|weather   one-off syncs
mod platform;
mod engine;
mod knob;
mod tiles;
mod remote;
mod radar;
mod pagescenes;
mod speedtest;
mod games;
mod nowplaying;
mod apps;
mod storage;
mod room;

use nd104_core::{config::Config, device::Device, protocol as p, say};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    nd104_core::update::cleanup_old();                   // what an update left behind (it was running then)
    match args.first().map(String::as_str).unwrap_or("daemon") {
        "daemon" => {
            nd104_core::log::panics_to_log(false);
            // Windows: started at login (Run key) or by double-click, the engine got a console window of its own that
            // would sit there all day: let go of it (a console someone typed `nd104 daemon` into is shared: kept)
            #[cfg(windows)]
            unsafe {
                use ::windows::Win32::System::Console::{FreeConsole, GetConsoleProcessList};
                let mut ids = [0u32; 4];
                if GetConsoleProcessList(&mut ids) == 1 { let _ = FreeConsole(); }
            }
            nd104_core::say!("engine {} starting on {}", env!("CARGO_PKG_VERSION"), nd104_core::log::os_text());
            engine::run()
        }
        "time" => {
            p::set_time(&Device::keyboard()?, chrono::Local::now().naive_local())?;
            println!("time synced");
            Ok(())
        }
        "weather" => {
            let c = Config::load();
            let (lat, lon) = (c.float("weather", "lat").unwrap_or(0.0), c.float("weather", "lon").unwrap_or(0.0));
            let w = nd104_core::weather::fetch(lat, lon)?;
            p::set_weather(&Device::keyboard()?, w.current, w.max, w.min, nd104_core::weather::wmo_icon(w.code, w.is_day))?;
            say!("weather {}°C", w.current);
            Ok(())
        }
        "autostart" => {
            let on = args.get(1).map(|s| s != "off").unwrap_or(true);
            println!("{}", platform::set_autostart(&std::env::current_exe()?, on)?);
            Ok(())
        }
        "spotify-search" => {
            let mut sp = nd104_core::spotify::Spotify::default();
            if !sp.ready() { println!("not logged in"); return Ok(()); }
            match sp.search(args.get(1).map(|s| s.as_str()).unwrap_or("daft punk")) {
                Ok(v) => { println!("{} results", v.len()); for t in v.iter().take(5) { println!("  {} - {}", t.name, t.artists); } }
                Err(e) => println!("error: {e}"),
            }
            Ok(())
        }
        "remote" => { println!("{}", remote::send(&args[1..].join(" "))?); Ok(()) }
        "lighting" => { let kb = Device::keyboard()?; println!("keys {:?}\nunderglow {:?}", p::lighting_get(&kb)?, p::bar_lighting_get(&kb)?); Ok(()) }
        "kb-settings" => {
            // nd104 kb-settings: read the keyboard's option bytes 0..31 (read only)
            let kb = Device::keyboard()?;
            for sub in 0u8..32 { println!("{sub:2}: {:?}", p::kb_setting_get(&kb, sub)?); }
            Ok(())
        }
        "dfu" => {
            // nd104 dfu: put the screen into update mode (same as Fn + F13)
            let ok = Device::screen().is_ok_and(|scr| nd104_core::protocol::enter_update_mode(&scr));
            println!("{}", if ok { "screen is going into update mode" } else { "the screen didn't accept it (hold Fn + F13)" });
            Ok(())
        }
        "bt-pair" => {
            // nd104 bt-pair [1-3]: pair the keyboard with this PC over Bluetooth (puts it into pairing mode itself)
            let slot: u8 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(1);
            let mac = nd104_core::bluetooth::pair(slot, &mut |s| println!("{s}"))?;
            println!("done: {mac}");
            Ok(())
        }
        "kb-link" => {
            // nd104 kb-link usb|bt1|bt2|bt3|2.4g: switch the keyboard's connection from the PC
            let n = match args.get(1).map(String::as_str) { Some("usb") => 0, Some("bt1") => 1, Some("bt2") => 2, Some("bt3") => 3, Some("2.4g") | Some("2.4G") => 4, _ => anyhow::bail!("nd104 kb-link usb|bt1|bt2|bt3|2.4g") };
            nd104_core::bluetooth::switch_link(n)?;
            println!("switched");
            Ok(())
        }
        "update-make" => {
            // nd104 update-make <version> "<what's new>" <folder> <file>... [--platform p] [--out f]: sign + pack an update
            use nd104_core::update;
            let mut rest: Vec<String> = args.iter().skip(1).cloned().collect();
            let mut take = |flag: &str| rest.iter().position(|a| a == flag).map(|i| { let v = rest.get(i + 1).cloned().unwrap_or_default(); rest.drain(i..(i + 2).min(rest.len())); v });
            let plat = take("--platform").unwrap_or_else(|| update::platform().into());
            let out = take("--out");
            let key = take("--key").map(std::path::PathBuf::from).unwrap_or_else(|| nd104_core::paths::config_dir().join("update_signing_key"));
            if rest.len() < 4 { anyhow::bail!("nd104 update-make <version> \"<what's new>\" <folder> <file>... [--platform windows-x86_64] [--out file]"); }
            let (ver, notes, dir) = (rest[0].clone(), rest[1].clone(), std::path::PathBuf::from(&rest[2]));
            let files: Vec<String> = rest[3..].to_vec();
            let out = std::path::PathBuf::from(out.unwrap_or_else(|| format!("ND104-Studio-{ver}-{plat}.{}", update::EXT)));
            update::make(&ver, &notes, &plat, &dir, &files, &key, &out)?;
            println!("made {} ({} files, {plat})", out.display(), files.len());
            Ok(())
        }
        "update-info" | "update-install" => {
            // nd104 update-info <file> | nd104 update-install <file> [--force]
            use nd104_core::update;
            let f = args.get(1).ok_or_else(|| anyhow::anyhow!("nd104 {} <file.{}>", args[0], update::EXT))?;
            let u = update::open(std::path::Path::new(f))?;
            println!("ND104 Studio {} for {} (this one is {}): {}", u.manifest.version, u.manifest.platform, update::current_version(), u.manifest.notes);
            for p in u.manifest.files.keys() { println!("  {p}"); }
            if args[0] == "update-install" {
                let done = u.install_into(&update::program_dir()?, args.iter().any(|a| a == "--force"))?;
                println!("installed {} files; restart ND104 Studio and the engine to use them", done.len());
            }
            Ok(())
        }
        "winusb" => {
            // nd104 winusb <vid> <pid> [result file]: Windows, as administrator (Studio asks through the Windows prompt):
            // put Windows' own WinUSB driver on the plugged-in update-mode device so dfu-util can reach it (no Zadig).
            #[cfg(windows)]
            {
                let hex = |i: usize| args.get(i).and_then(|v| u16::from_str_radix(v.trim_start_matches("0x"), 16).ok());
                let (Some(vid), Some(pid)) = (hex(1), hex(2)) else { anyhow::bail!("use: nd104 winusb <vid> <pid> [result file] (hex)") };
                let r = nd104_core::winusb::install(vid, pid);
                let text = match &r { Ok(t) | Err(t) => t.clone() };
                println!("{text}");
                if let Some(f) = args.get(3) { let _ = std::fs::write(f, &text); }
                if r.is_err() { std::process::exit(1); }
                Ok(())
            }
            #[cfg(not(windows))]
            { println!("only needed on Windows: Linux and macOS reach the update mode without a driver"); Ok(()) }
        }
        "uninstall" => {
            // Windows (Settings > Apps > ND104 Studio > Uninstall): undo what Setup did. Settings in %APPDATA% stay.
            #[cfg(windows)]
            {
                // only Windows' own APIs: the registry API, file deletes, and "delete when Windows next starts" for files
                // still in use (this running program) - no reg.exe, PowerShell or a hidden self-deleting command
                let dir = nd104_core::update::program_dir()?;
                let _ = platform::set_autostart(&std::env::current_exe()?, false);
                {   // the other programs of ours that are running (Studio, a second engine) close first
                    let sys = sysinfo::System::new_with_specifics(sysinfo::RefreshKind::new().with_processes(sysinfo::ProcessRefreshKind::new()));
                    let me = sysinfo::Pid::from_u32(std::process::id());
                    for (pid, p) in sys.processes() {
                        let n = p.name().to_string_lossy().to_ascii_lowercase();
                        if *pid != me && (n == "nd104-studio.exe" || n == "nd104.exe") { p.kill(); }
                    }
                }
                for k in [r"Software\Classes\.nd104update", r"Software\Classes\ND104.Update", r"Software\Microsoft\Windows\CurrentVersion\Uninstall\ND104Studio"] {
                    let _ = nd104_core::winreg::delete_tree(k);
                }
                let app = std::env::var("APPDATA").unwrap_or_default();
                let _ = std::fs::remove_file(format!("{app}\\Microsoft\\Windows\\Start Menu\\Programs\\ND104 Studio.lnk"));
                if let Some(desk) = std::env::var_os("USERPROFILE").map(|u| std::path::PathBuf::from(u).join("Desktop").join("ND104 Studio.lnk")) { let _ = std::fs::remove_file(desk); }
                std::thread::sleep(std::time::Duration::from_millis(500));
                if let Ok(rd) = std::fs::read_dir(&dir) { for e in rd.flatten() { nd104_core::winreg::delete_soon(&e.path()); } }
                nd104_core::winreg::delete_soon(&dir);              // (empty now, or after the restart)
                println!("ND104 Studio removed (your settings stay in %APPDATA%\\nd104)");
            }
            #[cfg(not(windows))]
            println!("uninstall is for Windows; on Linux remove the folder and the nd104.service unit");
            Ok(())
        }
        "update-rollback" => {
            println!("back to version {}", nd104_core::update::rollback()?);
            Ok(())
        }
        "bt-status" => {
            match nd104_core::bluetooth::paired_keyboard() {
                Some(m) => println!("paired {m}, {}; the engine reaches the keyboard by: {}", if nd104_core::bluetooth::connected(&m) { "connected" } else { "not connected" }, nd104_core::device::keyboard_link()),
                None => println!("the keyboard isn't paired over Bluetooth with this PC (nd104 bt-pair)"),
            }
            Ok(())
        }
        "kb-flash" => {
            // nd104 kb-flash bridge|official|<file.bin>: install a keyboard firmware with no keys pressed (update mode by the
            // maker's toolbox command), like `nd104 flash` does for the screen. A file is first run through the emulator's
            // safety check (kbcheck, next to this program) and only installed when it says SAFE TO FLASH.
            if let Some(f) = args.get(1).filter(|a| a.as_str() != "bridge" && a.as_str() != "official") {
                let bytes = std::fs::read(f)?;
                let check = std::env::current_exe()?.with_file_name(if cfg!(windows) { "kbcheck.exe" } else { "kbcheck" });
                println!("safety check (emulator): {} {f}", check.display());
                let out = std::process::Command::new(&check).arg(f).output().map_err(|e| anyhow::anyhow!("can't run the safety check {}: {e}", check.display()))?;
                let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
                for l in text.lines().filter(|l| l.starts_with("FAIL") || l.starts_with("WARN") || l.starts_with("==")) { println!("  {l}"); }
                if !text.contains("SAFE TO FLASH") { anyhow::bail!("the safety check did not pass: nothing was installed"); }
                let key = if bytes == nd104_core::kbfirmware::BRIDGE { "bridge" } else { "file" };
                nd104_core::kbfirmware::flash_image(&bytes, key, &mut |p| { if p % 25 == 0 { println!("{p}%"); } }, &mut |s| println!("{s}"), &|| false).map_err(|e| anyhow::anyhow!("{e:?}"))?;
                println!("installed; the keyboard restarts by itself");
                return Ok(());
            }
            let w = match args.get(1).map(String::as_str) { Some("official") => nd104_core::kbfirmware::Which::Official, Some("bridge") => nd104_core::kbfirmware::Which::Bridge,
                                                           _ => anyhow::bail!("nd104 kb-flash bridge|official|<file.bin>") };
            nd104_core::kbfirmware::flash(w, &mut |p| { if p % 25 == 0 { println!("{p}%"); } }, &mut |s| println!("{s}"), &|| false).map_err(|e| anyhow::anyhow!("{e:?}"))?;
            Ok(())
        }
        "flash" => {
            // nd104 flash <file>: put the screen into update mode and install a firmware file
            let f = std::path::PathBuf::from(args.get(1).ok_or_else(|| anyhow::anyhow!("nd104 flash <file.bin>"))?);
            nd104_core::firmware::flash(&f, false, &mut |p| { if p % 25 == 0 { println!("{p}%"); } }, &mut |s| println!("{s}"), &|| false)?;
            println!("installed; the screen restarts by itself");
            Ok(())
        }
        "shot" => {
            let scr = Device::screen()?;
            let img = nd104_core::protocol::capture(&scr)?;
            nd104_core::protocol::capture_done(&scr);
            let out = args.get(1).cloned().unwrap_or_else(|| "screen.png".into());
            img.save(&out)?; println!("saved {out}"); Ok(())
        }
        "room-preview" => {
            // nd104 room-preview out.png [send] [item ids...]: the pet's room with your house, these items swapped in
            let mut pet = nd104_core::pet::Pet::load();
            let (f, n) = pet.view();
            let mut room = pet.room();
            for id in args.iter().skip(2).filter(|a| a.contains('.')) {
                if let Some(k) = nd104_core::pet_home::SPOTS.iter().position(|s| s.0 == nd104_core::pet_home::spot_of(id)) { room.spots[k] = id.clone(); }
            }
            if args.iter().any(|a| a == "dead") { room.dead = true; }
            let sc = pagescenes::pet_room(&f, &n, 1, &room);
            if args.iter().any(|a| a == "send") { let scr = Device::screen_or_keyboard()?; println!("sent: {}", nd104_core::scene::send(&scr, pagescenes::PET, &sc)?); }
            let (img, _) = nd104_core::scene::rasterize(&sc.bytes);
            img.save(args.get(1).cloned().unwrap_or_else(|| "room.png".into()))?;
            println!("{} bytes", sc.bytes.len());
            Ok(())
        }
        "page-preview" => {
            // nd104 page-preview system|storage out.png: the page scene with live data (labels on stdout)
            let sc = if args.get(1).map(String::as_str) == Some("storage") {
                // nd104 page-preview storage out.png [fake N]: the real drives, or N made-up ones (to see the layouts)
                let mut ds = nd104_core::sysinfo_ext::drives();
                if let Some(k) = args.get(4).filter(|_| args.get(3).map(String::as_str) == Some("fake")).and_then(|v| v.parse::<usize>().ok()) {
                    let names = ["Samsung 980 PRO", "WD Elements", "SanDisk Extreme", "PNY CS2241 1TB SSD", "Kingston DataTraveler", "Seagate Backup+", "Crucial X9", "Lexar SL660"];
                    ds = (0..k).map(|i| nd104_core::sysinfo_ext::Drive { model: names[i % 8].into(), kind: if i == 0 { "NVMe".into() } else { "USB".into() },
                        free: (100 + i as u64 * 170) * 1_000_000_000, total: (500 + i as u64 * 250) * 1_000_000_000, used_pct: (20 + i * 11 % 75) as u8,
                        health_level: if i == 2 { 1 } else if i > 3 { 3 } else { 0 }, health: if i == 2 { "WARNING".into() } else { "HEALTHY".into() }, dev: String::new(), mounts: vec![format!("/run/media/you/D{i}")] }).collect();
                }
                let new: Vec<bool> = (0..ds.len()).map(|i| args.get(3).map(String::as_str) == Some("fake") && i == 1).collect();
                pagescenes::storage(&ds, &new, args.get(5).and_then(|v| v.parse().ok()).unwrap_or(0), None, None)
            } else if let Some(fx) = args.get(1).and_then(|a| a.strip_prefix("settings")) {
                let rows: Vec<(String, String)> = [("Accent colour", "Purple"), ("Lighting effect", "Solid colour"), ("Brightness", "100%"), ("Speed", "56%"), ("Colour", "Red"), ("Saturation", "100%")]
                    .iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
                pagescenes::settings(&rows, 1, fx == "e", if fx == "r" { 8 } else { 1 }, 0, 255, 255, 3, None)
            } else if let Some(v) = args.get(1).and_then(|a| a.strip_prefix("notes")) {
                // nd104 page-preview notes|notes-typing|notes-empty out.png: your notes (or "empty")
                let demo = v == "-demo";
                let ns = if demo { [("Buy milk", true), ("Call the dentist about Friday", false), ("Finish the Storage screen", true), ("Water the plants", false)]
                    .iter().map(|(t, d)| nd104_core::store::Note { text: t.to_string(), done: *d }).collect() } else { nd104_core::store::notes_load() };
                let rows: Vec<(String, bool)> = ns.iter().take(6).map(|n| (n.text.clone(), n.done)).collect();
                let typing = v == "-typing";
                let mut rows = rows; if typing { if let Some(r) = rows.last_mut() { r.0.push('_'); } }
                let left = ns.iter().filter(|n| !n.done).count();
                pagescenes::notes(&rows, if typing { Some(rows.len().saturating_sub(1)) } else { None },
                                  if typing { "Typing  ·  Esc to finish" } else { "Press the knob to type" }, left, v == "-empty" || ns.is_empty())
            } else if args.get(1).map(String::as_str) == Some("wifi") {
                let (f, n) = nd104_core::sysinfo_ext::WifiMonitor::new().poll();
                pagescenes::wifi(&f, n[0], n[1] == 1, &speedtest::State::default())
            } else if let Some(ph) = args.get(1).and_then(|a| a.strip_prefix("pomodoro")) {
                let phase: u8 = ph.parse().unwrap_or(1);
                pagescenes::pomodoro(phase, phase != 0, if phase == 1 { 2 } else { 3 }, if phase == 0 { 25 * 60 } else { 17 * 60 + 42 }, 25 * 60, &knob::pomodoro_presets(), 0)
            } else {
                let mut st = nd104_core::sysinfo_ext::Stats::new();
                let _ = st.cpu_percent(); std::thread::sleep(std::time::Duration::from_millis(400));
                let (pct, used, total) = st.memory();
                let hist: Vec<u8> = (0..58).map(|k| (20.0 + 15.0 * ((k as f32) / 5.0).sin().abs() + (k % 7) as f32 * 3.0) as u8).collect();
                pagescenes::system(st.cpu_percent(), pct, used as f32, total as f32, st.cpu_temp_c().unwrap_or(0.0) as f32 * 9.0 / 5.0 + 32.0, "F", &hist, nd104_core::sysinfo_ext::uptime_secs())
            };
            // a last argument "send": also put it on the real screen (Storage only; the engine redraws it within a minute)
            if args.get(1).map(String::as_str) == Some("storage") && args.last().map(String::as_str) == Some("send") {
                let scr = Device::screen_or_keyboard()?;
                println!("sent: {}", nd104_core::scene::send(&scr, pagescenes::STORAGE, &sc)?);
            }
            if args.get(1).is_some_and(|a| a.starts_with("notes")) && args.last().map(String::as_str) == Some("send") {
                let scr = Device::screen_or_keyboard()?;
                println!("sent: {}", nd104_core::scene::send(&scr, pagescenes::NOTES, &sc)?);
            }
            let (img, labels) = nd104_core::scene::rasterize(&sc.bytes);
            img.save(args.get(2).cloned().unwrap_or_else(|| "page.png".into()))?;
            for l in labels { println!("{}\t{}\t{}\t{}\t{}\t{:06x}\t{}", l.x, l.y, l.w, l.font, l.align, l.color, l.text); }
            eprintln!("{} bytes", sc.bytes.len());
            Ok(())
        }
        "pic-speed" => {
            // nd104 pic-speed: time one full-size map picture (slot 9) going to the screen
            let scr = Device::screen_or_keyboard()?;
            let img = image::RgbImage::from_fn(160, 86, |x, y| image::Rgb([(x * 3) as u8, (y * 5) as u8, 90]));
            let t = std::time::Instant::now();
            let ok = p::picture_k(&scr, 9, &img, 2)?;
            println!("ok {ok} in {} ms", t.elapsed().as_millis());
            Ok(())
        }
        "radar-preview" => {
            // nd104 radar-preview <dir> [lat lon] [zoom]: the radar screen for the Studio town (or anywhere), every frame as PNG
            let cfg = Config::load();
            let (mut lat, mut lon) = (cfg.get("weather", "lat").and_then(|v| v.as_float()).unwrap_or(0.0), cfg.get("weather", "lon").and_then(|v| v.as_float()).unwrap_or(0.0));
            let home = radar::View::at(lat, lon, radar::ZHOME);
            if let (Some(a), Some(b)) = (args.get(2).and_then(|v| v.parse().ok()), args.get(3).and_then(|v| v.parse().ok())) { lat = a; lon = b; }   // test elsewhere
            let z = args.get(4).and_then(|v| v.parse().ok()).unwrap_or(radar::ZHOME);
            let r = radar::fetch_now(radar::View::at(lat, lon, z), Some(home), &cfg.str("weather", "name", ""));
            let dir = std::path::PathBuf::from(args.get(1).cloned().unwrap_or_else(|| ".".into()));
            println!("{} frames, map {}, {}", r.frames.len(), r.map.is_some(), r.error);
            for i in 0..r.frames.len() {
                let (img, labels) = radar::preview(&r, Some(i), radar::Mode::UpDown);
                img.save(dir.join(format!("radar_{i:02}.png")))?;
                if i == 0 { for l in labels { println!("{}\t{}\t{}\t{}\t{}\t{:06x}\t{}", l.x, l.y, l.w, l.font, l.align, l.color, l.text); } }
                println!("frame {i}: {} rain blocks", r.frames[i].grid.iter().filter(|v| **v > 0).count());
            }
            Ok(())
        }
        "fish-colours" => {
            // nd104 fish-colours out.png key...: each fish in every colour, 4x (to check the recolouring)
            let keys: Vec<&str> = args.iter().skip(2).map(String::as_str).collect();
            let (cw, ch) = (34u32 * 4, 26u32 * 4);
            let mut sheet = image::RgbImage::from_pixel(cw * 8, ch * keys.len() as u32, image::Rgb([36, 96, 110]));
            for (r, k) in keys.iter().enumerate() {
                for m in 0..8u32 {
                    let img = nd104_core::tank_art::picture(&if m == 0 { k.to_string() } else { format!("{k}@{m}") });
                    for (x, y, px) in img.enumerate_pixels() { if *px != nd104_core::tank_art::KEY { for dy in 0..4 { for dx in 0..4 { sheet.put_pixel(m * cw + x * 4 + dx, r as u32 * ch + y * 4 + dy, *px); } } } }
                }
            }
            sheet.save(args.get(1).cloned().unwrap_or_else(|| "colours.png".into()))?;
            Ok(())
        }
        "tile" => { let k = args.get(1).cloned().unwrap_or_default(); tiles::draw(&format!("nd104:{k}")).ok_or_else(|| anyhow::anyhow!("no tile {k}"))?.save(args.get(2).cloned().unwrap_or_else(|| "tile.png".into()))?; Ok(()) }
        "dj-art" => { std::fs::write(args.get(1).cloned().unwrap_or_else(|| "dj.png".into()), nowplaying::dj_art())?; Ok(()) }
        "scene-png" => {
            // nd104 scene-png <app 0-7> <out.png> [step]: an app screen as Studio previews it (labels on stdout, tab separated)
            let app: usize = args.get(1).and_then(|v| v.parse().ok()).unwrap_or(5);
            let out = args.get(2).cloned().unwrap_or_else(|| "scene.png".into());
            let step: u32 = args.get(3).and_then(|v| v.parse().ok()).unwrap_or(9);
            let sc = apps::scenes_demo(app, step).ok_or_else(|| anyhow::anyhow!("no scene for app {app}"))?;
            let (im, labels) = nd104_core::scene::rasterize(&sc.bytes);
            im.save(&out)?;
            for l in labels { println!("{}\t{}\t{}\t{}\t{}\t{:06x}\t{}", l.x, l.y, l.w, l.font, l.align, l.color, l.text); }
            Ok(())
        }
        "scene-anim" => {
            // nd104 scene-anim: play a d6 roll's frames to the screen for a few seconds
            let scr = Device::screen()?;
            let t = std::time::Instant::now();
            let mut n = 0;
            while t.elapsed().as_secs() < 4 {
                let sc = apps::scenes_demo(5, (n % 9) as u32).ok_or_else(|| anyhow::anyhow!("no scene"))?;
                nd104_core::scene::send(&scr, 5, &sc)?;
                n += 1;
                std::thread::sleep(std::time::Duration::from_millis(60));
            }
            println!("{n} frames in 4 s");
            Ok(())
        }
        "scene-time" => {
            // nd104 scene-time: how long one dice frame takes to reach the screen
            let sc = apps::scenes_demo(5, 4).ok_or_else(|| anyhow::anyhow!("no scene"))?;
            let scr = Device::screen()?;
            for _ in 0..5 {
                let t = std::time::Instant::now();
                let ok = nd104_core::scene::send(&scr, 5, &sc)?;
                println!("{} bytes in {:?} ({})", sc.bytes.len(), t.elapsed(), if ok { "ok" } else { "refused" });
            }
            Ok(())
        }
        "scene-preview" => {
            // nd104 scene-preview <app 0-7> <step> <out.bin>: an app screen's drawing list with sample data
            let app: usize = args.get(1).and_then(|v| v.parse().ok()).unwrap_or(5);
            let step: u32 = args.get(2).and_then(|v| v.parse().ok()).unwrap_or(9);
            let out = args.get(3).cloned().unwrap_or_else(|| "scene.bin".into());
            let sc = apps::scenes_demo(app, step).ok_or_else(|| anyhow::anyhow!("no scene for app {app}"))?;
            std::fs::write(&out, &sc.bytes)?;
            println!("{} bytes", sc.bytes.len());
            Ok(())
        }
        "new-tank" => {
            // nd104 new-tank fresh|salt [name]: a planted (fresh) or live-rock (salt) tank with starter fish; coins and food kept
            use nd104_core::tank;
            let water = args.get(1).map(|s| s.as_str()).unwrap_or("fresh");
            let old = tank::Tank::load();
            let mut t = tank::Tank::load();
            t.s = tank::new_tank(args.get(2).map(|s| s.as_str()).unwrap_or(&old.s.name), water);
            t.s.coins = t.s.coins.max(old.s.coins); t.s.food = t.s.food.max(old.s.food); t.s.keys_seen = old.s.keys_seen;
            t.save();
            println!("new {} tank", t.s.water);
            Ok(())
        }
        "tank-art" => {
            // every fish-tank picture on one sheet, 3x, to check the artwork
            use nd104_core::{tank, tank_art};
            let names: Vec<&str> = tank::FRESH.iter().chain(tank::SALT.iter()).map(|s| s.key).chain(tank::ITEMS.iter().map(|i| i.key))
                .chain(["coin1", "coin5", "coin10", "pearl", "flakes"]).collect();
            let (cw, ch) = (50u32, 70u32);
            let cols = 12u32;
            let mut sheet = image::RgbImage::from_pixel(cw * cols * 3, ((names.len() as u32 + cols - 1) / cols) * ch * 3, image::Rgb([40, 120, 120]));
            for (i, n) in names.iter().enumerate() {
                let img = tank_art::picture(n);
                let big = image::imageops::resize(&img, img.width() * 3, img.height() * 3, image::imageops::FilterType::Nearest);
                let (ox, oy) = ((i as u32 % cols) * cw * 3, (i as u32 / cols) * ch * 3);
                for (x, y, px) in big.enumerate_pixels() { if *px != tank_art::KEY { sheet.put_pixel(ox + x, oy + y, *px); } }
            }
            let out = args.get(1).cloned().unwrap_or_else(|| "tank_art.png".into());
            sheet.save(&out)?;
            println!("saved {out} ({} pictures)", names.len());
            Ok(())
        }
        "game-pictures" => {
            let names = ["keycap", "up", "down", "left", "right", "rock", "paper", "scissors", "lock", "unlocked", "pick"];
            let mut sheet = image::RgbImage::new(44 * names.len() as u32, 44);
            for (i, n) in names.iter().enumerate() { image::imageops::overlay(&mut sheet, &games::picture(n), 44 * i as i64 + 2, 2); }
            let out = args.get(1).cloned().unwrap_or_else(|| "game_pictures.png".into());
            sheet.save(&out)?;
            println!("saved {out}");
            Ok(())
        }
        "apps-preview" => {
            let mut a = apps::Apps::new();
            for i in 0..a.list.len() {
                a.cur = i;
                let v = a.view();
                std::thread::sleep(std::time::Duration::from_millis(1500));   // let prices/agenda load
                let v2 = a.view();
                println!("{:?} | {:?}", v2.fields.iter().take(9).filter(|x| !x.is_empty()).collect::<Vec<_>>(), &v.nums);
            }
            Ok(())
        }
        other => { eprintln!("unknown command {other}: use daemon | time | weather | autostart [on|off]"); Ok(()) }
    }
}

//! The engine's main loop (one per login): time, weather, now playing, page data, backups.
use crate::knob::{Knob, Shared, SharedState};
use crate::nowplaying::NowPlaying;
use crate::platform;
use nd104_core::{config::Config, device::{self, Device}, paths, protocol as p, say, store, sysinfo_ext, weather};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

pub fn run() -> anyhow::Result<()> {
    // one engine at a time: a second one (e.g. `nd104` typed with no command) would fight the first over the keyboard
    // and overwrite its remote-control address, so it stops here. The lock goes with the process.
    {
        static LOCK: std::sync::OnceLock<std::fs::File> = std::sync::OnceLock::new();
        let _ = std::fs::create_dir_all(nd104_core::paths::config_dir());
        let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(nd104_core::paths::config_dir().join("engine.lock"))?;
        // (a few seconds' grace: an engine that was just asked to quit, e.g. by Studio's restart, may still be closing)
        let mut tries = 0;
        while f.try_lock().is_err() && tries < 30 { tries += 1; std::thread::sleep(Duration::from_millis(100)); }
        if tries == 30 {
            eprintln!("The ND104 engine is already running (Studio's Overview page can restart it). Commands: nd104 remote page, nd104 bt-status, ...");
            std::process::exit(1);
        }
        let _ = LOCK.set(f);
    }
    say!("ND104 engine {} starting", env!("CARGO_PKG_VERSION"));
    {
        let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
        say!("engine program: {exe}");
        let _ = nd104_core::paths::write_atomic(&nd104_core::paths::engine_info_file(), format!("{}\n{exe}\n", env!("CARGO_PKG_VERSION")).as_bytes());
    }
    for r in store::restore_missing() { say!("backup: restored {r}"); }
    let shared: Shared = Arc::new(parking_lot::Mutex::new(SharedState::default()));
    let mut counting_keys = false;                          // typing stats: count keys (never which) once the screen is on
    let sh = shared.clone();
    std::thread::Builder::new().name("knob".into()).spawn(move || Knob::new(sh).run())?;

    // watchdog: if the main loop stops for 3 minutes (not counting sleep), say where (thread names + last step)
    let beat = Arc::new(parking_lot::Mutex::new((Instant::now(), "start")));
    let b2 = beat.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(30));
        let (t, step) = *b2.lock();
        if t.elapsed() > Duration::from_secs(180) { say!("watchdog: main loop stalled for 3 minutes in step '{step}'"); *b2.lock() = (Instant::now(), step); }
    });

    let mut media = platform::media();
    let mut np = NowPlaying::new();
    let mut stats = sysinfo_ext::Stats::new();
    let mut wifi = sysinfo_ext::WifiMonitor::new();
    let mut tx_cache = std::collections::HashMap::new();
    let never = Instant::now() - Duration::from_secs(1_000_000);
    let (mut last_time, mut last_weather, mut last_sys, mut last_drv, mut last_wifi, mut last_wifi_page) = (never, never, never, never, never, never);
    let (mut page_scenes, mut page_scenes_checked, mut sys_hist, mut page_bits) = (false, never, Vec::<u8>::new(), 0u8);
    let (mut last_cpu, mut cpu_now) = (never, 0u8);
    let mut last_boot_byte: Option<u8> = None;
    let (mut last_accent_check, mut accent_sent, mut accent_boot): (Instant, Option<u32>, Option<u8>) = (never, None, None);
    let mut wifi_data: Option<(Vec<String>, Vec<u8>)> = None;
    let mut present = false;
    let mut link_was = "";
    let mut forecast_on = true;
    let wall = || SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs_f64();
    let mut wall_gap = wall() - Instant::now().duration_since(never).as_secs_f64();
    let mut last_backup = Instant::now();

    loop {
        *beat.lock() = (Instant::now(), "loop");
        let _ = std::fs::write(paths::heartbeat_file(), (wall() as u64).to_string());
        let cfg = Config::load();
        let backup_every = Duration::from_secs(60 * cfg.int("backup", "interval_minutes", 10).max(1) as u64);
        let first_backup_due = last_backup.elapsed() + Duration::from_secs(60) >= backup_every;
        // the PC was asleep: monotonic time stood still while the wall clock moved on
        let gap = wall() - Instant::now().duration_since(never).as_secs_f64();
        if gap - wall_gap > 60.0 {
            say!("resume: PC slept {:.0} min, resyncing", (gap - wall_gap) / 60.0);
            wall_gap = gap;
            last_time = never; last_weather = never; last_backup = never;
            np.resend();
            shared.lock().pet_stage_sent = None;
        }
        if std::mem::take(&mut shared.lock().screen_restarted) {
            last_time = never; last_weather = never; forecast_on = true;
            tx_cache.clear();
            np.resend();
        }
        let link_now = device::keyboard_link();
        if link_now.is_empty() {
            if present { say!("keyboard disconnected"); present = false; }
            std::thread::sleep(Duration::from_secs(2));
            continue;
        }
        // switching link (cable / Bluetooth / 2.4G) is a reconnect: the screen may have missed everything meanwhile
        if !present || link_now != link_was {
            say!("keyboard connected ({link_now})");
            present = true; link_was = link_now; last_time = never; last_weather = never; forecast_on = true; tx_cache.clear(); np.resend();
        }
        let page = shared.lock().page;
        let since = shared.lock().since;

        *beat.lock() = (Instant::now(), "time");
        if last_time.elapsed() >= Duration::from_secs(60 * cfg.int("time", "interval_minutes", 60).max(1) as u64) {
            if let Ok(kb) = Device::keyboard() {
                if p::set_time(&kb, chrono::Local::now().naive_local()).is_ok() { say!("time synced {}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S")); last_time = Instant::now(); }
            }
        }
        *beat.lock() = (Instant::now(), "weather");
        if let (Some(lat), Some(lon)) = (cfg.float("weather", "lat"), cfg.float("weather", "lon")) {
            if last_weather.elapsed() >= Duration::from_secs(60 * cfg.int("weather", "interval_minutes", 30).max(5) as u64) {
                match weather::fetch(lat, lon) {
                    Ok(w) => {
                        let icon = if cfg.bool("weather", "send_icon", true) { weather::wmo_icon(w.code, w.is_day) } else { 2 };
                        if let Ok(kb) = Device::keyboard() { let _ = p::set_weather(&kb, w.current, w.max, w.min, icon); }
                        say!("weather {}°C ({}..{}) icon {icon}", w.current, w.min, w.max);
                        last_weather = Instant::now();
                        if forecast_on && cfg.bool("weather", "forecast", true) {
                            if let (Ok(days), Ok(kb)) = (weather::forecast(lat, lon, cfg.str("weather", "units", "F") == "F"), Device::keyboard()) {
                                match p::forecast(&kb, &days, &cfg.str("weather", "name", "")) {
                                    Ok(Some(p::OK)) => say!("forecast: {}", days.iter().map(|d| format!("{} {}/{}", d.name, d.hi, d.lo)).collect::<Vec<_>>().join(", ")),
                                    Ok(Some(p::UNKNOWN)) => { forecast_on = false; say!("forecast: screen firmware has no forecast"); }
                                    r => say!("forecast: not accepted ({r:?})"),
                                }
                            }
                        }
                    }
                    Err(e) => { say!("weather fetch failed: {e}"); last_weather = Instant::now() - Duration::from_secs(60 * 28); }
                }
            }
        }
        *beat.lock() = (Instant::now(), "now playing");
        if cfg.bool("nowplaying", "enabled", true) { np.tick(&mut *media, page); }

        *beat.lock() = (Instant::now(), "pages");
        let arrived = |since: Option<Instant>, last: Instant| since.is_some_and(|s| s > last);
        if !counting_keys && cfg.bool("firmware", "app_typing", true) { counting_keys = true; platform::count_keys(&crate::apps::KEYSTROKES); }
        // the master accent: the screen's own buttons and selections follow it (sent when it changes or the screen restarted)
        if last_accent_check.elapsed() >= Duration::from_secs(3) {
            last_accent_check = Instant::now();
            let c = crate::pagescenes::studio_accent();   // (Studio's choice; the pages draw with the screen's own, pagescenes::accent)
            let restarted = screen_boot_changed(&mut accent_boot);
            // a screen that runs Settings itself keeps its own accent: adopt it unless Studio's config changed since
            let on_screen = Device::keyboard().ok().and_then(|kb| p::query(&kb, 0x49).ok().flatten()) == Some(1);
            // the screen's preset, read twice: a reply says only its value, not what was asked, and on a slow link (Bluetooth,
            // the emulator) a late "1" from the question before could pass for "preset 1" (green) and flip every page's colour
            let preset = || Device::keyboard().ok().and_then(|kb| p::query(&kb, 0x4A).ok().flatten()).filter(|i| *i < 8);
            let dev = if on_screen { preset().filter(|a| preset() == Some(*a)) } else { None };
            let dev_c = dev.map(|i| u32::from_str_radix(&crate::knob::ACCENTS[i as usize].1[1..], 16).unwrap_or(0));
            let studio_changed = accent_sent.is_some_and(|a| a != c);
            if let (Some(d), false) = (dev_c, studio_changed) {
                if Some(d) != accent_sent || d != c {
                    let mut cf = Config::load();
                    cf.set("firmware", "accent", crate::knob::ACCENTS[dev.unwrap() as usize].1);
                    if cf.get("firmware", "order").is_some() && d != c { let _ = cf.save(); say!("accent: the screen's own choice kept"); }
                    accent_sent = Some(d);
                }
            } else if Some(c) != accent_sent || restarted {
                let ok = Device::screen_or_keyboard().ok().and_then(|d| d.np(&nd104_core::frames::ctrl(&[29, (c >> 16) as u8, (c >> 8) as u8, c as u8])).ok().flatten());
                if ok == Some(0xFE) { accent_sent = Some(c); }
            }
        }
        // the page scenes (System, Storage) need the firmware that has them: it answers query 7
        if page_scenes_checked.elapsed() > Duration::from_secs(30) || screen_boot_changed(&mut last_boot_byte) {
            page_scenes_checked = Instant::now();
            page_bits = Device::keyboard().ok().and_then(|kb| p::query(&kb, 8).ok().flatten()).filter(|v| *v < 0xF0).unwrap_or(0);
            page_scenes = page_bits & 1 == 1;
        }
        // CPU history: sampled every second all the time, so the System page opens with the last minute already drawn
        if last_cpu.elapsed() >= Duration::from_millis(950) {
            last_cpu = Instant::now();
            cpu_now = stats.cpu_percent();
            sys_hist.push(cpu_now); if sys_hist.len() > 58 { sys_hist.remove(0); }
        }
        if page == Some(0xE2) && (last_sys.elapsed() >= Duration::from_secs(if page_scenes { 1 } else { 2 }) || arrived(since, last_sys)) {
            last_sys = Instant::now();
            let cpu = cpu_now;
            let (pct, used, total) = stats.memory();
            let mut t = stats.cpu_temp_c().unwrap_or(0.0);
            if cfg.str("firmware", "units", "F") == "F" { t = t * 9.0 / 5.0 + 32.0; }
            // the drawing first (it's what you see), then the numbers message (slow keyboard relay)
            if page_scenes && !cfg.bool("debug", "no_system_scene", false) {
                let unit = cfg.str("firmware", "units", "F");
                let sc = crate::pagescenes::system(cpu, pct, used as f32, total as f32, t as f32, &unit, &sys_hist, sysinfo_ext::uptime_secs());
                if let Ok(scr) = Device::screen_or_keyboard() { let _ = nd104_core::scene::send(&scr, crate::pagescenes::SYSTEM, &sc); }
            }
            if !cfg.bool("debug", "no_system_stats", false) { if let Ok(kb) = Device::screen_or_keyboard() { let _ = p::system_stats(&kb, cpu, pct, t.round().clamp(-128.0, 127.0) as i8, (used * 10.0) as u16, (total * 10.0) as u16); } }
        }
        // Storage: firmware with page scenes is drawn by the knob thread (crate::storage); older firmware gets text
        if page == Some(0xE6) && !page_scenes && (last_drv.elapsed() >= Duration::from_secs(60) || arrived(since, last_drv)) {
            last_drv = Instant::now();
            let (f, n) = sysinfo_ext::drives_page();
            if let Ok(kb) = Device::keyboard() { let _ = p::text_page(&kb, 2, &f, &n, &mut tx_cache, true); }
        }
        let wifi_every = Duration::from_secs(if page == Some(0xE4) { 5 } else { 10 });
        if last_wifi.elapsed() >= wifi_every {
            last_wifi = Instant::now();
            wifi_data = Some(wifi.poll());                     // downtime counts even when the page is hidden
            if let Some((f, n)) = &wifi_data { crate::speedtest::set_wifi(f, n); }
        }
        if page == Some(0xE4) && (last_wifi_page.elapsed() >= Duration::from_secs(5) || arrived(since, last_wifi_page)) {
            if let (Some((f, n)), Ok(kb)) = (&wifi_data, Device::keyboard()) { let _ = p::text_page(&kb, 0, f, n, &mut tx_cache, arrived(since, last_wifi_page)); }
            if page_bits & 4 != 0 {
                if let (Some((f, n)), Ok(scr)) = (&wifi_data, Device::screen_or_keyboard()) {
                    let _ = nd104_core::scene::send(&scr, crate::pagescenes::WIFI, &crate::pagescenes::wifi(f, n[0], n.get(1) == Some(&1), &crate::speedtest::state()));
                }
            }
            last_wifi_page = Instant::now();
        }

        *beat.lock() = (Instant::now(), "backup");
        if last_backup.elapsed() >= backup_every || (first_backup_due && last_backup == never) {
            last_backup = Instant::now();
            match store::backup_now(48) {
                Ok(Some(s)) => say!("backup: saved {}", s.file_name().unwrap().to_string_lossy()),
                Ok(None) => {}
                Err(e) => say!("backup failed: {e}"),
            }
        }
        // a second between rounds, but a screen switch wakes it at once (its drawing shouldn't wait for the turn)
        let seen = shared.lock().since;
        for _ in 0..20 { std::thread::sleep(Duration::from_millis(50)); if shared.lock().since != seen { break; } }
    }
}


/// The screen restarted (a new firmware, or a crash): its restart counter changed. Then capabilities are checked again.
fn screen_boot_changed(last: &mut Option<u8>) -> bool {
    let now = Device::keyboard().ok().and_then(|kb| p::query(&kb, 0x84).ok().flatten()).filter(|b| *b < 0xFA);
    let changed = now.is_some() && last.is_some() && now != *last;
    if now.is_some() { *last = now; }
    changed
}

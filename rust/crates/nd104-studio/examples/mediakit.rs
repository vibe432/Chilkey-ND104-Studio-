//! Media kit controller: runs the every-screen showcase emulator (no window) and takes commands on 127.0.0.1:47300,
//! one per line, so a script can drive the screen and save screenshots / GIFs / videos for GitHub.
//! usage: mediakit <screen.bin>   (run with XDG_CONFIG_HOME = a sandbox; the engine of that sandbox feeds it)
//! commands: shot <file.png> [scale] | rec <file.gif|file.mp4> | stop | turn <n> | press | calc | combo r,c[+r,c..] [ms]
//!           np <b0> <b1>.. | remote <engine command..> | time YYYY-MM-DDTHH:MM:SS | status | quit
use nd104_core::{device, firmware};
use std::io::{BufRead, BufReader, Write};
use std::time::Duration;

fn main() {
    let fw = std::env::args().nth(1).expect("screen firmware file");
    let opts = nd104_kbemu::gui::EmuOptions {
        screen_mcu: Some(fw),
        screen_ui: firmware::official_ui_path().ok().map(|p| p.display().to_string()),
        profile: Some("mediakit".into()),
        port: Some(device::emu::SHOWCASE_PORT),
        keyboard_fw: std::env::var("KB_FW").ok(),   // e.g. the screen-link mod, for the lighting rows of Settings
        ..Default::default()
    };
    let mut panel = nd104_kbemu::gui::EmuPanel::try_new(opts).expect("emulator");
    device::emu::set_target_showcase(true).expect("target");
    let l = std::net::TcpListener::bind("127.0.0.1:47300").expect("port 47300");
    eprintln!("mediakit: listening on 47300");
    for s in l.incoming().flatten() {
        let mut w = s.try_clone().unwrap();
        for line in BufReader::new(s).lines() {
            let Ok(line) = line else { break };
            let a: Vec<&str> = line.split_whitespace().collect();
            let reply = match a.as_slice() {
                ["shot", f] => panel.screenshot(std::path::Path::new(f), 4).unwrap_or_else(|e| format!("err {e}")),
                ["shot", f, k] => panel.screenshot(std::path::Path::new(f), k.parse().unwrap_or(4)).unwrap_or_else(|e| format!("err {e}")),
                ["rec", f] => { panel.record_start(f.into()); "ok".into() }
                ["stop"] => {
                    panel.record_stop();
                    let mut r = "err no result".to_string();
                    for _ in 0..1200 { if let Some(x) = panel.record_result() { r = match x { Ok(m) => m, Err(e) => format!("err {e}") }; break; } std::thread::sleep(Duration::from_millis(100)); }
                    r
                }
                ["turn", n] => { panel.knob_turn(n.parse().unwrap_or(1)); "ok".into() }
                ["press"] => { panel.knob_click_now(); "ok".into() }
                ["calc"] => { panel.calc_tap(); "ok".into() }
                ["peek", a, n] => {                                // screen memory, hex: "ok 0011aa.."
                    let a = u32::from_str_radix(a.trim_start_matches("0x"), 16).unwrap_or(0);
                    match panel.screen_peek(a, n.parse().unwrap_or(4)) { Some(v) => format!("ok {}", v.iter().map(|b| format!("{b:02x}")).collect::<String>()), None => "err no answer".into() }
                }
                ["combo", keys, rest @ ..] => {
                    let k: Vec<(usize, usize)> = keys.split('+').filter_map(|p| { let mut i = p.split(','); Some((i.next()?.parse().ok()?, i.next()?.parse().ok()?)) }).collect();
                    panel.combo(&k, rest.first().and_then(|m| m.parse().ok()).unwrap_or(80.0)); "ok".into()
                }
                ["np", bytes @ ..] => {
                    let b: Vec<u8> = bytes.iter().filter_map(|x| x.parse().ok()).collect();
                    match device::Device::keyboard().and_then(|kb| kb.np(&b)) { Ok(r) => format!("ok {r:?}"), Err(e) => format!("err {e}") }
                }
                ["remote", rest @ ..] => nd104_core::remote::send(&rest.join(" ")).unwrap_or_else(|e| format!("err {e}")),
                ["time", t] => match chrono::NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H:%M:%S") {
                    Ok(d) => match device::Device::keyboard().and_then(|kb| nd104_core::protocol::set_time(&kb, d).map_err(Into::into)) { Ok(()) => "ok".into(), Err(e) => format!("err {e}") },
                    Err(e) => format!("err {e}"),
                },
                ["status"] => { let (h, n) = panel.screen_status(); format!("ok frame {n} halted {h:?} rec {:?}", panel.record_now()) }
                ["quit"] => { let _ = device::emu::set_target_showcase(false); let _ = writeln!(w, "bye"); std::process::exit(0) }
                _ => "err unknown".into(),
            };
            if writeln!(w, "{reply}").is_err() { break; }
        }
    }
}

use nd104_core::{spotify::Spotify, weather, sysinfo_ext, store};
fn main() {
    let mut sp = Spotify::default();
    println!("spotify ready: {}", sp.ready());
    if let Ok(Some(p)) = sp.player() { println!("playing on: {}", p["device"]["name"]); }
    println!("playlists: {:?}", sp.playlists().map(|v| v.len()));
    println!("weather: {:?}", weather::fetch(0.0, 0.0).map(|w| w.current));
    println!("drives page: {:?}", sysinfo_ext::drives_page());
    println!("wifi: {:?}", sysinfo_ext::wifi_now());
    println!("bluetooth: {:?}", sysinfo_ext::bluetooth(None));
    let mut s = sysinfo_ext::Stats::new(); std::thread::sleep(std::time::Duration::from_millis(300));
    println!("cpu {}% mem {:?} temp {:?}", s.cpu_percent(), s.memory(), s.cpu_temp_c());
    println!("notes: {}, snapshots: {}", store::notes_load().len(), store::snapshots().len());
}

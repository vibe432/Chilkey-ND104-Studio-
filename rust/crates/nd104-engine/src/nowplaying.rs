//! Mirrors the media player onto the screen's Now playing page; sends only what changed.
use crate::platform::{Art, Media, Track};
use nd104_core::{config::Config, device::Device, protocol as p, say};
use std::time::Instant;

pub struct NowPlaying {
    track: Option<(String, String)>,
    playing: Option<bool>,
    expect_pos: f64,
    last_state: Option<Instant>,
    pub art_pending: Option<Art>,
    art_retry: Option<Instant>,
    retry_at: Option<Instant>,
    fc_logged: bool,
    pub last: Option<Track>,
    /// over Bluetooth a cover takes ~half a minute: it goes in the background; Some(ok) when it finished
    art_newer: bool,
    bt_art: std::sync::Arc<std::sync::Mutex<Option<Option<bool>>>>,
}

impl NowPlaying {
    pub fn new() -> Self {
        NowPlaying { track: None, playing: None, expect_pos: 0.0, last_state: None, art_pending: None, art_retry: None,
                     retry_at: None, fc_logged: false, last: None, art_newer: false, bt_art: Default::default() }
    }
    pub fn resend(&mut self) { self.track = None; }

    fn send_art(&mut self, art: Art, page: Option<u8>) {
        self.art_pending = None;
        if page != Some(0xE1) { self.art_pending = Some(art); self.art_retry = None; return; }   // sent when the page opens
        if !Config::load().bool("nowplaying", "art", true) { return; }
        let scr = Device::screen();
        if scr.is_err() {                                                // wireless: send it over the keyboard's link, in the background
            let mut g = self.bt_art.lock().unwrap();
            if matches!(*g, Some(None)) { self.art_pending = Some(art); self.art_newer = true; return; }   // one is still on its way: this one after it
            *g = Some(None);
            drop(g);
            self.art_newer = false;
            let slot = self.bt_art.clone();
            let keep = art.clone();
            std::thread::spawn(move || {
                let img = match &art {
                    Art::None => None,
                    Art::Url(u) => nd104_core::spotify::fetch_bytes(u).and_then(|b| image::load_from_memory(&b).ok()),
                    Art::Bytes(b) => image::load_from_memory(b).ok(),
                };
                let t0 = Instant::now();
                let ok = match Device::keyboard().map(|kb| p::album_art(&kb, img.as_ref())) {
                    Ok(Ok(Some(p::OK))) => { if img.is_some() { say!("album art sent over Bluetooth ({:.1} s)", t0.elapsed().as_secs_f32()); } true }
                    r => { say!("album art over Bluetooth didn't land ({:?}), trying again shortly", r.map(|x| x.map_err(|e| e.to_string())).map_err(|e| e.to_string())); false }
                };
                *slot.lock().unwrap() = Some(Some(ok));
            });
            self.art_pending = Some(keep);                               // kept until it is known to have landed
            self.art_retry = Some(Instant::now() + std::time::Duration::from_secs(3600));
            return;
        }
        let Ok(scr) = scr else { return };
        let img = match &art {
            Art::None => None,
            Art::Url(u) => nd104_core::spotify::fetch_bytes(u).and_then(|b| image::load_from_memory(&b).ok()),
            Art::Bytes(b) => image::load_from_memory(b).ok(),
        };
        let t0 = Instant::now();
        match p::album_art(&scr, img.as_ref()) {
            Ok(Some(p::OK)) if img.is_some() => say!("album art sent ({:.1} s)", t0.elapsed().as_secs_f32()),
            Ok(_) if img.is_some() => { self.art_pending = Some(art); self.art_retry = Some(Instant::now() + std::time::Duration::from_secs(10)); }
            Err(e) => say!("album art: {e}"),
            _ => {}
        }
    }

    pub fn tick(&mut self, media: &mut dyn Media, page: Option<u8>) {
        let now = Instant::now();
        if self.retry_at.is_some_and(|t| now < t) { return; }
        let Ok(kb) = Device::keyboard() else { return };
        let Some(t) = media.now() else {
            if self.track.is_some() {
                let _ = p::nowplaying_clear(&kb);
                self.send_art(Art::None, page);
                say!("now playing: cleared");
            }
            self.track = None;
            self.last = None;
            return;
        };
        self.last = Some(t.clone());
        {   // a Bluetooth cover finished: done, or try again in 15 s
            let mut g = self.bt_art.lock().unwrap();
            if let Some(Some(ok)) = *g {
                *g = None;
                if ok && !self.art_newer { self.art_pending = None; self.art_retry = None; }
                else if ok { self.art_retry = None; }                    // the song changed meanwhile: its cover next
                else { self.art_retry = Some(now + std::time::Duration::from_secs(15)); }
            }
        }
        if let Some(a) = self.art_pending.clone() {
            if page == Some(0xE1) && self.art_retry.is_none_or(|r| now >= r) { self.send_art(a, page); }
        }
        let key = (t.title.clone(), t.artist.clone());
        if self.track.as_ref() != Some(&key) {
            match p::nowplaying(&kb, &key.0, &key.1) {
                Ok(Some(p::UNKNOWN)) => {
                    if !self.fc_logged { say!("now playing: screen did not know the command yet (starting up?), retrying"); self.fc_logged = true; }
                    self.retry_at = Some(now + std::time::Duration::from_secs(60));
                    return;
                }
                Ok(Some(p::OK)) => {}
                _ => return,
            }
            self.track = Some(key.clone());
            self.playing = None;
            say!("now playing: {} - {}", key.0, key.1);
            // Spotify DJ's voice segments have no cover: show a DJ picture instead of the empty placeholder
            let dj = key.1.trim() == "DJ X" || key.1.to_lowercase().starts_with("dj x");
            self.art_pending = Some(if dj && matches!(t.art, Art::None) {
                match nd104_core::spotify::DJ_COVER.lock().unwrap().clone() { Some(u) => Art::Url(u), None => Art::Bytes(dj_art()) }
            } else { t.art.clone() });
            self.art_retry = None;
        }
        let since = self.last_state.map(|s| now.duration_since(s).as_secs_f64()).unwrap_or(1e9);
        let expected = self.expect_pos + if self.playing == Some(true) { since } else { 0.0 };
        if Some(t.playing) != self.playing || (expected - t.pos_s as f64).abs() > 2.0 || since >= 15.0 {
            if let Ok(Some(p::OK)) = p::nowplaying_state(&kb, t.playing, t.pos_s, t.dur_s) {
                self.playing = Some(t.playing);
                self.expect_pos = t.pos_s as f64;
                self.last_state = Some(now);
            }
        }
    }
}


/// A cover for Spotify DJ's voice segments: headphones over a sound wave, Spotify green on a dark gradient.
pub fn dj_art() -> Vec<u8> {
    use image::{Rgb, RgbImage};
    let n = 120i32;
    let mut im = RgbImage::new(n as u32, n as u32);
    for y in 0..n { for x in 0..n {
        let t = (x + y) as f32 / (2 * n) as f32;
        let g = |a: f32, b: f32| (a + (b - a) * t) as u8;
        im.put_pixel(x as u32, y as u32, Rgb([g(30.0, 8.0), g(85.0, 20.0), g(60.0, 30.0)]));
    } }
    let green = Rgb([30u8, 215, 96]);
    let (cx, cy) = (60.0f32, 64.0f32);
    for y in 0..n { for x in 0..n {
        let (dx, dy) = (x as f32 - cx, y as f32 - cy);
        let r = (dx * dx + dy * dy).sqrt();
        let band = dy < 4.0 && (34.0..41.0).contains(&r);                                   // headband
        let cup = |ox: f32| { let (ex, ey) = (x as f32 - (cx + ox), y as f32 - (cy + 12.0)); (ex / 8.0).powi(2) + (ey / 14.0).powi(2) <= 1.0 };
        if band || cup(-36.0) || cup(36.0) { im.put_pixel(x as u32, y as u32, green); }
    } }
    for (i, h) in [8, 18, 28, 18, 24, 12, 6].iter().enumerate() {                            // the sound wave
        let x0 = 33 + i as i32 * 8;
        for y in (cy as i32 + 12 - h / 2)..(cy as i32 + 12 + h / 2) { for x in x0..x0 + 5 { im.put_pixel(x as u32, y as u32, Rgb([240, 255, 245])); } }
    }
    let mut out = Vec::new();
    let _ = image::DynamicImage::ImageRgb8(im).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png);
    out
}

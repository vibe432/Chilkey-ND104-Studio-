//! Every command ND104 sends: stock screen commands, the patched firmware's 0x3B ops,
//! keyboard lighting/settings (VIA + the maker's settings channel) and the picture upload.
use crate::device::{Device, DeviceError, Link, Result};
use crate::frames::{self, ascii_fold, ctrl, scrub_a5, screen_chunks, to565};
use image::{imageops::FilterType, DynamicImage, RgbImage};
use std::time::Duration;

pub const OK: u8 = 0xFE;
pub const BAD: u8 = 0xFD;
pub const UNKNOWN: u8 = 0xFC;
pub const SCREEN_W: u32 = 320;
pub const SCREEN_H: u32 = 172;
const NP_CHUNK: usize = 16;

fn st_ok(st: Option<u8>) -> bool { st == Some(OK) }

// ------------------------------------------------------------------ stock commands
pub fn set_time(kb: &Device, now: chrono::NaiveDateTime) -> Result<()> {
    use chrono::{Datelike, Timelike};
    let weekday = now.weekday().num_days_from_sunday() as u8;
    let y = now.year() as u16;
    kb.send_cmd(0x38, &[0, 1, (y >> 8) as u8, y as u8, now.month() as u8, now.day() as u8,
                        now.hour() as u8, now.minute() as u8, now.second() as u8, weekday], 3)
}

/// Tenths of a degree C, sign in bit 15 (sign-magnitude).
fn temp10(c: f64) -> u16 {
    let v = ((c.abs() * 10.0).round() as u16) & 0x7FFF;
    if c < 0.0 { v | 0x8000 } else { v }
}

pub fn set_weather(kb: &Device, current_c: f64, max_c: f64, min_c: f64, icon: u8) -> Result<()> {
    let (c, h, l) = (temp10(current_c), temp10(max_c), temp10(min_c));
    kb.send_cmd(0xFE, &[0, icon, (c >> 8) as u8, c as u8, (h >> 8) as u8, h as u8, (l >> 8) as u8, l as u8], 2)
}

// ------------------------------------------------------------------ patched firmware (0x3B)
/// Status of a query: page id 0xE0|page while one of ND104's pages is up (0xE0 = a stock page).
pub fn query(kb: &Device, what: u8) -> Result<Option<u8>> { kb.np(&[11, what]) }

/// Who gets the knob, as the screen knows it: (bridge, mode). bridge 1 = the screen-link keyboard firmware answers,
/// 2 = it doesn't (the original), 0 = not known yet; mode 1 = the keyboard passes the knob to the screen,
/// 2 = to the computer (Calc + knob switched it), 0 = not known. Read with the debug peek from the screen's state
/// (nw_t at 0x801F0000; offsets from firmware/nwoff.sh: br_ok 0x6733, kb_knob 0x6744). None = no answer.
/// How many knob / Calc codes the screen has taken in (low byte of nw_t.kq_w, fixed at 0x801F0010). None = no answer.
pub fn knob_count(dev: &Device) -> Option<u8> {
    let nib = |n: u8| dev.np(&[31, 0x80, 0x1F, 0x00, 0x10, n]).ok().flatten().filter(|v| *v < 16);
    Some(nib(0)? | nib(1)? << 4)
}

/// The last key the keyboard reported to the screen: (counter, type << 8 | code), from DIAG[12] at 0x801FFF30 (older
/// firmware has no counter there, and only notes keys on the official pages). None = no answer.
pub fn last_key(dev: &Device) -> Option<(u8, u16)> {
    let nib = |n: u8| dev.np(&[31, 0x80, 0x1F, 0xFF, 0x30, n]).ok().flatten().filter(|v| *v < 16);
    let read = || Some((nib(4)?, nib(0)? as u16 | (nib(1)? as u16) << 4 | (nib(2)? as u16) << 8));
    let mut a = read()?;
    for _ in 0..5 {                                    // four questions, so a key can come in between: until two agree
        let b = read()?;
        if a == b { return Some(a); }
        a = b;
    }
    None
}

pub fn knob_route(dev: &Device) -> Option<(u8, u8)> {
    let nib = |addr: u32| -> Option<u8> {
        let a = addr & !3;
        let n = ((addr & 3) * 2) as u8;
        dev.np(&[31, (a >> 24) as u8, (a >> 16) as u8, (a >> 8) as u8, a as u8, n]).ok().flatten().filter(|v| *v < 16)
    };
    let (b, m) = (nib(0x801F_6733)?, nib(0x801F_6744)?);
    (b <= 2 && m <= 2).then_some((b, m))
}

pub fn current_page(kb: &Device) -> Result<Option<u8>> {
    Ok(query(kb, 0)?.filter(|v| (0xE0..=0xEF).contains(v)))
}

fn send_text(kb: &Device, field: u8, text: &[u8]) -> Result<Option<u8>> {
    let mut data = text.to_vec();
    data.push(0);
    for (i, chunk) in data.chunks(NP_CHUNK).enumerate() {
        let mut p = vec![1, field, (i * NP_CHUNK) as u8];
        p.extend_from_slice(chunk);
        let st = kb.np(&p)?;
        if !st_ok(st) {
            return Ok(st);
        }
    }
    Ok(Some(OK))
}

pub fn nowplaying(kb: &Device, title: &str, artist: &str) -> Result<Option<u8>> {
    for (f, t) in [(0u8, title), (1, artist)] {
        let st = send_text(kb, f, &ascii_fold(t, 63))?;
        if !st_ok(st) {
            return Ok(st);
        }
    }
    kb.np(&[2])
}

pub fn nowplaying_clear(kb: &Device) -> Result<Option<u8>> { kb.np(&[3]) }

pub fn nowplaying_state(kb: &Device, playing: bool, pos_s: u32, dur_s: u32) -> Result<Option<u8>> {
    let (p, d) = (pos_s.min(0xFFFF) as u16, dur_s.min(0xFFFF) as u16);
    kb.np(&[4, playing as u8, (p >> 8) as u8, p as u8, (d >> 8) as u8, d as u8])
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct ForecastDay { pub name: String, pub icon: u8, pub hi: i32, pub lo: i32, pub precip: u8 }

pub fn forecast(kb: &Device, days: &[ForecastDay], location: &str) -> Result<Option<u8>> {
    if !location.is_empty() {
        let st = send_text(kb, 2, &ascii_fold(location, 40))?;
        if !st_ok(st) { return Ok(st); }
        let st = kb.np(&[2])?;
        if !st_ok(st) { return Ok(st); }
    }
    for (i, d) in days.iter().take(7).enumerate() {
        let (hi, lo) = (d.hi as i16 as u16, d.lo as i16 as u16);
        let mut p = vec![5, i as u8, d.icon, (hi >> 8) as u8, hi as u8, (lo >> 8) as u8, lo as u8, d.precip.min(100)];
        p.extend(ascii_fold(&d.name, 5));
        let st = kb.np(&p)?;
        if !st_ok(st) { return Ok(st); }
    }
    kb.np(&[6])
}

pub fn highlight(kb: &Device, sel: u8) -> Result<Option<u8>> { kb.np(&[12, sel]) }

pub fn system_stats(kb: &Device, cpu: u8, ram: u8, temp: i8, used_tenths_gb: u16, total_tenths_gb: u16) -> Result<Option<u8>> {
    kb.np(&[13, cpu, ram, temp as u8, (used_tenths_gb >> 8) as u8, used_tenths_gb as u8,
            (total_tenths_gb >> 8) as u8, total_tenths_gb as u8])
}

/// Now-playing flags: shuffle, knob-in-volume-mode, liked, volume locked; Spotify volume 0..100.
pub fn np_flags(kb: &Device, shuffle: bool, volmode: bool, liked: bool, locked: bool, volume: u8) -> Result<Option<u8>> {
    np_flags_dj(kb, shuffle, volmode, liked, locked, volume, false)
}
/// The same with bit 4: Spotify DJ is playing (the screen shows its button next to the heart).
pub fn np_flags_dj(kb: &Device, shuffle: bool, volmode: bool, liked: bool, locked: bool, volume: u8, dj: bool) -> Result<Option<u8>> {
    let f = shuffle as u8 | (volmode as u8) << 1 | (liked as u8) << 2 | (locked as u8) << 3 | (dj as u8) << 4;
    kb.np(&[14, f, volume.min(100)])
}

/// Pomodoro: 0 start/pause, 1 reset, 2 skip, 3 minutes (focus, short, long), 4 preset name.
pub fn pomodoro(kb: &Device, op: u8, args: &[u8]) -> Result<Option<u8>> {
    let mut p = vec![18, op];
    p.extend_from_slice(args);
    kb.np(&p)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PomodoroStatus { pub phase: u8, pub running: bool, pub done: u8 }

pub fn pomodoro_status(kb: &Device) -> Result<Option<PomodoroStatus>> {
    Ok(query(kb, 3)?.filter(|v| *v < 0x20).map(|v| PomodoroStatus { phase: v & 3, running: v & 4 != 0, done: v >> 3 & 3 }))
}

/// Playlist list on the Now playing page: titles + subtitles for the 3 visible rows, then commit.
pub fn playlist_show(kb: &Device, rows: &[(String, String)], sel: u8, slots: &[u8], show: bool) -> Result<Option<u8>> {
    if show {
        let mut texts: Vec<&str> = rows.iter().map(|r| r.0.as_str()).collect();
        texts.resize(3, "");
        let mut subs: Vec<&str> = rows.iter().map(|r| r.1.as_str()).collect();
        subs.resize(3, "");
        texts.extend(subs);
        for (i, t) in texts.iter().enumerate() {
            let data = ascii_fold(t, 39);
            let chunks: Vec<&[u8]> = if data.is_empty() { vec![&[][..]] } else { data.chunks(15).collect() };
            for (k, c) in chunks.iter().enumerate() {
                let mut p = vec![19, 0, i as u8, (k * 15) as u8];
                p.extend_from_slice(c);
                kb.np(&p)?;
            }
        }
    }
    let mut s = slots.to_vec();
    s.resize(3, 0xFF);
    kb.np(&[19, 1, sel, show as u8, s[0], s[1], s[2]])
}

/// Text pages (op 20): 0 Wi-Fi, 1 Notes, 2 Storage, 3 Pet, 4 Settings. Stages fields, then commits numbers.
pub fn text_page(kb: &Device, page: u8, fields: &[String], nums: &[u8], cache: &mut std::collections::HashMap<(u8, usize), Vec<u8>>, force: bool) -> Result<Option<u8>> {
    for (i, t) in fields.iter().enumerate() {
        let data = ascii_fold(t, 39);
        if !force && cache.get(&(page, i)) == Some(&data) {
            continue;
        }
        let chunks: Vec<&[u8]> = if data.is_empty() { vec![&[][..]] } else { data.chunks(15).collect() };
        let mut ok = true;
        for (k, c) in chunks.iter().enumerate() {
            let mut p = vec![20, page, i as u8, (k * 15) as u8];
            p.extend_from_slice(c);
            if !st_ok(kb.np(&p)?) { ok = false; break; }
        }
        if ok { cache.insert((page, i), data); } else { cache.remove(&(page, i)); }
    }
    let mut p = vec![20, page, 0xFF];
    p.extend(nums.iter().take(8));
    kb.np(&p)
}

/// Block breaker: 0 start, 1 move (signed), 2 quit, 3 launch, 4 state query, 5 score query.
pub fn blocks(kb: &Device, op: u8, arg: Option<i8>) -> Result<Option<u8>> {
    match arg {
        Some(a) => kb.np(&[22, op, a as u8]),
        None => kb.np(&[22, op]),
    }
}

// ------------------------------------------------------------------ pictures over the screen link
fn rgb565_bytes(img: &RgbImage) -> Vec<u8> {
    let mut out = Vec::with_capacity((img.width() * img.height() * 2) as usize);
    for p in img.pixels() {
        out.extend_from_slice(&to565(p[0], p[1], p[2]));
    }
    scrub_a5(&mut out);
    out
}

/// Album art (120x120) on the Now playing page. Needs the USB cable (screen link).
/// Picture uploads going on right now (album art, playlist covers, pet / tank pictures): on a slow link (Bluetooth,
/// the keyboard's relay) the engine asks the screen less often meanwhile, so the picture gets the link.
pub static UPLOADS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
struct Uploading;
impl Uploading { fn new() -> Uploading { UPLOADS.fetch_add(1, std::sync::atomic::Ordering::AcqRel); Uploading } }
impl Drop for Uploading { fn drop(&mut self) { UPLOADS.fetch_sub(1, std::sync::atomic::Ordering::AcqRel); } }

pub fn album_art(scr: &Device, art: Option<&DynamicImage>) -> Result<Option<u8>> {
    let _up = Uploading::new();
    let Some(art) = art else { return scr.np(&[10]) };
    let img = art.resize_to_fill(120, 120, FilterType::Lanczos3).to_rgb8();
    let mut data = rgb565_bytes(&img);
    let st = scr.np(&[7, 120, 120])?;
    if !st_ok(st) { return Ok(st); }
    for f in screen_chunks(&mut data, scr.max_payload() - 4, 3, |off| {
        let b = (off as u32).to_be_bytes();
        vec![8, b[1], b[2], b[3]]
    }) {
        let mut st = scr.np(&f)?;
        for _ in 0..3 { if st_ok(st) { break; } std::thread::sleep(Duration::from_millis(40)); st = scr.np(&f)?; }   // a piece that didn't land: again (same bytes, same place)
        if !st_ok(st) { return Ok(st); }
        std::thread::sleep(Duration::from_millis(4));
    }
    scr.np(&[9])
}

/// A 40x40 playlist cover into one of the screen's 12 cover slots.
pub fn playlist_cover(scr: &Device, slot: u8, img: &DynamicImage) -> Result<bool> {
    let _up = Uploading::new();
    // already 40x40 (our icons, with an exact see-through colour): send as is, resampling would blend the edges
    let rgb = if img.width() == 40 && img.height() == 40 { img.to_rgb8() } else { img.resize_to_fill(40, 40, FilterType::Lanczos3).to_rgb8() };
    let mut data = rgb565_bytes(&rgb);
    for f in screen_chunks(&mut data, scr.max_payload() - 5, 2, |off| {
        let b = (off as u16).to_be_bytes();
        vec![19, 2, slot, b[0], b[1]]
    }) {
        let mut ok = false;
        for _ in 0..20 {                                 // FD while the screen allocates cover memory
            if st_ok(scr.np(&f)?) { ok = true; break; }
            std::thread::sleep(Duration::from_millis(50));
        }
        if !ok { return Ok(false); }                     // each chunk is acknowledged: no extra pause needed
    }
    Ok(st_ok(scr.np(&ctrl(&[19, 3, slot]))?))
}

/// One pet sprite (RGB, drawn on the page's tile colour) into a sprite slot.
/// The biggest k (4, 2) for which `img` is pixel art enlarged k times (every k x k block one colour).
fn pixel_scale(img: &RgbImage) -> u32 {
    'k: for k in [4u32, 2] {
        if img.width() % k != 0 || img.height() % k != 0 { continue; }
        for y in 0..img.height() { for x in 0..img.width() {
            if img.get_pixel(x, y) != img.get_pixel(x - x % k, y - y % k) { continue 'k; }
        } }
        return k;
    }
    1
}

/// Does the screen take small pictures and enlarge them itself (query 0x41)? Asked once.
fn screen_scales(scr: &Device) -> bool {
    static KNOWN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if let Some(v) = KNOWN.get() { return *v; }
    match scr.np(&[11, 0x41]) {
        Ok(Some(1)) => { let _ = KNOWN.set(true); true }
        Ok(Some(0)) | Ok(Some(0xF0..)) => { let _ = KNOWN.set(false); false }   // older firmware: send full size
        Ok(Some(_)) => false,                                    // (some other command's late answer: ask again next time)
        _ => false,                                              // no answer: ask again next time
    }
}

pub fn pet_sprite(scr: &Device, slot: u8, img: &RgbImage) -> Result<bool> {
    // pixel art goes over (and is stored) at its real size; the screen enlarges it for display
    let k = if screen_scales(scr) { pixel_scale(img) } else { 1 };
    let small;
    let img = if k > 1 { small = image::imageops::resize(img, img.width() / k, img.height() / k, FilterType::Nearest); &small } else { img };
    picture_k(scr, slot, img, k)
}

/// Picture pieces in flight at once on the screen's own USB link (see Device::np_window).
pub const PIECE_WINDOW: usize = 8;

/// Upload a picture that the screen shows `k` times bigger (pixel art drawn small).
pub fn picture_k(scr: &Device, slot: u8, img: &RgbImage, k: u32) -> Result<bool> {
    let _up = Uploading::new();
    let (w, h) = (img.width() as u8, img.height() as u8);
    let mut data = rgb565_bytes(img);
    let mut started = false;
    let begin: Vec<u8> = if k > 1 { vec![21, 0, slot, w, h, k as u8] } else { vec![21, 0, slot, w, h] };
    for _ in 0..40 {
        if st_ok(scr.np(&ctrl(&begin))?) { started = true; break; }
        std::thread::sleep(Duration::from_millis(50));
    }
    if !started { return Ok(false); }
    let pieces: Vec<Vec<u8>> = screen_chunks(&mut data, scr.max_payload() - 5, 2, |off| {
        let b = (off as u16).to_be_bytes();
        vec![21, 1, slot, b[0], b[1]]
    });
    if scr.link == crate::device::Link::Screen {
        // the screen's own USB: a few pieces in flight at once; one that got no OK is sent again on its own
        // (a piece says where it goes, so sending it twice is harmless)
        let st = scr.np_window(&pieces, PIECE_WINDOW)?;
        for (f, s) in pieces.iter().zip(st) {
            if !st_ok(s) && !st_ok(scr.np(f)?) { return Ok(false); }
        }
    } else {
        for f in &pieces {
            // a piece that didn't land: again, up to 3 more times (same bytes, same place: harmless)
            let mut st = scr.np(f)?;
            for _ in 0..3 { if st_ok(st) { break; } std::thread::sleep(Duration::from_millis(40)); st = scr.np(f)?; }
            if !st_ok(st) { return Ok(false); }
            // each piece already waits for the screen's reply; the keyboard's forwarding link still needs a breather
            std::thread::sleep(Duration::from_millis(4));
        }
    }
    Ok(st_ok(scr.np(&ctrl(&[21, 2, slot]))?))
}

/// Stock picture/GIF upload to the Image/GIF page (JPEG frames, 4 KB pages of 62-byte chunks).
pub fn upload_frames(frames: &[RgbImage], delays_ms: &[u32], progress: impl FnMut(usize, usize)) -> anyhow::Result<()> {
    let mut jpegs = Vec::new();
    let q = if frames.len() == 1 { 95 } else { 85 };
    for f in frames {
        let mut buf = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, q).encode_image(f)?;
        jpegs.push(buf);
    }
    let refs: Vec<&[u8]> = jpegs.iter().map(|j| j.as_slice()).collect();
    upload_jpegs(&refs, delays_ms, progress)
}

/// The "UB" blob for ready-made 320x172 JPEG frames (delays in ms; one frame = a still picture).
pub fn jpeg_blob(jpegs: &[&[u8]], delays_ms: &[u32]) -> Vec<u8> {
    let delays: Vec<u8> = if jpegs.len() == 1 { vec![1] } else {
        (0..jpegs.len()).map(|i| ((*delays_ms.get(i).unwrap_or(&100) as f32 / 10.0).round() as u32).clamp(1, 255) as u8).collect()
    };
    let n = jpegs.len() as u16;
    let mut blob = vec![0x55, 0x42, (SCREEN_W >> 8) as u8, SCREEN_W as u8, (SCREEN_H >> 8) as u8, SCREEN_H as u8, (n >> 8) as u8, n as u8];
    blob.extend(&delays);
    for j in jpegs { blob.extend((j.len() as u32).to_be_bytes()); }
    for j in jpegs { blob.extend(*j); }
    blob
}

/// Upload ready-made 320x172 JPEG frames (e.g. the stock teddy bear) to the GIF screen.
pub fn upload_jpegs(jpegs: &[&[u8]], delays_ms: &[u32], progress: impl FnMut(usize, usize)) -> anyhow::Result<()> {
    upload_blob(&jpeg_blob(jpegs, delays_ms), progress)
}

/// Send an animation upload (an "UB" blob, maybe with more data after its frames) to the screen's animation flash.
pub fn upload_blob(blob: &[u8], mut progress: impl FnMut(usize, usize)) -> anyhow::Result<()> {
    let pages: Vec<Vec<Vec<u8>>> = blob.chunks(4096).map(|page| {
        page.chunks(62).map(|c| { let mut v = vec![0xBA, c.len() as u8]; v.extend_from_slice(c); v }).collect()
    }).collect();
    let scr = Device::screen()?;
    let _g = crate::device::link_lock().lock();
    let len = blob.len() as u32;
    let b = len.to_be_bytes();
    scr.write(&[0xBA, 6, 0xAA, 0xB0, b[0], b[1], b[2], b[3]])?;
    let (mut idx, mut retries) = (0usize, 0);
    loop {
        let Some(r) = scr.read(Duration::from_secs(5)) else {
            if idx >= pages.len() { return Ok(()); }
            anyhow::bail!("screen stopped answering at page {idx}/{}", pages.len());
        };
        if !(r.len() >= 7 && r[0] == 0xBA && r[2] == 0xA5 && r[3] == 0xB0 && r[5] == 2) { continue; }
        if r[6] == 0xFD {
            retries += 1;
            if retries > 10 { anyhow::bail!("too many resend requests"); }
            idx = idx.saturating_sub(1);
        } else if r[6] != 0xFE { continue; }
        if idx >= pages.len() { return Ok(()); }
        for pkt in &pages[idx] {
            scr.write(pkt)?;
            std::thread::sleep(Duration::from_millis(2));
        }
        idx += 1;
        progress(idx, pages.len());
    }
}

/// Load a picture or GIF, scaled to the screen ("cover" crops to fill, otherwise fits with black bars).
pub fn load_frames(path: &std::path::Path, cover: bool) -> anyhow::Result<(Vec<RgbImage>, Vec<u32>)> {
    use image::AnimationDecoder;
    let fit = |im: DynamicImage| -> RgbImage {
        if cover {
            im.resize_to_fill(SCREEN_W, SCREEN_H, FilterType::Lanczos3).to_rgb8()
        } else {
            let small = im.resize(SCREEN_W, SCREEN_H, FilterType::Lanczos3).to_rgb8();
            let mut bg = RgbImage::new(SCREEN_W, SCREEN_H);
            image::imageops::overlay(&mut bg, &small, ((SCREEN_W - small.width()) / 2) as i64, ((SCREEN_H - small.height()) / 2) as i64);
            bg
        }
    };
    let is_gif = path.extension().map(|e| e.eq_ignore_ascii_case("gif")).unwrap_or(false);
    if is_gif {
        let dec = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(std::fs::File::open(path)?))?;
        let mut frames = Vec::new();
        let mut delays = Vec::new();
        for f in dec.into_frames() {
            let f = f?;
            let (n, d) = f.delay().numer_denom_ms();
            delays.push(if d == 0 { 100 } else { n / d });
            frames.push(fit(DynamicImage::ImageRgba8(f.into_buffer())));
        }
        if !frames.is_empty() { return Ok((frames, delays)); }
    }
    Ok((vec![fit(image::open(path)?)], vec![100]))
}

// ------------------------------------------------------------------ keyboard: lighting + options
pub const VIA_SET: u8 = 0x07;
pub const VIA_GET: u8 = 0x08;
pub const VIA_SAVE: u8 = 0x09;
pub const RGBM: u8 = 3;
pub const BRIGHT: u8 = 1;
pub const EFFECT: u8 = 2;
pub const SPEED: u8 = 3;
pub const COLOR: u8 = 4;

/// Key-light effects (VIA channel 3), in the keyboard's own order: measured one by one in the emulator (Dec 12 2026,
/// examples fxprobe / fxsheet): QMK's current RGB-matrix list (with Flower Blooming at 23; Starlight Dual Sat before
/// Dual Hue) plus the official fixed blue at 50. The official web configurator lists only 44 and is one off from 23 on.
pub const RGB_EFFECTS: [&str; 51] = ["Off", "Solid colour", "Alphas & mods", "Gradient up/down", "Gradient left/right", "Breathing",
    "Band saturation", "Band brightness", "Pinwheel saturation", "Pinwheel brightness", "Spiral saturation", "Spiral brightness",
    "Cycle all", "Cycle left/right", "Cycle up/down", "Rainbow chevron", "Cycle out/in", "Cycle out/in dual", "Cycle pinwheel",
    "Cycle spiral", "Dual beacon", "Rainbow beacon", "Rainbow pinwheels", "Flower blooming", "Raindrops", "Jellybean raindrops",
    "Hue breathing", "Hue pendulum", "Hue wave", "Pixel rain", "Pixel flow", "Pixel fractal", "Typing heatmap", "Digital rain",
    "Reactive simple", "Reactive", "Reactive wide", "Reactive multi wide", "Reactive cross", "Reactive multi cross",
    "Reactive nexus", "Reactive multi nexus", "Splash", "Multi splash", "Solid splash", "Solid multi splash", "Starlight",
    "Starlight dual sat", "Starlight dual hue", "Riverflow", "Fixed blue"];
/// Light bar + side strips (VIA channel 2): QMK's RGB-light list (0-42) plus the official fixed blue at 43.
pub const BAR: u8 = 2;
pub const BAR_EFFECTS: [&str; 44] = ["Off", "Solid colour", "Breathing 1", "Breathing 2", "Breathing 3", "Breathing 4",
    "Rainbow mood 1", "Rainbow mood 2", "Rainbow mood 3", "Rainbow swirl 1", "Rainbow swirl 2", "Rainbow swirl 3",
    "Rainbow swirl 4", "Rainbow swirl 5", "Rainbow swirl 6", "Snake 1", "Snake 2", "Snake 3", "Snake 4", "Snake 5", "Snake 6",
    "Knight 1", "Knight 2", "Knight 3", "Christmas", "Gradient 1", "Gradient 2", "Gradient 3", "Gradient 4", "Gradient 5",
    "Gradient 6", "Gradient 7", "Gradient 8", "Gradient 9", "Gradient 10", "RGB test", "Alternating", "Twinkle 1", "Twinkle 2",
    "Twinkle 3", "Twinkle 4", "Twinkle 5", "Twinkle 6", "Fixed blue"];

pub(crate) fn kb_req(bytes: &[u8]) -> Vec<u8> { let mut v = bytes.to_vec(); v.resize(32, 0); v }

/// Lighting value: brightness/effect/speed -> [v], colour -> [hue, sat].
pub fn rgb_get(kb: &Device, what: u8) -> Result<Option<Vec<u8>>> {
    Ok(kb.via(&kb_req(&[VIA_GET, RGBM, what]), 3)?.map(|r| r[3..5].to_vec()))
}

pub fn rgb_set(kb: &Device, what: u8, vals: &[u8]) -> Result<()> {
    let mut p = vec![VIA_SET, RGBM, what];
    p.extend_from_slice(vals);
    kb.via(&kb_req(&p), 3)?;
    Ok(())
}

/// The underglow (light bar + bottom strips, VIA channel 2): same values as the keys' channel.
pub const BAR_CHANNEL: u8 = 2;
pub fn bar_set(kb: &Device, what: u8, vals: &[u8]) -> Result<()> {
    let mut p = vec![VIA_SET, BAR_CHANNEL, what];
    p.extend_from_slice(vals);
    kb.via(&kb_req(&p), 3)?;
    Ok(())
}
pub fn bar_get(kb: &Device, what: u8) -> Result<Option<Vec<u8>>> {
    Ok(kb.via(&kb_req(&[VIA_GET, BAR_CHANNEL, what]), 3)?.map(|r| r[3..5].to_vec()))
}
/// Everything the underglow is set to, like `lighting_get` for the keys.
pub fn bar_lighting_get(kb: &Device) -> Result<Option<Lighting>> {
    let (Some(b), Some(e), Some(s), Some(c)) = (bar_get(kb, BRIGHT)?, bar_get(kb, EFFECT)?, bar_get(kb, SPEED)?, bar_get(kb, COLOR)?)
        else { return Ok(None) };
    Ok(Some(Lighting { bright: b[0], effect: e[0], speed: s[0], hue: c[0], sat: c[1] }))
}
/// Underglow effects that pick their own colours and ignore the colour setting (measured in the emulator): the rainbows,
/// Christmas, RGB test, Twinkle 4-6 and the fixed blue.
pub fn bar_own_colours(effect: u8) -> bool { matches!(effect, 6..=14 | 24 | 35 | 40..=43) }
pub fn bar_save(kb: &Device) -> Result<()> {
    let _g = crate::device::link_lock().lock();
    kb.write(&kb_req(&[VIA_SAVE, BAR_CHANNEL]))?;
    kb.read(Duration::from_millis(300));
    Ok(())
}

pub fn rgb_save(kb: &Device) -> Result<()> {
    let _g = crate::device::link_lock().lock();
    kb.write(&kb_req(&[VIA_SAVE, RGBM]))?;
    kb.read(Duration::from_millis(300));
    Ok(())
}

#[derive(Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct Lighting { pub bright: u8, pub effect: u8, pub speed: u8, pub hue: u8, pub sat: u8 }

pub fn lighting_get(kb: &Device) -> Result<Option<Lighting>> {
    let (Some(b), Some(e), Some(s), Some(c)) = (rgb_get(kb, BRIGHT)?, rgb_get(kb, EFFECT)?, rgb_get(kb, SPEED)?, rgb_get(kb, COLOR)?)
        else { return Ok(None) };
    Ok(Some(Lighting { bright: b[0], effect: e[0], speed: s[0], hue: c[0], sat: c[1] }))
}

/// Put lighting back exactly (the keyboard rounds brightness on set: nudge until it reads back the same).
pub fn lighting_restore(kb: &Device, l: &Lighting) -> Result<()> {
    rgb_set(kb, COLOR, &[l.hue, l.sat])?;
    rgb_set(kb, SPEED, &[l.speed])?;
    rgb_set(kb, EFFECT, &[l.effect])?;
    for v in [l.bright as i16, l.bright as i16 + 1, l.bright as i16 + 2, l.bright as i16 - 1] {
        if !(0..=255).contains(&v) { continue; }
        rgb_set(kb, BRIGHT, &[v as u8])?;
        if rgb_get(kb, BRIGHT)?.map(|r| r[0]) == Some(l.bright) { break; }
    }
    Ok(())
}

/// Keyboard options (the maker's configurator commands): 0 polling kHz, 11 sleep minutes, 7 deep sleep...
pub fn kb_setting_get(kb: &Device, sub: u8) -> Result<Option<u8>> {
    Ok(kb.via(&kb_req(&[8, 0, 4, sub]), 4)?.map(|r| r[4]))
}

pub fn kb_setting_set(kb: &Device, sub: u8, value: u8) -> Result<()> {
    let _g = crate::device::link_lock().lock();
    kb.write(&kb_req(&[7, 0, 4, sub, value]))?;
    kb.read(Duration::from_millis(300));
    kb.write(&kb_req(&[9, 0]))?;
    kb.read(Duration::from_millis(300));
    Ok(())
}

/// A key code from the keyboard's key map: `req` = 04 layer row column, or 14 layer knob direction. None = no answer.
pub fn keymap_get(kb: &Device, req: &[u8; 4]) -> Result<Option<u16>> {
    Ok(kb.via(&kb_req(req), 4)?.filter(|r| r.len() >= 6).map(|r| (r[4] as u16) << 8 | r[5] as u16))
}

pub fn via_protocol(kb: &Device) -> Result<Option<u16>> {
    Ok(kb.via(&kb_req(&[0x01]), 1)?.map(|r| (r[1] as u16) << 8 | r[2] as u16))
}

/// Blink the whole keyboard in one colour, then put back exactly what was there (never saved).
pub fn keyboard_flash(hue: u8, times: u32, period: Duration) -> anyhow::Result<bool> {
    let kb = Device::keyboard()?;
    let _g = crate::device::link_lock().lock();
    let Some(saved) = lighting_get(&kb)? else { return Ok(false) };
    let res = (|| -> Result<()> {
        rgb_set(&kb, EFFECT, &[1])?;
        rgb_set(&kb, COLOR, &[hue, 255])?;
        for i in 0..times * 2 {
            rgb_set(&kb, BRIGHT, &[if i % 2 == 0 { 255 } else { 0 }])?;
            std::thread::sleep(period);
        }
        Ok(())
    })();
    lighting_restore(&kb, &saved)?;
    res?;
    Ok(true)
}

impl From<DeviceError> for std::io::Error {
    fn from(e: DeviceError) -> Self { std::io::Error::new(std::io::ErrorKind::Other, e.to_string()) }
}

/// Which link a command should take when both are available (pictures need the screen link).
pub fn prefer(_l: Link) {}
pub use frames::ascii_fold as fold;

// ---------------------------------------------------------------- live view (op 25, screen link)
/// One request on the screen link whose answer is a data reply (A5 7B len_hi len_lo data.. chk),
/// possibly spread over several 64-byte reports.
fn cap_exchange(scr: &Device, payload: &[u8]) -> Result<Option<Vec<u8>>> {
    let frame = match crate::frames::screen_frame(payload) { Ok(f) => f, Err(_) => return Ok(None) };
    let _g = crate::device::link_lock().lock();
    for _ in 0..3 {
        scr.drain();
        scr.write(&frame)?;
        let end = std::time::Instant::now() + Duration::from_millis(800);
        while std::time::Instant::now() < end {
            let Some(r) = scr.read(Duration::from_millis(100)) else { continue };
            if r.len() < 4 || r[0] != 0xA5 || r[1] != 0x7B { continue; }
            let len = (r[2] as usize) << 8 | r[3] as usize;
            let mut data = r[4..].to_vec();
            while data.len() < len {
                match scr.read(Duration::from_millis(150)) { Some(more) => data.extend_from_slice(&more), None => break }
            }
            if data.len() >= len { data.truncate(len); return Ok(Some(data)); }
        }
    }
    Ok(None)
}

/// One piece of the picture. The screen's replies can arrive a request late, so keep listening until the reply that
/// starts with this piece's own offset turns up; anything else is a straggler and is skipped.
fn cap_tagged(scr: &Device, tag: [u8; 3]) -> Result<Option<Vec<u8>>> {
    let frame = match crate::frames::screen_frame(&[25, 6, tag[0], tag[1], tag[2]]) { Ok(f) => f, Err(_) => return Ok(None) };
    for _ in 0..4 {
        let _g = crate::device::link_lock().lock();      // per try, so others aren't held up behind a slow piece
        scr.write(&frame)?;
        let end = std::time::Instant::now() + Duration::from_millis(600);
        while std::time::Instant::now() < end {
            let Some(r) = scr.read(Duration::from_millis(100)) else { continue };
            if r.len() < 7 || r[0] != 0xA5 || r[1] != 0x7B { continue; }
            let len = (r[2] as usize) << 8 | r[3] as usize;
            if r.len() >= 4 + len && r[4..7] == tag { return Ok(Some(r[4..4 + len].to_vec())); }
        }
    }
    Ok(None)
}

/// Grab what the screen shows right now (320x172). Needs firmware with the live view (op 25).
pub fn capture(scr: &Device) -> anyhow::Result<image::RgbImage> {
    // one screenshot at a time across programs: a new one restarts the screen's capture and wipes the other
    let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(crate::paths::config_dir().join("capture.lock"))?;
    let t = std::time::Instant::now();
    loop {
        match lock.try_lock() {
            Ok(()) => break,
            Err(_) if t.elapsed() < Duration::from_secs(5) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => anyhow::bail!("another program is taking a screenshot right now"),
        }
    }
    let r = capture_inner(scr);
    let _ = lock.unlock();
    r
}

fn capture_inner(scr: &Device) -> anyhow::Result<image::RgbImage> {
    let mut st = None;
    for _ in 0..3 { st = scr.np(&ctrl(&[25, 0]))?; if matches!(st, Some(OK) | Some(0xFB) | Some(0xFA)) { break; } }   // the reply can come late
    match st {
        Some(OK) => {}
        Some(0xFB) => anyhow::bail!("this screen's display works differently: no live view"),
        Some(0xFA) => anyhow::bail!("the screen is short on memory right now, try again in a moment"),
        _ => anyhow::bail!("the keyboard needs the latest firmware for the live view (Screens → Apply)"),
    }
    let t0 = std::time::Instant::now();
    loop {
        if scr.np(&ctrl(&[25, 1]))? == Some(1) { break; }
        if t0.elapsed() > Duration::from_millis(1500) { anyhow::bail!("the screen didn't hand over a picture"); }
        std::thread::sleep(Duration::from_millis(15));
    }
    let info = cap_exchange(scr, &[25, 2])?.filter(|d| d.len() >= 8).ok_or_else(|| anyhow::anyhow!("no picture info"))?;
    let len = info[0] as usize | (info[1] as usize) << 8 | (info[2] as usize) << 16;
    let (w, h) = (info[4] as usize | (info[5] as usize) << 8, info[6] as usize);
    if len == 0 || w == 0 || h == 0 || w > 320 || h > 172 { anyhow::bail!("empty picture"); }
    let mut data: Vec<u8> = Vec::with_capacity(len);
    if info[3] == 1 {                               // newest firmware: each piece repeats its offset, so a late reply can't be mistaken
        while data.len() < len {
            let off = data.len();
            let tag = [(off >> 14 & 127) as u8, (off >> 7 & 127) as u8, (off & 127) as u8];
            let pc = cap_tagged(scr, tag)?.filter(|pc| pc.len() > 3).ok_or_else(|| anyhow::anyhow!("lost the picture halfway (the screen is very busy, try again)"))?;
            data.extend_from_slice(&pc[3..]);
            std::thread::sleep(Duration::from_millis(3));    // let the engine have the link between pieces
        }
    }
    let mut seven = true;                           // newer firmware: offsets in 7-bit pieces (never 0xA5)
    while data.len() < len {
        let mut off = data.len();
        let mut piece = None;
        if seven {
            piece = cap_exchange(scr, &[25, 5, (off >> 14 & 127) as u8, (off >> 7 & 127) as u8, (off & 127) as u8])?;
            if piece.is_none() && off == 0 { seven = false; }
        }
        if !seven {
            // a frame may not contain 0xA5 after its first byte: step back until the request encodes
            for _ in 0..4 {
                let req = [25u8, 3, (off >> 16) as u8, (off >> 8) as u8, off as u8];
                if crate::frames::screen_frame(&req).is_ok() { piece = cap_exchange(scr, &req)?; break; }
                off = off.saturating_sub(1);
            }
        }
        let piece = piece.ok_or_else(|| anyhow::anyhow!("lost the picture halfway"))?;
        if piece.is_empty() { anyhow::bail!("lost the picture halfway"); }
        let skip = data.len() - off;
        if piece.len() <= skip { anyhow::bail!("lost the picture halfway"); }
        data.extend_from_slice(&piece[skip..]);
    }
    data.truncate(len);
    // run-length decode
    let mut px: Vec<u16> = Vec::with_capacity(w * h);
    let mut i = 0;
    while i < data.len() && px.len() < w * h {
        let t = data[i]; i += 1;
        if t < 0x80 {
            if i + 2 > data.len() { break; }
            let v = data[i] as u16 | (data[i + 1] as u16) << 8; i += 2;
            px.extend(std::iter::repeat(v).take(t as usize + 1));
        } else {
            for _ in 0..(t - 0x7F) {
                if i + 2 > data.len() { break; }
                px.push(data[i] as u16 | (data[i + 1] as u16) << 8); i += 2;
            }
        }
    }
    px.resize(w * h, 0);
    // frames are little-endian RGB565 (checked on the keyboard: background 0x1082 = #121212, green 0x1EAC = #1ED760)
    let rgb = |v: u16| [((v >> 11) & 31) as i32 * 255 / 31, ((v >> 5) & 63) as i32 * 255 / 63, (v & 31) as i32 * 255 / 31];
    let swap = false;
    let mut img = image::RgbImage::new(w as u32, h as u32);
    for (k, v) in px.iter().enumerate() {
        let c = rgb(if swap { v.swap_bytes() } else { *v });
        img.put_pixel((k % w) as u32, (k / w) as u32, image::Rgb([c[0] as u8, c[1] as u8, c[2] as u8]));
    }
    if w < 320 { img = image::imageops::resize(&img, 320, 172, image::imageops::FilterType::Nearest); }
    Ok(img)
}

/// Let the screen free the live view's memory now.
pub fn capture_done(scr: &Device) { let _ = scr.np(&[25, 4, 0]); }   // [25,4] alone would checksum to 0xA5

// ---------------------------------------------------------------- fish tank (op 26, screen link)
/// Fish: (picture slot, speed 0-6, depth band 0-3), at most 12.
pub fn tank_fish(scr: &Device, fish: &[(u8, u8, u8)]) -> Result<Option<u8>> {
    let mut p = vec![26u8, 1, fish.len().min(12) as u8];
    for f in fish.iter().take(12) { p.extend_from_slice(&[f.0, f.1, f.2]); }
    scr.np(&ctrl(&p))
}
pub fn tank_food(scr: &Device, n: u8) -> Result<Option<u8>> { scr.np(&ctrl(&[26, 2, n])) }
/// Finds on the sand (op 3) or decorations (op 4): (picture slot, x in half-pixels), at most 8.
pub fn tank_things(scr: &Device, decor: bool, things: &[(u8, u8)]) -> Result<Option<u8>> {
    let mut p = vec![26u8, if decor { 4 } else { 3 }, things.len().min(8) as u8];
    for t in things.iter().take(8) { p.extend_from_slice(&[t.0, t.1.min(160)]); }
    scr.np(&ctrl(&p))
}
pub fn tank_bubbler(scr: &Device, x_half: u8) -> Result<Option<u8>> { scr.np(&ctrl(&[26, 5, x_half.min(160)])) }


/// Put the screen into update mode, the same as Fn + F13: the stock firmware's own command 0x34 03.
/// Works whatever patch is installed, as long as the screen is running. True if the screen accepted it.
pub fn enter_update_mode(scr: &Device) -> bool {
    let body = [0x34u8, 0x00, 0x02, 0x00, 0x03];
    let sum: u32 = body.iter().map(|&b| b as u32).sum();
    let mut frame = [0u8; 64];
    frame[0] = 0xA5;
    frame[1..6].copy_from_slice(&body);
    frame[6] = ((sum ^ 0xFF) & 0xFF) as u8;
    let _g = crate::device::link_lock().lock();
    scr.drain();
    if scr.write(&frame).is_err() { return false; }
    scr.read_until(Duration::from_millis(1000), |r| r.len() >= 5 && r[0] == 0xA5 && r[1] == 0x34).is_some_and(|r| r[4] == 0xFE)
}

/// The dice screen's typed lists (the screen runs the dice itself): 0 = picker choices, 1 = bottle players (up to 8 each,
/// 15 letters). The screen keeps them in its own flash, the same lists you can type on the keyboard.
pub fn dice_list(kb: &Device, list: u8, names: &[String]) -> Result<bool> {
    let names: Vec<Vec<u8>> = names.iter().take(8).map(|n| crate::frames::ascii_fold(n, 15).into_iter().filter(|b| *b != 0).take(15).collect()).collect();
    for (i, n) in names.iter().enumerate() {
        let mut p = vec![51, list & 1, i as u8];
        p.extend_from_slice(n);
        if p.len() < 4 { p.push(b' '); }
        if kb.np(&p)? != Some(0xFE) { return Ok(false); }
    }
    Ok(kb.np(&[51, list & 1, 0xFF, names.len() as u8])? == Some(0xFE))
}

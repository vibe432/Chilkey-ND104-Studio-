//! Weather radar for the keyboard: RainViewer's radar (the last ~2 hours, every 10 minutes) over Esri's dark grey
//! map, drawn as a scene. You can move around and zoom: turn = move up/down (left/right after a click), hold the
//! knob down and turn = zoom, the third click = step through time, a long press = back home.
//! Only the approximate town position from Studio is used (never an address). Map tiles are cached for a month,
//! radar tiles until they are older than the 2-hour window.
use image::{Rgb, RgbImage, RgbaImage};
use nd104_core::scene::{mix, Scene, CENTER, F12, LEFT, RIGHT};
use std::collections::HashMap;
use std::f64::consts::PI;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const ZMIN: u8 = 3;            // most of a continent
pub const ZMAX: u8 = 10;           // about 40 km across
pub const ZHOME: u8 = 7;           // about 300 km across
const RZ: u8 = 7;                  // RainViewer's closest zoom: nearer views enlarge it
const W: i32 = 320;
const H: i32 = 172;
pub const CELL: i32 = 4;           // rain is drawn in 4x4 blocks
const GW: usize = (W / CELL) as usize;
const GH: usize = (H / CELL) as usize;
const UA: &str = "ND104-Studio/1.0 (keyboard screen radar)";
const AW: i64 = 3 * W as i64;      // rain is kept for 3x3 screens around you, so moving shows it at once
const AH: i64 = 3 * H as i64;
const AGW: usize = AW as usize / CELL as usize;
const AGH: usize = AH as usize / CELL as usize;

/// Where the screen looks: zoom and centre (Web Mercator, 0..1 across the world).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct View { pub z: u8, pub u: f64, pub v: f64 }

impl View {
    pub fn at(lat: f64, lon: f64, z: u8) -> View {
        let lr = lat.clamp(-84.0, 84.0).to_radians();
        View { z, u: ((lon + 180.0) / 360.0).rem_euclid(1.0), v: (1.0 - (lr.tan() + 1.0 / lr.cos()).ln() / PI) / 2.0 }
    }
    fn size(z: u8) -> f64 { 256.0 * (1u64 << z) as f64 }
    /// The world pixel (at this zoom) of the screen's top-left corner.
    pub fn origin(&self) -> (i64, i64) {
        let n = Self::size(self.z);
        ((self.u * n).round() as i64 - W as i64 / 2, (self.v * n).round() as i64 - H as i64 / 2)
    }
    /// Move by screen pixels (east-west wraps around the world, north-south stops at the edge).
    pub fn pan(&mut self, dx: i32, dy: i32) {
        let n = Self::size(self.z);
        self.u = (self.u + dx as f64 / n).rem_euclid(1.0);
        let half = (H as f64 / 2.0 / n).min(0.5);
        self.v = (self.v + dy as f64 / n).clamp(half, 1.0 - half);
    }
    pub fn zoom(&mut self, d: i32) {
        self.z = (self.z as i32 + d).clamp(ZMIN as i32, ZMAX as i32) as u8;
        self.pan(0, 0);
    }
    /// Where another view's centre is on this screen.
    pub fn screen(&self, p: View) -> (i32, i32) {
        let n = Self::size(self.z);
        let mut du = p.u - self.u;
        if du > 0.5 { du -= 1.0 } else if du < -0.5 { du += 1.0 }
        ((W as f64 / 2.0 + du * n).round() as i32, (H as f64 / 2.0 + (p.v - self.v) * n).round() as i32)
    }
    /// The map of `old` drawn for this view: how far it is shifted, if it still lines up (same zoom).
    pub fn offset_of(&self, old: View) -> Option<(i32, i32)> {
        if old.z != self.z { return None; }
        let (a, b) = (self.origin(), old.origin());
        let n = Self::size(self.z) as i64;
        let mut dx = b.0 - a.0;
        if dx > n / 2 { dx -= n } else if dx < -n / 2 { dx += n }
        Some((dx as i32, (b.1 - a.1) as i32))
    }
    pub fn lat(&self) -> f64 { (PI * (1.0 - 2.0 * self.v)).sinh().atan().to_degrees() }
    /// Kilometres per screen pixel here.
    pub fn km_per_px(&self) -> f64 { 40075.0 * self.lat().to_radians().cos() / Self::size(self.z) }
}

/// One radar picture: rain levels per 4x4 block over the whole rain area (AGW x AGH blocks).
/// 0 none, 1-5 rain light .. extreme, 6-7 snow light / heavy, 8 mixed.
pub struct Frame { pub time: i64, pub grid: Vec<u8> }

/// What the screen can show: rain for an area around you, and the map picture for one view.
#[derive(Default)]
pub struct Radar {
    pub area: Option<(u8, i64, i64)>,  // zoom and world pixel of the rain area's top-left corner
    pub home: Option<View>,
    pub place: String,
    pub frames: Vec<Frame>,            // oldest first
    pub total: usize,                  // frames there will be once all are in
    pub map: Option<RgbImage>,         // map_w x map_h, shown 320x172
    pub map_view: Option<View>,        // the view that map is for
    pub style: String,                 // and its style
    pub fetched: Option<Instant>,      // when the list of radar frames was read
    pub error: String,
}

impl Radar {
    /// Where a view sits in the rain area (in blocks), if the area covers all of it.
    pub fn cover(&self, v: View) -> Option<(usize, usize)> {
        let (z, ax, ay) = self.area?;
        if z != v.z { return None; }
        let (x0, y0) = v.origin();
        let n = 256i64 << z;
        let dx = (x0 - ax).rem_euclid(n);
        let dy = y0 - ay;
        if dx + W as i64 > AW || dy < 0 || dy + H as i64 > AH { return None; }
        Some(((dx / CELL as i64) as usize, (dy / CELL as i64) as usize))
    }
    /// One frame's rain for the screen (GW x GH blocks).
    pub fn grid_for(&self, f: &Frame, at: (usize, usize)) -> Vec<u8> {
        let mut g = vec![0u8; GW * GH];
        for y in 0..GH { for x in 0..GW { g[y * GW + x] = f.grid[(at.1 + y).min(AGH - 1) * AGW + (at.0 + x).min(AGW - 1)]; } }
        g
    }
}

fn cache(name: &str) -> PathBuf {
    let d = nd104_core::paths::config_dir().join("cache").join("radar");
    let _ = std::fs::create_dir_all(&d);
    d.join(name)
}

fn get(url: &str) -> Option<Vec<u8>> {
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();   // one connection pool: no new TLS per tile
    let agent = AGENT.get_or_init(|| ureq::AgentBuilder::new().timeout(Duration::from_secs(10)).user_agent(UA).build());
    let r = agent.get(url).call().ok()?;
    let mut b = Vec::new();
    std::io::Read::read_to_end(&mut r.into_reader(), &mut b).ok()?;
    Some(b)
}

/// A tile, from the disk cache or the web (and then cached).
fn tile(url: &str, key: &str) -> Option<RgbaImage> {
    let path = cache(key);
    let bytes = std::fs::read(&path).ok().or_else(|| { let b = get(url)?; let _ = std::fs::write(&path, &b); Some(b) })?;
    image::load_from_memory(&bytes).ok().map(|i| i.to_rgba8())
}

/// Paint a w x h window at zoom z whose top-left is world pixel (x0, y0) from 256-px tiles (wrapping east-west).
fn window(z: u8, x0: i64, y0: i64, w: u32, h: u32, mut fetch: impl FnMut(i64, i64) -> Option<RgbaImage>) -> Option<RgbaImage> {
    let n = 1i64 << z;
    let mut out = RgbaImage::new(w, h);
    let mut any = false;
    for ty in y0.div_euclid(256).max(0)..=((y0 + h as i64 - 1).div_euclid(256)).min(n - 1) {
        for txw in (x0.div_euclid(256))..=((x0 + w as i64 - 1).div_euclid(256)) {
            let Some(t) = fetch(txw.rem_euclid(n), ty) else { continue };
            if t.width() != 256 || t.height() != 256 { continue; }
            any = true;
            let (ox, oy) = (txw * 256 - x0, ty * 256 - y0);
            image::imageops::overlay(&mut out, &t, ox, oy);
        }
    }
    any.then_some(out)
}

/// Map styles (Studio: Weather → Radar map). None have names baked in: the screen writes those itself, sharp.
/// (tile URL with {z} {y} {x}, closest zoom the source has, cache key)
fn style(name: &str) -> (&'static str, u8, &'static str) {
    match name {
        "satellite" => ("https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{z}/{y}/{x}", 18, "sat"),
        "bluemarble" => ("https://gibs.earthdata.nasa.gov/wmts/epsg3857/best/BlueMarble_ShadedRelief_Bathymetry/default/2004-08-01/GoogleMapsCompatible_Level8/{z}/{y}/{x}.jpeg", 8, "bm"),
        "dark" => ("https://server.arcgisonline.com/ArcGIS/rest/services/Canvas/World_Dark_Gray_Base/MapServer/tile/{z}/{y}/{x}", 16, "esri-b"),
        _ => ("https://gibs.earthdata.nasa.gov/wmts/epsg3857/best/VIIRS_Black_Marble/default/2016-01-01/GoogleMapsCompatible_Level8/{z}/{y}/{x}.png", 8, "night"),
    }
}

/// The map picture for a view, `mw` x `mh` (shown 320x172): drawn at the zoom where one map pixel is one picture
/// pixel, so it stays crisp; past the source's closest zoom it's enlarged smoothly.
pub fn map(view: View, mw: u32, mh: u32, style_name: &str) -> Option<RgbImage> {
    let (url, maxz, key) = style(style_name);
    let k = (W as u32 / mw).max(1);                       // 2: shown twice as big, 4: four times
    let shift = k.trailing_zeros() as u8;
    let z = view.z.saturating_sub(shift).max(1);
    let tz = z.min(maxz);
    let d = (z - tz) as u32;                              // enlarge the source 2^d times
    let (x0, y0) = view.origin();
    let (mx, my) = (x0 >> shift, y0 >> shift);
    let (sx, sy) = (mx >> d, my >> d);
    let (sw, sh) = ((mw >> d) + 2, (mh >> d) + 2);
    let src = window(tz, sx, sy, sw, sh, |tx, ty| {
        let u = url.replace("{z}", &tz.to_string()).replace("{y}", &ty.to_string()).replace("{x}", &tx.to_string());
        tile(&u, &format!("{key}-{tz}-{tx}-{ty}"))
    })?;
    let m = if d == 0 { src } else {
        let big = image::imageops::resize(&src, sw << d, sh << d, image::imageops::FilterType::Triangle);
        image::imageops::crop_imm(&big, (mx - (sx << d)) as u32, (my - (sy << d)) as u32, mw, mh).to_image()
    };
    let mut out = RgbImage::new(mw, mh);
    for (x, y, p) in m.enumerate_pixels() {
        if x >= mw || y >= mh { continue; }
        let px = match style_name {
            "dark" => { let c = |v: u8| (((v as f32 - 48.0) * 2.1 + 66.0).clamp(0.0, 255.0)) as u8; [c(p[0]), c(p[1]), (c(p[2]) as u32 + 4).min(255) as u8] }
            "satellite" | "bluemarble" => [(p[0] as f32 * 0.62) as u8, (p[1] as f32 * 0.62) as u8, (p[2] as f32 * 0.66) as u8],   // dimmed: rain must stand out
            _ => [p[0], p[1], p[2]],
        };
        out.put_pixel(x, y, Rgb(px));
    }
    Some(out)
}

/// Towns to name on the screen: GeoNames' list (biggest first), as screen positions with no two names overlapping.
fn cities() -> &'static Vec<(String, View)> {
    static C: std::sync::OnceLock<Vec<(String, View)>> = std::sync::OnceLock::new();
    C.get_or_init(|| include_str!("../data/cities.tsv").lines().filter(|l| !l.starts_with('#')).filter_map(|l| {
        let mut f = l.split('\t');
        let name = f.next()?.to_string();
        let (lat, lon): (f64, f64) = (f.next()?.parse().ok()?, f.next()?.parse().ok()?);
        Some((name, View::at(lat, lon, 0)))
    }).collect())
}

/// Up to `max` town names that fit this view: (dot x, dot y, name). Kept clear of the bars and of each other.
pub fn names(view: View, max: usize) -> Vec<(i32, i32, String)> {
    static LAST: parking_lot::Mutex<Option<(View, usize, Vec<(i32, i32, String)>)>> = parking_lot::Mutex::new(None);
    if let Some((v, m, n)) = LAST.lock().as_ref() { if *v == view && *m == max { return n.clone(); } }
    let mut boxes: Vec<(i32, i32, i32, i32)> = vec![(0, 0, 76, 36)];   // the scale
    let mut out = Vec::new();
    for (name, at) in cities() {
        if out.len() >= max { break; }
        let (x, y) = view.screen(View { z: view.z, ..*at });
        let w = name.len() as i32 * 7 + 4;
        if x < 4 || x > W - 4 || y < 26 || y > 128 { continue; }
        // the name to the right of its dot, or to the left near the right edge
        let lx = if x + 6 + w <= W - 4 { x + 6 } else { x - 6 - w };
        if lx < 4 { continue; }
        let b = (lx - 3, y - 9, w + 6, 18);
        if boxes.iter().any(|o| b.0 < o.0 + o.2 && o.0 < b.0 + b.2 && b.1 < o.1 + o.3 && o.1 < b.1 + b.3) { continue; }
        boxes.push(b);
        boxes.push((x - 4, y - 4, 8, 8));
        out.push((x, y, name.clone()));
    }
    *LAST.lock() = Some((view, max, out.clone()));
    out
}

/// The list of radar frames: (host, [(time, path)]).
pub fn frame_list() -> Option<(String, Vec<(i64, String)>)> {
    let idx = get("https://api.rainviewer.com/public/weather-maps.json").and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())?;
    let host = idx["host"].as_str().unwrap_or("https://tilecache.rainviewer.com").to_string();
    let mut list: Vec<(i64, String)> = Vec::new();
    for part in ["past", "nowcast"] {
        for f in idx["radar"][part].as_array().cloned().unwrap_or_default() {
            if let (Some(t), Some(p)) = (f["time"].as_i64(), f["path"].as_str()) { list.push((t, p.to_string())); }
        }
    }
    list.sort();
    Some((host, list))
}

/// Rain levels per 4x4 block for one radar frame over an area (zoom z, top-left world pixel ax, ay, AW x AH pixels).
/// RainViewer serves zoom 7 at most: nearer views enlarge it.
pub fn frame_grid(host: &str, path: &str, z: u8, ax: i64, ay: i64, colours: &mut HashMap<u32, u8>) -> Option<Vec<u8>> {
    let rz = z.min(RZ);
    let k = 1i64 << (z - rz);                                        // screen pixels per radar pixel
    let (rx0, ry0) = (ax.div_euclid(k), ay.div_euclid(k));
    let (rw, rh) = (((ax + AW - 1).div_euclid(k) - rx0 + 1) as u32, ((ay + AH - 1).div_euclid(k) - ry0 + 1) as u32);
    let key = path.trim_start_matches('/').replace('/', "-");
    // colour 2 (Universal Blue, the only one RainViewer still serves), no smoothing, snow shown
    let img = window(rz, rx0, ry0, rw, rh, |tx, ty| tile(&format!("{host}{path}/256/{rz}/{tx}/{ty}/2/0_1.png"), &format!("{key}-{rz}-{tx}-{ty}.png")))?;
    let mut grid = vec![0u8; AGW * AGH];
    for gy in 0..AGH { for gx in 0..AGW {
        let mut best = 0u8;
        for py in 0..CELL as i64 { for px in 0..CELL as i64 {
            let (sx, sy) = (ax + gx as i64 * CELL as i64 + px, ay + gy as i64 * CELL as i64 + py);
            let (ix, iy) = (sx.div_euclid(k) - rx0, sy.div_euclid(k) - ry0);
            if ix < 0 || iy < 0 || ix >= rw as i64 || iy >= rh as i64 { continue; }
            let p = img.get_pixel(ix as u32, iy as u32);
            let rgba = u32::from_be_bytes([p[0], p[1], p[2], p[3]]);
            let lv = *colours.entry(rgba).or_insert_with(|| classify(rgba));
            if rank(lv) > rank(best) { best = lv; }
        } }
        grid[gy * AGW + gx] = best;
    } }
    Some(grid)
}

/// RainViewer "Universal Blue" colours (RGBA) and the radar strength they stand for: (colour, dBZ, snow).
const UB: [(u32, i8, bool); 123] = [
    (0xCEC08796, 10, false), (0xD2C48BA0, 11, false), (0xD6C88FAA, 12, false), (0xDACC93B4, 13, false),
    (0xDED097BE, 14, false), (0x88DDEEFF, 15, false), (0x6CD1EBFF, 16, false), (0x51C5E8FF, 17, false),
    (0x36BAE5FF, 18, false), (0x1BAEE2FF, 19, false), (0x00A3E0FF, 20, false), (0x009AD5FF, 21, false),
    (0x0091CAFF, 22, false), (0x0088BFFF, 23, false), (0x007FB4FF, 24, false), (0x0077AAFF, 25, false),
    (0x0070A3FF, 26, false), (0x00699CFF, 27, false), (0x006295FF, 28, false), (0x005B8EFF, 29, false),
    (0x005588FF, 30, false), (0x005180FF, 31, false), (0x004E78FF, 32, false), (0x004A70FF, 33, false),
    (0x004768FF, 34, false), (0xFFEE00FF, 35, false), (0xFFE000FF, 36, false), (0xFFD200FF, 37, false),
    (0xFFC500FF, 38, false), (0xFFB700FF, 39, false), (0xFFAA00FF, 40, false), (0xFF9F00FF, 41, false),
    (0xFF9500FF, 42, false), (0xFF8B00FF, 43, false), (0xFF8100FF, 44, false), (0xFF4400FF, 45, false),
    (0xF23600FF, 46, false), (0xE62800FF, 47, false), (0xD91B00FF, 48, false), (0xCD0D00FF, 49, false),
    (0xC10000FF, 50, false), (0xA80000FF, 51, false), (0x8F0000FF, 52, false), (0x760000FF, 53, false),
    (0x5D0000FF, 54, false), (0xFFAAFFFF, 55, false), (0xFF9FFFFF, 56, false), (0xFF95FFFF, 57, false),
    (0xFF8BFFFF, 58, false), (0xFF81FFFF, 59, false), (0xFF77FFFF, 60, false), (0xFF6CFFFF, 61, false),
    (0xFF62FFFF, 62, false), (0xFF58FFFF, 63, false), (0xFF4EFFFF, 64, false), (0xFFFFFFFF, 65, false),
    (0x00FF00FF, 75, false), (0xBFFFFFFF, 10, true), (0xB8F8FFFF, 11, true), (0xB2F2FFFF, 12, true),
    (0xABEBFFFF, 13, true), (0xA5E5FFFF, 14, true), (0x9FDFFFFF, 15, true), (0x98D8FFFF, 16, true),
    (0x92D2FFFF, 17, true), (0x8BCBFFFF, 18, true), (0x85C5FFFF, 19, true), (0x7FBFFFFF, 20, true),
    (0x78B8FFFF, 21, true), (0x72B2FFFF, 22, true), (0x6BABFFFF, 23, true), (0x65A5FFFF, 24, true),
    (0x5F9FFFFF, 25, true), (0x5B9BFFFF, 26, true), (0x5898FFFF, 27, true), (0x5595FFFF, 28, true),
    (0x5292FFFF, 29, true), (0x4F8FFFFF, 30, true), (0x4B8BFFFF, 31, true), (0x4888FFFF, 32, true),
    (0x4585FFFF, 33, true), (0x4282FFFF, 34, true), (0x3F7FFFFF, 35, true), (0x3B7BFFFF, 36, true),
    (0x3878FFFF, 37, true), (0x3575FFFF, 38, true), (0x3272FFFF, 39, true), (0x2F6FFFFF, 40, true),
    (0x2B6BFFFF, 41, true), (0x2868FFFF, 42, true), (0x2565FFFF, 43, true), (0x2262FFFF, 44, true),
    (0x1F5FFFFF, 45, true), (0x1B5BFFFF, 46, true), (0x1858FFFF, 47, true), (0x1555FFFF, 48, true),
    (0x1252FFFF, 49, true), (0x0F4FFFFF, 50, true), (0x0C4BFFFF, 51, true), (0x0948FFFF, 52, true),
    (0x0645FFFF, 53, true), (0x0242FFFF, 54, true), (0x003FFFFF, 55, true), (0x003BFFFF, 56, true),
    (0x0038FFFF, 57, true), (0x0035FFFF, 58, true), (0x0032FFFF, 59, true), (0x002FFFFF, 60, true),
    (0x002BFFFF, 61, true), (0x0028FFFF, 62, true), (0x0025FFFF, 63, true), (0x0022FFFF, 64, true),
    (0x001FFFFF, 65, true), (0x001BFFFF, 66, true), (0x0018FFFF, 67, true), (0x0015FFFF, 68, true),
    (0x0012FFFF, 69, true), (0x000FFFFF, 70, true), (0x000CFFFF, 71, true), (0x0009FFFF, 72, true),
    (0x0006FFFF, 73, true), (0x0002FFFF, 74, true), (0x0000FFFF, 75, true),
];

/// A RainViewer colour as a level: 0 nothing, 1-5 rain (light .. extreme), 6-7 snow (light, heavy), 8 mixed (sleet).
fn classify(rgba: u32) -> u8 {
    let [r, g, b, a] = rgba.to_be_bytes().map(|c| c as i32);
    if a < 0x80 { return 0; }
    if r >= 240 && b > g && (90..235).contains(&b) { return 8; }              // pink: rain and snow mixed (not in their table)
    let mut best = (i32::MAX, 0i8, false);
    for &(c, dbz, snow) in UB.iter() {
        let [cr, cg, cb, ca] = c.to_be_bytes().map(|c| c as i32);
        let d = (r - cr).pow(2) + (g - cg).pow(2) + (b - cb).pow(2) + (a - ca).pow(2) / 2;
        if d < best.0 { best = (d, dbz, snow); }
    }
    let (_, dbz, snow) = best;
    if dbz < 13 { 0 }                                                     // drizzle and ground clutter
    else if snow { if dbz < 25 { 6 } else { 7 } }
    else if dbz < 25 { 1 } else if dbz < 35 { 2 } else if dbz < 45 { 3 } else if dbz < 55 { 4 } else { 5 }
}

/// Old radar tiles (3 hours) and map tiles not used for a month are deleted.
pub fn prune_cache() {
    let Ok(rd) = std::fs::read_dir(cache("")) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let keep = if name.starts_with("esri-") { 30 * 86400 } else { 3 * 3600 };
        let age = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        if age.is_some_and(|a| a > Duration::from_secs(keep)) { let _ = std::fs::remove_file(e.path()); }
    }
}

// ------------------------------------------------------------ the background fetcher
/// What the engine asks for: this view (with your home and town name), maps of this size and style.
#[derive(Clone, PartialEq)]
pub struct Want { pub view: View, pub home: Option<View>, pub place: String, pub map_w: u32, pub map_h: u32, pub style: String }

/// Keeps `out` ready for the wanted view, one job at a time, most useful first: the newest rain frame for an area of
/// 3x3 screens around you, then the map picture, then the older frames (four at a time). Moving inside the area
/// needs only a new map; leaving it starts a new area. The frame list is re-read every 5 minutes.
pub fn start(want: Arc<parking_lot::Mutex<Option<Want>>>, out: Arc<parking_lot::Mutex<Option<Radar>>>, wake: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        let mut list: Option<(Instant, String, Vec<(i64, String)>)> = None;
        let mut list_fail: Option<Instant> = None;
        let mut colours: HashMap<u32, u8> = HashMap::new();
        let mut pruned = Instant::now() - Duration::from_secs(3600);
        let mut idle = false;
        loop {
            std::thread::sleep(Duration::from_millis(if idle { 300 } else { 60 }));
            let Some(w) = want.lock().clone() else { continue };
            // the frame list
            let stale = list.as_ref().is_none_or(|l| l.0.elapsed() > Duration::from_secs(300));
            if stale && list_fail.is_none_or(|t| t.elapsed() > Duration::from_secs(60)) {
                match frame_list() {
                    Some((h, l)) => { list = Some((Instant::now(), h, l)); list_fail = None; }
                    None => list_fail = Some(Instant::now()),
                }
            }
            // a new area when the view has left the old one (the map picture stays until a new one is made)
            {
                let mut g = out.lock();
                let r = g.get_or_insert_with(Default::default);
                if r.cover(w.view).is_none() {
                    let (x0, y0) = w.view.origin();
                    r.area = Some((w.view.z, x0 - W as i64, y0 - H as i64));
                    r.frames.clear();
                    idle = false;
                    wake.store(true, Relaxed);
                }
                r.home = w.home; r.place = w.place.clone();
                match &list {
                    Some((at, _, l)) => { r.total = l.len(); r.fetched = Some(*at); r.error.clear(); r.frames.retain(|f| l.iter().any(|(t, _)| *t == f.time)); }
                    None => { r.error = "No radar right now (offline?)".into(); r.fetched = Some(Instant::now()); }
                }
            }
            let (host, frames) = match &list { Some((_, h, l)) => (h.clone(), l.clone()), None => (String::new(), Vec::new()) };
            let area = out.lock().as_ref().and_then(|r| r.area).unwrap();
            let have = |t: i64| out.lock().as_ref().is_some_and(|r| r.frames.iter().any(|f| f.time == t));
            let add = |time: i64, grid: Option<Vec<u8>>| {
                let mut g = out.lock();
                let Some(r) = g.as_mut() else { return };
                if r.area != Some(area) || r.frames.iter().any(|f| f.time == time) { return; }
                match grid {
                    Some(grid) => { let at = r.frames.partition_point(|f| f.time < time); r.frames.insert(at, Frame { time, grid }); }
                    None => r.total = r.total.saturating_sub(1),
                }
                drop(g);
                wake.store(true, Relaxed);
            };
            // 1. the newest frame
            if let Some((t, p)) = frames.last().filter(|(t, _)| !have(*t)) {
                let g = frame_grid(&host, p, area.0, area.1, area.2, &mut colours);
                add(*t, g);
                idle = false;
                continue;
            }
            // 2. the map picture (once the knob has settled: fast turning would make one for every step)
            let map_ok = out.lock().as_ref().is_some_and(|r| r.map_view == Some(w.view) && r.style == w.style && r.map.as_ref().is_some_and(|m| m.width() == w.map_w));
            if !map_ok {
                std::thread::sleep(Duration::from_millis(350));
                if want.lock().as_ref() != Some(&w) { continue; }
                let m = map(w.view, w.map_w, w.map_h, &w.style);
                if want.lock().as_ref().map(|x| x.view) == Some(w.view) {
                    if let Some(r) = out.lock().as_mut() { r.map = m; r.map_view = Some(w.view); r.style = w.style.clone(); }
                    wake.store(true, Relaxed);
                }
                idle = false;
                continue;
            }
            // 3. the older frames, four at a time, until the view leaves the area
            let todo: Vec<(i64, String)> = frames.iter().rev().filter(|(t, _)| !have(*t)).cloned().collect();
            if todo.is_empty() {
                idle = true;
                if pruned.elapsed() > Duration::from_secs(1800) { pruned = Instant::now(); prune_cache(); }
                continue;
            }
            let next = std::sync::atomic::AtomicUsize::new(0);
            let still = || { let v = want.lock().as_ref().map(|x| x.view); v.is_some_and(|v| out.lock().as_ref().is_some_and(|r| r.area == Some(area) && r.cover(v).is_some())) };
            std::thread::scope(|sc| {
                for _ in 0..4 {
                    sc.spawn(|| {
                        let mut cols = HashMap::new();
                        loop {
                            let k = next.fetch_add(1, Relaxed);
                            let Some((t, p)) = todo.get(k) else { break };
                            if !still() { break; }
                            let g = frame_grid(&host, p, area.0, area.1, area.2, &mut cols);
                            add(*t, g);
                        }
                    });
                }
            });
        }
    });
}

// ------------------------------------------------------------ the screen
const LEVEL: [u32; 9] = [0, 0x22C55E, 0x15803D, 0xFACC15, 0xF97316, 0xEF4444, 0x93C5FD, 0xE0F2FE, 0xF9A8D4];
const ALPHA: [u8; 9] = [0, 110, 150, 190, 210, 230, 130, 190, 170];    // light rain lets the map show through

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Mode { #[default] UpDown, Keys, Time }   // Keys: the arrow keys move the map, the knob zooms

impl Mode {
    pub fn next(self) -> Mode { match self { Mode::UpDown => Mode::Keys, Mode::Keys => Mode::Time, Mode::Time => Mode::UpDown } }
}

/// Merge a level grid into rectangles (x, y, w, h, level) in blocks of `cs` pixels (a multiple of CELL):
/// each grows right, then down, over blocks of the same level, so wide areas of rain cost few boxes.
fn runs(grid: &[u8], cs: i32) -> Vec<(i32, i32, i32, i32, u8)> {
    let f = (cs / CELL) as usize;
    let (cw, ch) = (GW.div_ceil(f), GH.div_ceil(f));
    let mut lv = vec![0u8; cw * ch];
    // a bigger block takes the most common level in it (heavier wins a tie), if a quarter of it has any
    for cy in 0..ch { for cx in 0..cw {
        let mut count = [0u16; 9];
        let mut cells = 0u16;
        for y in cy * f..((cy + 1) * f).min(GH) { for x in cx * f..((cx + 1) * f).min(GW) { count[grid[y * GW + x] as usize] += 1; cells += 1; } }
        let wet: u16 = count[1..].iter().sum();
        let best = (1..9u8).max_by_key(|&l| (count[l as usize], rank(l))).unwrap_or(0);
        lv[cy * cw + cx] = if wet * 4 >= cells && count[best as usize] > 0 { best } else { 0 };
    } }
    let mut done = vec![false; cw * ch];
    let mut out = Vec::new();
    for cy in 0..ch { for cx in 0..cw {
        let l = lv[cy * cw + cx];
        if l == 0 || done[cy * cw + cx] { continue; }
        let mut w = 1;
        while cx + w < cw && lv[cy * cw + cx + w] == l && !done[cy * cw + cx + w] { w += 1; }
        let mut h = 1;
        while cy + h < ch && (cx..cx + w).all(|x| lv[(cy + h) * cw + x] == l && !done[(cy + h) * cw + x]) { h += 1; }
        for y in cy..cy + h { for x in cx..cx + w { done[y * cw + x] = true; } }
        let (x, y) = (cx as i32 * cs, cy as i32 * cs);
        out.push((x, y, (w as i32 * cs).min(W - x), (h as i32 * cs).min(H - y), l));
    } }
    out
}

/// Which level wins in a merged block: heavier rain, and rain over snow of the same strength.
fn rank(l: u8) -> u8 { match l { 6 => 2, 7 => 4, 8 => 5, l => l * 2 } }

/// What the screen shows, built by the engine for every change.
pub struct Look<'a> {
    pub radar: &'a Radar,
    pub view: View,                       // where you are looking now
    pub frame: Option<usize>,             // which frame (None: the newest)
    pub mode: Mode,
    pub playing: bool,
    pub map: Option<(i32, i32)>,          // the map picture is on the screen, shifted by this much (None: not yet)
    pub slot: u8,
    pub zooming: bool,                    // the knob is held down
    pub hint: Option<&'a str>,            // a short note in the middle (how to use the arrow keys)
}

/// Simpler colours for a crowded screen: light+moderate, heavy+very heavy, extreme, snow, mix.
fn simple(l: u8) -> u8 { match l { 2 => 1, 4 => 3, 6 => 7, l => l } }

const BG_BOTTOM: u32 = 0x07090E;
const CARD: u32 = 0x0E131D;
const DIM: u32 = 0x8A93A3;

pub fn scene(l: &Look) -> Scene {
    let r = l.radar;
    let acc = crate::pagescenes::accent();
    let mut s = Scene::new();
    // while a new map is on its way: a background close to the map's own colours
    let (bg_top, bg_bottom) = match r.style.as_str() { "dark" => (0x2A2C31, 0x222428), "satellite" | "bluemarble" => (0x1E2A33, 0x141C22), _ => (0x0A0F1E, 0x05070E) };
    match l.map {
        Some((0, 0)) => { s.picture(l.slot, 0, 0, false); }
        Some((dx, dy)) if dy >= 0 && dx.abs() < W && dy < H => {      // the old map, moved along until the new one is in
            s.gradient(0, 0, W, H, bg_top, bg_bottom);
            s.picture(l.slot, dx, dy, false);
        }
        _ => { s.gradient(0, 0, W, H, bg_top, bg_bottom); }
    }
    // rain: from the area around you, when it covers this view
    let cover = r.cover(l.view);
    let ready = cover.is_some();
    let n = if ready { r.frames.len() } else { 0 };
    let i = l.frame.unwrap_or(n.saturating_sub(1)).min(n.saturating_sub(1));
    if let (Some(f), Some(at)) = (r.frames.get(i).filter(|_| ready), cover) {
        let grid = r.grid_for(f, at);
        // the finest blocks that fit the screen's drawing memory: fewer colours before bigger blocks
        let budget = 1900usize;
        let mut best = Vec::new();
        'fit: for cs in [CELL, CELL * 2, CELL * 4] {
            for simplify in [false, true] {
                let g: Vec<u8> = if simplify { grid.iter().map(|&v| simple(v)).collect() } else { grid.clone() };
                best = runs(&g, cs);
                if best.len() * 10 <= budget { break 'fit; }
            }
        }
        for &(x, y, w, h, lv) in best.iter().take(budget / 10) {
            let (y0, y1) = (y.max(20), (y + h).min(140));                       // not under the bars
            if y1 > y0 { s.tint(x, y0, w, y1 - y0, LEVEL[lv as usize], ALPHA[lv as usize]); }
        }
    }
    // labels: 12 at most, and the bars need 6 (title, time, mode, scale, rain, snow / mix) + the credit
    let towns = if l.hint.is_some() { Vec::new() } else { names(l.view, if n == 0 && !r.error.is_empty() { 3 } else { 4 }) };   // text would show through the hint
    for (x, y, name) in &towns {
        let at_home = r.home.is_some_and(|h| { let (hx, hy) = l.view.screen(h); (hx - x).abs() < 8 && (hy - y).abs() < 8 });
        if !at_home { s.circle(*x, *y, 2, 0xC9D1DC); }
        let w = name.len() as i32 * 7 + 4;
        let lx = if *x + 6 + w <= W - 4 { *x + 6 } else { *x - 6 - w };
        s.text(lx, y - 8, w, F12, if lx > *x { LEFT } else { RIGHT }, 0xDDE3EA, name);
    }
    // you are here
    if let Some(home) = r.home {
        let (x, y) = l.view.screen(home);
        if (6..W - 6).contains(&x) && (24..136).contains(&y) {
            s.circle(x, y, 6, 0x07090E);
            s.circle(x, y, 5, 0xFFFFFF);
            s.circle(x, y, 3, acc);
        }
    }
    // scale, top left under the header
    let kpp = l.view.km_per_px();
    let nice = [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0];
    let km = nice.iter().copied().filter(|k| k / kpp <= 48.0).last().unwrap_or(1.0);
    let bw = ((km / kpp) as i32).clamp(6, 48);
    s.fill(8, 30, bw, 2, 0xDDE3EA);
    s.fill(8, 26, 1, 6, 0xDDE3EA);
    s.fill(8 + bw - 1, 26, 1, 6, 0xDDE3EA);
    s.text(12 + bw, 21, 60, F12, LEFT, 0xDDE3EA, &if km >= 1000.0 { format!("{}k km", km / 1000.0) } else { format!("{km} km") });
    // header, like the other screens
    s.tint(0, 0, W, 19, BG_BOTTOM, 200);
    s.circle(14, 10, 4, acc);
    let title = if r.place.is_empty() || r.home.is_none_or(|h| h.z != l.view.z) || r.home.is_none_or(|h| { let (x, y) = l.view.screen(h); !(0..W).contains(&x) || !(0..H).contains(&y) }) { "RADAR".to_string() } else { format!("RADAR  {}", r.place) };
    s.text(24, 2, 150, F12, LEFT, 0xFFFFFF, &title);
    if n == 0 && r.error.is_empty() {
        s.text(150, 2, 162, F12, RIGHT, 0xB8C0CC, "Loading...");
    } else if let Some(f) = r.frames.get(i).filter(|_| ready) {
        let t = chrono::DateTime::from_timestamp(f.time, 0).map(|d| d.with_timezone(&chrono::Local)).map(|d| d.format("%-I:%M %p").to_string()).unwrap_or_default();
        let ago = (chrono::Utc::now().timestamp() - f.time) / 60;
        let when = if ago < 0 { format!("in {} min", -ago) } else if ago < 5 { "now".to_string() } else { format!("{ago} min ago") };
        s.text(150, 2, 162, F12, RIGHT, 0xB8C0CC, &format!("{when}   {t}"));
    }
    // waiting / problems, in a small card mid-screen
    let msg = if let Some(h) = l.hint { Some(h) } else if n == 0 && !r.error.is_empty() { Some(r.error.as_str()) } else { None };
    if let Some(m) = msg {
        let w = (m.len() as i32 * 7 + 28).clamp(150, 304);
        s.card((W - w) / 2, 68, w, 26, 8, CARD);
        s.text((W - w) / 2, 73, w, F12, CENTER, if l.hint.is_some() { mix(acc, 0xFFFFFF, 0.5) } else if r.error.is_empty() { 0xB8C0CC } else { 0xF59E0B }, m);
    }
    // credit
    let credit = match r.style.as_str() { "night" | "bluemarble" | "" => "NASA  RainViewer", _ => "Esri  RainViewer" };
    s.text(196, 125, 120, F12, RIGHT, 0x5B6474, credit);
    // bottom card: timeline on top; mode, colour key below
    s.card(0, 140, W, 32, 0, CARD);
    s.fill(0, 140, W, 1, 0x1D2433);
    let total = if ready { r.total.max(n) } else { 0 };
    let (x0, x1) = (10, W - 10);
    s.fill(x0, 146, x1 - x0, 2, 0x232B3A);
    if total > 0 {
        let step = (x1 - x0) as f32 / (total.max(2) - 1) as f32;
        let now = chrono::Utc::now().timestamp();
        let at = i + total - n;
        let xa = x0 + (at as f32 * step) as i32;
        s.fill(x0, 146, xa - x0, 2, if l.mode == Mode::Time { acc } else { mix(acc, 0x232B3A, 0.45) });   // played so far
        for k in 0..total {
            let x = x0 + (k as f32 * step) as i32;
            let have = if k + n >= total { r.frames.get(k + n - total) } else { None };
            let future = have.is_some_and(|f| f.time > now + 300);
            if k != at { s.fill(x, 145, 1, 4, if have.is_none() { 0x232B3A } else if future { mix(acc, 0xFFFFFF, 0.35) } else { 0x5B6474 }); }
        }
        if n > 0 { s.circle(xa, 147, if l.mode == Mode::Time { 5 } else { 3 }, acc); }
    }
    // mode pill
    let (label, hot) = if l.zooming { ("ZOOM", true) } else { match l.mode { Mode::UpDown => ("MOVE", false), Mode::Keys => ("KEYS", true), Mode::Time => (if l.playing { "PLAY" } else { "TIME" }, true) } };
    s.rounded(6, 153, 66, 16, 8, if hot { acc } else { 0x1D2433 });
    let ic = if hot { 0x0B0E15 } else { acc };
    if l.zooming {
        s.circle(17, 160, 4, ic); s.circle(17, 160, 2, if hot { acc } else { 0x1D2433 }); s.line(20, 163, 23, 166, 2, ic);
    } else {
        match l.mode {
            Mode::UpDown => { s.triangle([(17, 154), (13, 159), (21, 159)], ic); s.triangle([(17, 168), (13, 163), (21, 163)], ic); }
            Mode::Keys => { s.triangle([(11, 161), (16, 157), (16, 165)], ic); s.triangle([(24, 161), (19, 157), (19, 165)], ic); }
            Mode::Time => { s.circle(17, 161, 6, ic); s.fill(17, 157, 1, 5, acc); s.fill(17, 161, 3, 1, acc); }
        }
    }
    s.text(30, 153, 40, F12, LEFT, if hot { 0x0B0E15 } else { 0xDDE3EA }, label);
    // colour key: rain light -> extreme, then snow and mix
    s.text(80, 153, 34, F12, LEFT, DIM, "Rain");
    for (k, lv) in [1u8, 2, 3, 4, 5].iter().enumerate() { s.fill(114 + k as i32 * 13, 157, 12, 8, LEVEL[*lv as usize]); }
    s.fill(186, 157, 12, 8, LEVEL[6]); s.fill(198, 157, 12, 8, LEVEL[7]);
    s.fill(258, 157, 12, 8, LEVEL[8]);
    s.text(213, 153, 44, F12, LEFT, DIM, "Snow");
    s.text(274, 153, 40, F12, LEFT, DIM, "Mix");
    s
}

/// What the screen shows (for previews and tests), with its text labels. The map is drawn as if it's on the screen.
pub fn preview(r: &Radar, frame: Option<usize>, mode: Mode) -> (RgbImage, Vec<nd104_core::scene::Label>) {
    let view = r.map_view.unwrap_or(View::at(0.0, 0.0, ZHOME));
    let base = r.map.as_ref().map(|m| image::imageops::resize(m, W as u32, H as u32, image::imageops::FilterType::Nearest));
    let look = Look { radar: r, view, frame, mode, playing: false, map: base.as_ref().map(|_| (0, 0)), slot: 9, zooming: false, hint: None };
    let sc = scene(&look);
    if std::env::var_os("ND104_SCENE_SIZE").is_some() { eprintln!("scene {} bytes", sc.bytes.len()); }
    nd104_core::scene::rasterize_on(&sc.bytes, base)
}

/// Fetch everything for one view now (for `nd104 radar-preview`).
pub fn fetch_now(view: View, home: Option<View>, place: &str) -> Radar {
    let style = nd104_core::config::Config::load().str("radar", "map", "night");
    let (x0, y0) = view.origin();
    let mut r = Radar { area: Some((view.z, x0 - W as i64, y0 - H as i64)), home, place: place.to_string(), fetched: Some(Instant::now()), ..Default::default() };
    r.map = map(view, 160, 86, &style);
    r.map_view = Some(view);
    r.style = style;
    let Some((host, list)) = frame_list() else { r.error = "No radar right now (offline?)".into(); return r };
    let mut colours = HashMap::new();
    r.total = list.len();
    let (z, ax, ay) = r.area.unwrap();
    for (time, path) in &list {
        if let Some(grid) = frame_grid(&host, path, z, ax, ay, &mut colours) { r.frames.push(Frame { time: *time, grid }); }
    }
    r
}

// ------------------------------------------------------------ the engine's side
/// Everything the engine keeps for the radar screen.
pub struct Ui {
    pub data: Arc<parking_lot::Mutex<Option<Radar>>>,
    pub want: Arc<parking_lot::Mutex<Option<Want>>>,
    pub wake: Arc<AtomicBool>,                       // the fetcher has something new to show
    pub started: bool,
    pub view: Option<View>,
    pub home: Option<View>,
    pub place: String,
    pub t: Option<i64>,                              // the frame shown (None: the newest)
    pub play: bool,
    pub step: Instant,
    pub mode: Mode,
    pub held: Option<Instant>,                       // the knob is held down since
    pub held_turned: bool,
    pub map_on: Arc<parking_lot::Mutex<Option<View>>>,   // the map picture on the screen is for this view
    pub map_sending: Arc<AtomicBool>,
    pub map_fail_logged: u8,
    pub fast: bool,                                  // the screen's own USB link (else the keyboard's, much slower)
    pub fast_at: Option<Instant>,
    pub prefetch_at: Instant,
    pub seen: Instant,                               // last time the radar screen was up
    pub keys: bool,                                  // the typing keys are held for the map
    pub keys_at: Instant,                            // last arrow key
    pub hint: Option<(Instant, String)>,
}

impl Ui {
    pub fn new() -> Ui {
        let now = Instant::now();
        Ui { data: Default::default(), want: Default::default(), wake: Default::default(), started: false, view: None, home: None,
             place: String::new(), t: None, play: true, step: now, mode: Mode::UpDown, held: None, held_turned: false,
             map_on: Default::default(), map_sending: Default::default(), map_fail_logged: 0, fast: true, fast_at: None,
             prefetch_at: now - Duration::from_secs(60), seen: now - Duration::from_secs(3600), keys: false, keys_at: now, hint: None }
    }

    /// Frame times of the data for the current view (oldest first).
    pub fn times(&self) -> Vec<i64> {
        let g = self.data.lock();
        g.as_ref().filter(|r| self.view.is_some_and(|v| r.cover(v).is_some())).map(|r| r.frames.iter().map(|f| f.time).collect()).unwrap_or_default()
    }

    /// The index of the frame shown, among `times`.
    pub fn index(&self, times: &[i64]) -> Option<usize> {
        if times.is_empty() { return None; }
        Some(match self.t { None => times.len() - 1, Some(t) => times.iter().rposition(|&f| f <= t).unwrap_or(0) })
    }

    /// The scene for what's on the screen now.
    pub fn scene(&self) -> Scene {
        let g = self.data.lock();
        let empty = Radar { place: self.place.clone(), ..Default::default() };
        let r = g.as_ref().unwrap_or(&empty);
        let view = self.view.or(r.map_view).unwrap_or(View::at(0.0, 0.0, ZHOME));
        let times: Vec<i64> = if r.cover(view).is_some() { r.frames.iter().map(|f| f.time).collect() } else { Vec::new() };
        let map = self.map_on.lock().and_then(|mv| view.offset_of(mv));
        let look = Look { radar: r, view, frame: self.index(&times), mode: self.mode, playing: self.play && self.mode != Mode::Time,
                          map, slot: 9, zooming: self.held.is_some(),
                          hint: match &self.hint { Some((t, h)) if t.elapsed() < Duration::from_secs(4) => Some(h.as_str()), _ => None } };
        scene(&look)
    }
}

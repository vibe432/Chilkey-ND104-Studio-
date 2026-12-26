//! Scenes for the app screens: a list of drawing steps the keyboard screen draws (firmware op 27).
//! Colours are RGB888 here and sent as RGB565. See nowplaying_patch.c "scenes" for the byte layout.

#[derive(Default, Clone)]
pub struct Scene { pub bytes: Vec<u8>, labels: usize }

pub const F12: u8 = 0;      // bold 12
pub const F17: u8 = 1;      // regular 17
pub const F21: u8 = 2;      // regular 21
pub const LEFT: u8 = 0;
pub const CENTER: u8 = 1;
pub const RIGHT: u8 = 2;

pub fn rgb(c: u32) -> [u8; 2] {
    let (r, g, b) = ((c >> 16) & 255, (c >> 8) & 255, c & 255);
    let v = ((r >> 3) << 11 | (g >> 2) << 5 | (b >> 3)) as u16;
    v.to_le_bytes()
}
/// Mix two RGB888 colours, t 0.0..1.0
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |s: u32| (((a >> s) & 255) as f32 * (1.0 - t) + ((b >> s) & 255) as f32 * t).round() as u32;
    ch(16) << 16 | ch(8) << 8 | ch(0)
}

fn x2(v: i32) -> [u8; 2] { (v.clamp(-32000, 32000) as i16).to_le_bytes() }
fn y1(v: i32) -> u8 { v.clamp(0, 255) as u8 }

impl Scene {
    pub fn new() -> Scene { Scene::default() }
    fn push(&mut self, b: &[u8]) -> &mut Self { self.bytes.extend_from_slice(b); self }
    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) -> &mut Self {
        let (xx, ww, cc) = (x2(x), x2(w), rgb(c));
        self.push(&[1, xx[0], xx[1], y1(y), ww[0], ww[1], y1(h), cc[0], cc[1]])
    }
    pub fn rounded(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32) -> &mut Self {
        let (xx, ww, cc) = (x2(x), x2(w), rgb(c));
        self.push(&[2, xx[0], xx[1], y1(y), ww[0], ww[1], y1(h), y1(r), cc[0], cc[1]])
    }
    pub fn gradient(&mut self, x: i32, y: i32, w: i32, h: i32, top: u32, bottom: u32) -> &mut Self {
        let (xx, ww, a, b) = (x2(x), x2(w), rgb(top), rgb(bottom));
        self.push(&[3, xx[0], xx[1], y1(y), ww[0], ww[1], y1(h), a[0], a[1], b[0], b[1]])
    }
    pub fn circle(&mut self, cx: i32, cy: i32, r: i32, c: u32) -> &mut Self {
        let (xx, cc) = (x2(cx), rgb(c));
        self.push(&[4, xx[0], xx[1], y1(cy), y1(r), cc[0], cc[1]])
    }
    /// Ring (a0 == a1) or arc from a0 to a1, angles 0..256 clockwise from 12 o'clock.
    pub fn arc(&mut self, cx: i32, cy: i32, r: i32, thick: i32, a0: u8, a1: u8, c: u32) -> &mut Self {
        let (xx, cc) = (x2(cx), rgb(c));
        self.push(&[5, xx[0], xx[1], y1(cy), y1(r), y1(thick), a0, a1, cc[0], cc[1]])
    }
    pub fn line(&mut self, x0: i32, y0: i32, x1: i32, y1_: i32, thick: i32, c: u32) -> &mut Self {
        let (a, b, cc) = (x2(x0), x2(x1), rgb(c));
        self.push(&[6, a[0], a[1], y1(y0), b[0], b[1], y1(y1_), y1(thick), cc[0], cc[1]])
    }
    pub fn picture(&mut self, slot: u8, x: i32, y: i32, mirror: bool) -> &mut Self {
        let xx = x2(x);
        self.push(&[7, slot, xx[0], xx[1], y1(y), mirror as u8])
    }
    /// Text in one of the 12 labels (font F12/F17/F21, align LEFT/CENTER/RIGHT).
    pub fn text(&mut self, x: i32, y: i32, w: i32, font: u8, align: u8, c: u32, s: &str) -> &mut Self {
        if self.labels >= 12 { return self; }
        self.labels += 1;
        let t: Vec<u8> = crate::frames::ascii_fold(s, 39).into_iter().filter(|b| *b != 0).take(39).collect();
        let (xx, ww, cc) = (x2(x), x2(w), rgb(c));
        self.push(&[8, xx[0], xx[1], y1(y), ww[0], ww[1], font, align, cc[0], cc[1], t.len() as u8]);
        self.push(&t)
    }
    pub fn ellipse(&mut self, cx: i32, cy: i32, rx: i32, ry: i32, c: u32) -> &mut Self {
        let (xx, cc) = (x2(cx), rgb(c));
        self.push(&[9, xx[0], xx[1], y1(cy), y1(rx), y1(ry), cc[0], cc[1]])
    }
    /// Blend a box towards a colour (alpha 0..255).
    pub fn tint(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32, alpha: u8) -> &mut Self {
        let (xx, ww, cc) = (x2(x), x2(w), rgb(c));
        self.push(&[10, xx[0], xx[1], y1(y), ww[0], ww[1], y1(h), cc[0], cc[1], alpha])
    }
    /// Half a disc (right = true: the right half).
    pub fn half(&mut self, cx: i32, cy: i32, r: i32, right: bool, c: u32) -> &mut Self {
        let (xx, cc) = (x2(cx), rgb(c));
        self.push(&[11, xx[0], xx[1], y1(cy), y1(r), right as u8, cc[0], cc[1]])
    }
    pub fn triangle(&mut self, p: [(i32, i32); 3], c: u32) -> &mut Self {
        let (a, b, d, cc) = (x2(p[0].0), x2(p[1].0), x2(p[2].0), rgb(c));
        self.push(&[12, a[0], a[1], y1(p[0].1), b[0], b[1], y1(p[1].1), d[0], d[1], y1(p[2].1), cc[0], cc[1]])
    }
    pub fn stars(&mut self, seed: u8, count: u8, c: u32) -> &mut Self {
        let cc = rgb(c);
        self.push(&[13, seed, count, cc[0], cc[1]])
    }
    /// A soft drop shadow + rounded card.
    pub fn card(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32) -> &mut Self {
        self.rounded(x + 2, y + 3, w, h, r, 0x000000);
        self.rounded(x, y, w, h, r, c)
    }
}

/// Send a scene for app screen `app` over the screen link (A5-free: A4 -> A4 00, A5 -> A4 01).
/// When the screen last changed page (set by the engine's page check): the first drawing after it logs how long the
/// screen waited for it (page code, when, logged yet).
pub static ARRIVAL: parking_lot::Mutex<Option<(u8, std::time::Instant, bool)>> = parking_lot::Mutex::new(None);

pub fn send(scr: &crate::device::Device, app: u8, sc: &Scene) -> crate::device::Result<bool> {
    let r = send_inner(scr, app, sc);
    if matches!(r, Ok(true)) {
        let mut a = ARRIVAL.lock();
        if let Some((pg, t, logged)) = a.as_mut() { if !*logged { *logged = true; crate::say!("page {pg:#x}: first drawing {} ms after the switch was seen", t.elapsed().as_millis()); } }
    }
    r
}

fn send_inner(scr: &crate::device::Device, app: u8, sc: &Scene) -> crate::device::Result<bool> {
    use crate::frames::ctrl;
    let mut esc = Vec::with_capacity(sc.bytes.len() + 16);
    for b in &sc.bytes {
        match b { 0xA4 => esc.extend_from_slice(&[0xA4, 0]), 0xA5 => esc.extend_from_slice(&[0xA4, 1]), _ => esc.push(*b) }
    }
    let _g = crate::device::link_lock().lock();
    // A piece must never arrive twice (the screen would draw a broken frame), so pieces aren't retried one by one:
    // if any reply goes missing, start the whole frame again (beginning clears the screen's half-built one).
    for _attempt in 0..3 {
        if scr.np(&ctrl(&[27, 0]))? != Some(0xFE) { return Ok(false); }
        let mut i = 0;
        let mut pieces = Vec::new();
        while i < esc.len() {
            let mut n = (esc.len() - i).min(40).min(scr.max_payload() - 4);   // 4: op, sub, length + a padding byte
            if esc[i + n - 1] == 0xA4 && i + n < esc.len() { n -= 1; }      // never split an escape pair
            let mut p = vec![27u8, 1, n as u8];
            p.extend_from_slice(&esc[i..i + n]);
            pieces.push(ctrl(&p));
            i += n;
        }
        // in order, every one answered OK (batched over Bluetooth, one by one elsewhere)
        let st = scr.np_batch(&pieces)?;
        let whole = st.len() == pieces.len() && st.iter().all(|s| *s == Some(0xFE));
        if whole && scr.np_once(&ctrl(&[27, 2, app]))? == Some(0xFE) { return Ok(true); }
    }
    Ok(false)
}

// ---------------------------------------------------------------- the same drawing on the PC (Studio previews)
/// A text label from a scene: x, y, width, font (F12/F17/F21), align, colour (RGB888), text.
pub struct Label { pub x: i32, pub y: i32, pub w: i32, pub font: u8, pub align: u8, pub color: u32, pub text: String }

fn c565(lo: u8, hi: u8) -> [u8; 3] {
    let v = lo as u16 | (hi as u16) << 8;
    [((v >> 11) * 255 / 31) as u8, (((v >> 5) & 63) * 255 / 63) as u8, ((v & 31) * 255 / 31) as u8]
}

/// Draw a scene the way the keyboard does (shapes only; the labels come back for the caller to draw).
pub fn rasterize(bytes: &[u8]) -> (image::RgbImage, Vec<Label>) { rasterize_on(bytes, None) }

/// The same, drawn over `base` (what a picture step would have put there, for previews).
pub fn rasterize_on(bytes: &[u8], base: Option<image::RgbImage>) -> (image::RgbImage, Vec<Label>) {
    use image::{Rgb, RgbImage};
    let mut im = base.unwrap_or_else(|| RgbImage::from_pixel(320, 172, Rgb(c565(0x82, 0x10))));
    let mut labels = Vec::new();
    let rect = |im: &mut RgbImage, x: i32, y: i32, w: i32, h: i32, c: [u8; 3]| {
        for j in y.max(0)..(y + h).min(172) { for i in x.max(0)..(x + w).min(320) { im.put_pixel(i as u32, j as u32, Rgb(c)); } }
    };
    let ellipse = |im: &mut RgbImage, cx: i32, cy: i32, rx: i32, ry: i32, c: [u8; 3], side: i32| {
        if rx <= 0 || ry <= 0 { return; }
        for y in -ry..=ry {
            let mut w = 0;
            while w <= rx && (w * w) * ry * ry + (y * y) * rx * rx <= rx * rx * ry * ry { w += 1; }
            w -= 1;
            if w < 0 { continue; }
            let x = if side > 0 { cx } else { cx - w };
            let ww = if side != 0 { w + 1 } else { 2 * w + 1 };
            for j in [cy + y] { if (0..172).contains(&j) { for i in x.max(0)..(x + ww).min(320) { im.put_pixel(i as u32, j as u32, Rgb(c)); } } }
        }
    };
    let blend = |a: [u8; 3], b: [u8; 3], t: u32| -> [u8; 3] { let m = |p: u8, q: u8| ((p as u32 * (255 - t) + q as u32 * t) / 255) as u8; [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])] };
    let angle = |dx: i32, dy: i32| -> u32 {                       // same octant approximation as the firmware
        let (ax, ay) = (dx.unsigned_abs(), dy.unsigned_abs());
        if ax == 0 && ay == 0 { return 0; }
        let mut a = if ax > ay { 32 * ay / ax } else { 64 - 32 * ax / ay };
        if dx < 0 { a = 128 - a; }
        if dy < 0 { a = 256 - a; }
        a & 255
    };
    let x2 = |d: &[u8], o: usize| i16::from_le_bytes([d[o], d[o + 1]]) as i32;
    let mut d = bytes;
    while !d.is_empty() {
        let need = match d[0] { 1 => 9, 2 => 10, 3 => 11, 4 => 7, 5 => 10, 6 => 10, 7 => 6, 8 => 11, 9 => 8, 10 => 10, 11 => 8, 12 => 12, 13 => 5, _ => usize::MAX };
        if need == usize::MAX || d.len() < need { break; }
        match d[0] {
            1 => rect(&mut im, x2(d, 1), d[3] as i32, x2(d, 4), d[6] as i32, c565(d[7], d[8])),
            2 => {
                let (x, y, w, h, mut r, c) = (x2(d, 1), d[3] as i32, x2(d, 4), d[6] as i32, d[7] as i32, c565(d[8], d[9]));
                if r * 2 > h { r = h / 2; } if r * 2 > w { r = w / 2; }
                rect(&mut im, x, y + r, w, h - 2 * r, c);
                for k in 0..r {
                    let dy = r - k; let mut inn = 0;
                    while inn < r && (r - inn) * (r - inn) + dy * dy > r * r { inn += 1; }
                    rect(&mut im, x + inn, y + k, w - 2 * inn, 1, c); rect(&mut im, x + inn, y + h - 1 - k, w - 2 * inn, 1, c);
                }
            }
            3 => { let h = d[6] as i32; for k in 0..h { let t = if h > 1 { k as u32 * 255 / (h as u32 - 1) } else { 0 }; rect(&mut im, x2(d, 1), d[3] as i32 + k, x2(d, 4), 1, blend(c565(d[7], d[8]), c565(d[9], d[10]), t)); } }
            4 => ellipse(&mut im, x2(d, 1), d[3] as i32, d[4] as i32, d[4] as i32, c565(d[5], d[6]), 0),
            5 => {
                let (cx, cy, r, t, a0, a1, c) = (x2(d, 1), d[3] as i32, d[4] as i32, d[5] as i32, d[6] as u32, d[7] as u32, c565(d[8], d[9]));
                for y in -r..=r { for x in -r..=r {
                    let q = x * x + y * y;
                    if q > r * r || q < (r - t) * (r - t) { continue; }
                    if a0 != a1 {
                        let a = (256 - ((angle(x, -y) + 192) & 255)) & 255;
                        if if a0 < a1 { a < a0 || a > a1 } else { a < a0 && a > a1 } { continue; }
                    }
                    rect(&mut im, cx + x, cy + y, 1, 1, c);
                } }
            }
            6 => {
                let (x0, y0, x1, y1, t, c) = (x2(d, 1), d[3] as i32, x2(d, 4), d[6] as i32, (d[7] as i32).max(1), c565(d[8], d[9]));
                let (dx, dy) = (x1 - x0, y1 - y0);
                let n = dx.abs().max(dy.abs());
                for k in 0..=n { rect(&mut im, x0 + if n > 0 { dx * k / n } else { 0 } - t / 2, y0 + if n > 0 { dy * k / n } else { 0 } - t / 2, t, t, c); }
            }
            8 => {
                let n = d[10] as usize;
                if d.len() < 11 + n { break; }
                let c = c565(d[8], d[9]);
                labels.push(Label { x: x2(d, 1), y: d[3] as i32, w: x2(d, 4), font: d[6], align: d[7], color: (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32,
                                    text: String::from_utf8_lossy(&d[11..11 + n]).to_string() });
                d = &d[11 + n..];
                continue;
            }
            9 => ellipse(&mut im, x2(d, 1), d[3] as i32, d[4] as i32, d[5] as i32, c565(d[6], d[7]), 0),
            10 => {
                let (x, y, w, h, c, a) = (x2(d, 1), d[3] as i32, x2(d, 4), d[6] as i32, c565(d[7], d[8]), d[9] as u32);
                for j in y.max(0)..(y + h).min(172) { for i in x.max(0)..(x + w).min(320) { let p = im.get_pixel(i as u32, j as u32).0; im.put_pixel(i as u32, j as u32, Rgb(blend(p, c, a))); } }
            }
            11 => ellipse(&mut im, x2(d, 1), d[3] as i32, d[4] as i32, d[4] as i32, c565(d[6], d[7]), if d[5] != 0 { 1 } else { -1 }),
            12 => {
                let (px, py, c) = ([x2(d, 1), x2(d, 4), x2(d, 7)], [d[3] as i32, d[6] as i32, d[9] as i32], c565(d[10], d[11]));
                for y in *py.iter().min().unwrap()..=*py.iter().max().unwrap() {
                    let mut xs = Vec::new();
                    for k in 0..3 { let (a, b) = (k, (k + 1) % 3);
                        if (py[a] <= y && py[b] > y) || (py[b] <= y && py[a] > y) { xs.push(px[a] + (y - py[a]) * (px[b] - px[a]) / (py[b] - py[a])); } }
                    if xs.len() >= 2 { let (l, r) = (xs[0].min(xs[1]), xs[0].max(xs[1])); rect(&mut im, l, y, r - l + 1, 1, c); }
                }
            }
            13 => {
                let (seed, n, c) = (d[1] as u32, d[2] as u32, c565(d[3], d[4]));
                for k in 0..n {
                    let mut h = seed.wrapping_mul(2654435761) ^ k.wrapping_mul(40503).wrapping_mul(977);
                    h ^= h >> 13; h = h.wrapping_mul(0x5bd1e995); h ^= h >> 15;
                    if ((h >> 24) + k) % 9 != 0 { rect(&mut im, (h % 320) as i32, ((h >> 9) % 172) as i32, 1 + ((h >> 20) & 1) as i32, 1, c); }
                }
            }
            _ => {}
        }
        d = &d[need..];
    }
    (im, labels)
}

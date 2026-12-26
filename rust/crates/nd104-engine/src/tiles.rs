//! Pictures for Library rows that Spotify has no artwork for (search, build a playlist, Connect, devices).
//! Spotify-style tiles: a dark gradient square with a bold green symbol.
use image::{DynamicImage, Rgb, RgbImage};

const N: i32 = 96;
const GREEN: Rgb<u8> = Rgb([30, 215, 96]);
const WHITE: Rgb<u8> = Rgb([245, 245, 245]);

struct C(RgbImage);
impl C {
    fn px(&mut self, x: i32, y: i32, c: Rgb<u8>) { if (0..N).contains(&x) && (0..N).contains(&y) { self.0.put_pixel(x as u32, y as u32, c); } }
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgb<u8>) { for j in y..y + h { for i in x..x + w { self.px(i, j, c); } } }
    fn disc(&mut self, cx: f32, cy: f32, r: f32, c: Rgb<u8>) {
        for y in 0..N { for x in 0..N { if ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt() <= r { self.px(x, y, c); } } }
    }
    fn ring(&mut self, cx: f32, cy: f32, r: f32, w: f32, c: Rgb<u8>) {
        for y in 0..N { for x in 0..N { let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt(); if d <= r && d >= r - w { self.px(x, y, c); } } }
    }
    fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, w: f32, c: Rgb<u8>) {
        let steps = ((x1 - x0).abs().max((y1 - y0).abs()) * 2.0) as i32 + 1;
        for k in 0..=steps { let t = k as f32 / steps as f32; self.disc(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, w / 2.0, c); }
    }
}

/// `key` is "nd104:<name>" or "nd104:<name>:hl" (the selected row). Icons sit straight on the row's own
/// colour, so they show without a box, like Spotify's own line icons.
pub fn draw(key: &str) -> Option<DynamicImage> {
    let name = key.strip_prefix("nd104:")?;
    let (name, hl) = match name.strip_suffix(":hl") { Some(n) => (n, true), None => (name, false) };
    // drawn on black, shrunk to the screen's 40 px, then the background becomes pure green, which the screen shows
    // as see-through: one icon fits every row colour (edges stay dark, never green fringes)
    let _ = hl;
    let bg = Rgb([0, 0, 0]);
    let mut c = C(RgbImage::from_pixel(N as u32, N as u32, bg));
    let ink = WHITE;
    let w = 7.0;                                         // stroke (about 3 px once shrunk to the 40 px slot)
    let outline = |c: &mut C, x0: f32, y0: f32, x1: f32, y1: f32| {
        c.line(x0, y0, x1, y0, w, ink); c.line(x1, y0, x1, y1, w, ink); c.line(x1, y1, x0, y1, w, ink); c.line(x0, y1, x0, y0, w, ink);
    };
    match name {
        "search" => { c.ring(42.0, 42.0, 24.0, w, ink); c.line(60.0, 60.0, 76.0, 76.0, w + 1.0, ink); }
        "back" => { c.line(60.0, 22.0, 34.0, 48.0, w + 1.0, ink); c.line(34.0, 48.0, 60.0, 74.0, w + 1.0, ink); }
        "build" => { c.ring(48.0, 48.0, 34.0, w, ink); c.line(48.0, 32.0, 48.0, 64.0, w, ink); c.line(32.0, 48.0, 64.0, 48.0, w, ink); }
        "connect" => {                                   // a speaker with a phone in front: "devices"
            outline(&mut c, 40.0, 16.0, 78.0, 80.0); c.ring(59.0, 58.0, 11.0, w - 1.0, ink); c.disc(59.0, 31.0, 4.0, ink);
            c.rect(14, 34, 30, 50, bg); outline(&mut c, 18.0, 38.0, 40.0, 80.0);
        }
        n if n.starts_with("dev:") => match &n[4..] {
            "computer" => { outline(&mut c, 14.0, 22.0, 82.0, 64.0); c.line(48.0, 64.0, 48.0, 76.0, w, ink); c.line(30.0, 78.0, 66.0, 78.0, w, ink); }
            "smartphone" | "tablet" => { outline(&mut c, 30.0, 12.0, 66.0, 84.0); c.line(44.0, 74.0, 52.0, 74.0, w - 2.0, ink); }
            "tv" | "castvideo" | "stb" => { outline(&mut c, 10.0, 20.0, 86.0, 66.0); c.line(30.0, 78.0, 66.0, 78.0, w, ink); }
            "automobile" => { c.line(14.0, 52.0, 82.0, 52.0, w, ink); outline(&mut c, 14.0, 52.0, 82.0, 68.0); c.line(26.0, 52.0, 34.0, 34.0, w, ink); c.line(34.0, 34.0, 62.0, 34.0, w, ink); c.line(62.0, 34.0, 70.0, 52.0, w, ink); }
            "gameconsole" => { outline(&mut c, 14.0, 34.0, 82.0, 66.0); c.line(26.0, 50.0, 40.0, 50.0, w - 1.0, ink); c.line(33.0, 43.0, 33.0, 57.0, w - 1.0, ink); c.disc(64.0, 46.0, 4.0, ink); c.disc(70.0, 55.0, 4.0, ink); }
            _ => { outline(&mut c, 28.0, 12.0, 68.0, 84.0); c.ring(48.0, 58.0, 13.0, w - 1.0, ink); c.disc(48.0, 28.0, 5.0, ink); }
        },
        _ => return None,
    }
    let _ = GREEN;
    let small = image::imageops::resize(&c.0, 40, 40, image::imageops::FilterType::Triangle);
    let mut out = RgbImage::new(40, 40);
    for (x, y, p) in small.enumerate_pixels() {
        let a = p[0].max(p[1]).max(p[2]);
        out.put_pixel(x, y, if a < 70 { Rgb([0, 255, 0]) } else { *p });
    }
    Some(DynamicImage::ImageRgb8(out))
}

/// The tile key for a Spotify Connect device type ("Computer", "Smartphone", "Speaker"...).
pub fn device_key(kind: &str) -> String { format!("nd104:dev:{}", kind.to_lowercase()) }

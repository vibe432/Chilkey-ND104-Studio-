//! Fish-tank pictures: cut from the tank design sheets (tools/tank_assets.py), bundled into the program.
//! Magenta = see-through. Fish face right; the screen mirrors them when they swim left.
use image::{Rgb, RgbImage};

include!(concat!(env!("OUT_DIR"), "/tank_assets.rs"));

pub const KEY: Rgb<u8> = Rgb([255, 0, 255]);

/// A small pearl (the design sheets have none on its own).
fn pearl() -> RgbImage {
    let mut im = RgbImage::from_pixel(7, 6, KEY);
    let px = |im: &mut RgbImage, x: u32, y: u32, c: [u8; 3]| im.put_pixel(x, y, Rgb(c));
    for (x, y) in [(2, 1), (3, 1), (4, 1), (1, 2), (2, 2), (3, 2), (4, 2), (5, 2), (1, 3), (2, 3), (3, 3), (4, 3), (5, 3), (2, 4), (3, 4), (4, 4)] {
        px(&mut im, x, y, [236, 232, 248]);
    }
    px(&mut im, 2, 2, [255, 255, 255]);
    for x in 1..6 { px(&mut im, x, 5, [150, 120, 180]); }
    im
}

pub fn has(name: &str) -> bool { name == "pearl" || TANK_ASSETS.iter().any(|(n, _)| *n == name) }

/// A fish in a rare colour: "neon@2" is a Golden neon (see tank::MORPHS). The picture is recoloured: each pixel keeps
/// its lightness and shading, the colour changes (Rainbow: bands of colour from nose to tail).
fn recolour(im: RgbImage, morph: u8) -> RgbImage {
    let mut out = im.clone();
    let w = im.width().max(1);
    for (x, _y, px) in out.enumerate_pixels_mut() {
        if *px == KEY { continue; }
        let [r, g, b] = px.0;
        let (r, g, b) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
        let l = 0.3 * r + 0.59 * g + 0.11 * b;                       // lightness (shading and outline survive)
        let tint = |c: [f32; 3], amount: f32, light: f32| -> [u8; 3] {
            let mut o = [0u8; 3];
            for k in 0..3 { let base = [r, g, b][k] * (1.0 - amount) + c[k] * l * 1.6 * amount; o[k] = ((base * light).clamp(0.0, 1.0) * 255.0) as u8; }
            o
        };
        let c = match morph {
            1 => tint([1.0, 0.85, 0.95], 0.55, 1.15),                    // Pastel
            2 => tint([1.0, 0.78, 0.25], 0.85, 1.1),                     // Golden
            3 => { let v = (l * 1.35 + 0.15).min(1.0); [(v * 255.0) as u8, (v * 238.0) as u8, (v * 240.0) as u8] }   // Albino
            4 => tint([0.25, 0.3, 0.75], 0.8, 0.8),                      // Midnight
            5 => tint([0.95, 0.2, 0.25], 0.85, 1.05),                    // Ruby
            6 => tint([0.2, 0.85, 0.45], 0.85, 1.0),                     // Emerald
            _ => {                                                         // Rainbow
                let bands = [[1.0, 0.3, 0.3], [1.0, 0.7, 0.2], [0.95, 0.95, 0.3], [0.3, 0.9, 0.4], [0.3, 0.6, 1.0], [0.7, 0.4, 1.0]];
                tint(bands[(x * 6 / w) as usize % 6], 0.9, 1.15)
            }
        };
        *px = Rgb(if c == [255, 0, 255] { [254, 0, 254] } else { c });
    }
    out
}

/// The picture called `name` (fish key, fish key@colour, item key, coin1/coin5/coin10, flakes, pearl).
pub fn picture(name: &str) -> RgbImage {
    if name == "pearl" { return pearl(); }
    if let Some((key, m)) = name.split_once('@') {
        let morph: u8 = m.parse().unwrap_or(0);
        return recolour(picture(key), morph);
    }
    TANK_ASSETS.iter().find(|(n, _)| *n == name).and_then(|(_, b)| image::load_from_memory(b).ok()).map(|i| i.to_rgb8())
        .unwrap_or_else(|| RgbImage::from_pixel(4, 4, KEY))
}

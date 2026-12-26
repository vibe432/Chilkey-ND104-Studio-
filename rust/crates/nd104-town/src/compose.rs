//! Putting a room together from pictures, the way the screen will: floor tiles, then walls and furniture back to
//! front, each picture placed by its world origin. Used for previews on the PC.
use crate::raster::{Sprite, HALF_H, HALF_W};

pub struct Canvas { pub w: u32, pub h: u32, pub px: Vec<[f32; 3]> }
impl Canvas {
    pub fn new(w: u32, h: u32, bg: u32) -> Canvas {
        let c = [((bg >> 16) & 255) as f32 / 255.0, ((bg >> 8) & 255) as f32 / 255.0, (bg & 255) as f32 / 255.0];
        Canvas { w, h, px: vec![c; (w * h) as usize] }
    }
    /// draw a sprite with its world origin at screen (sx, sy)
    pub fn blit(&mut self, s: &Sprite, sx: i32, sy: i32) {
        let (x0, y0) = (sx - s.ox, sy - s.oy);
        for y in 0..s.h as i32 { for x in 0..s.w as i32 {
            let (cx, cy) = (x0 + x, y0 + y);
            if cx < 0 || cy < 0 || cx >= self.w as i32 || cy >= self.h as i32 { continue; }
            let p = s.px[(y as u32 * s.w + x as u32) as usize];
            if p[3] == 0 { continue; }
            let a = p[3] as f32 / 255.0;
            let d = &mut self.px[(cy as u32 * self.w + cx as u32) as usize];
            for k in 0..3 { d[k] = d[k] * (1.0 - a) + p[k] as f32 / 255.0 * a; }
        } }
    }
    pub fn rgb(&self) -> Vec<u8> {
        let mut v = Vec::with_capacity((self.w * self.h * 3) as usize);
        for p in &self.px { for k in 0..3 { v.push((p[k].clamp(0.0, 1.0) * 255.0 + 0.5) as u8); } }
        v
    }
    pub fn save(&self, path: &str, scale: u32) -> anyhow::Result<()> {
        let rgb = self.rgb();
        let img = image::RgbImage::from_fn(self.w * scale, self.h * scale, |x, y| {
            let i = (((y / scale) * self.w + x / scale) * 3) as usize; image::Rgb([rgb[i], rgb[i + 1], rgb[i + 2]])
        });
        img.save(path)?;
        Ok(())
    }
}

/// screen position of tile corner (tx, ty) given where tile (0,0)'s corner is
pub fn tile_px(cam: (i32, i32), tx: f32, ty: f32) -> (i32, i32) {
    (cam.0 + ((tx - ty) * HALF_W).round() as i32, cam.1 + ((tx + ty) * HALF_H).round() as i32)
}

pub fn save_sprite(s: &Sprite, path: &str) -> anyhow::Result<()> {
    let img = image::RgbaImage::from_fn(s.w, s.h, |x, y| image::Rgba(s.px[(y * s.w + x) as usize]));
    img.save(path)?;
    Ok(())
}

//! Materials: colour worked out per pixel from the world position and the surface normal (procedural textures),
//! then lit. Colours are given as sRGB hex and lit in linear light.

use crate::raster::{v3, V3};

#[derive(Clone, Copy, Debug)]
pub enum Pat {
    Plain,
    /// wood: grain running along the axis (0 x, 1 y, 2 z), ring spacing
    Wood(u8, f32),
    /// woven fabric / upholstery
    Fabric,
    /// floor or wall tiles of this size (tiles), grout colour
    Tiles(f32, u32),
    /// floor boards running along x, board width
    Boards(f32),
    /// carpet: fine fuzz
    Carpet,
    /// polished metal / enamel: strong highlight
    Shiny,
    /// wallpaper stripes (width) in a second colour
    Stripes(f32, u32),
    /// wallpaper small dots / flowers in a second colour
    Dots(f32, u32),
    /// grass / leaves
    Leaf,
    /// glowing (screens, lamp shades): not darkened by shade
    Glow,
    /// skin: soft, a little light scattering
    Skin,
    /// bricks (exterior walls, fireplaces), mortar colour
    Brick(u32),
    /// shingles / roof tiles
    Shingle,
    /// asphalt / concrete
    Rough,
}

#[derive(Clone, Copy, Debug)]
pub struct Mat { pub c: u32, pub c2: u32, pub pat: Pat }
pub const fn mat(c: u32, pat: Pat) -> Mat { Mat { c, c2: 0, pat } }
pub const fn mat2(c: u32, c2: u32, pat: Pat) -> Mat { Mat { c, c2, pat } }
impl Mat {
    pub fn two_sided(&self) -> bool { false }
}

fn lin(c: u32) -> [f32; 3] {
    let f = |v: u32| ((v & 255) as f32 / 255.0).powf(2.2);
    [f(c >> 16), f(c >> 8), f(c)]
}
fn mixc(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] { [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t] }
fn mulc(a: [f32; 3], k: f32) -> [f32; 3] { [a[0] * k, a[1] * k, a[2] * k] }

fn hash3(x: i32, y: i32, z: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6b343) ^ (y as u32).wrapping_mul(0xd8163841) ^ (z as u32).wrapping_mul(0xcb1ab31f);
    h ^= h >> 13; h = h.wrapping_mul(0x5bd1e995); h ^= h >> 15;
    (h & 0xffffff) as f32 / 16777215.0
}
/// smooth value noise, 0..1
pub fn noise(p: V3) -> f32 {
    let (xi, yi, zi) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
    let (fx, fy, fz) = (p.x - p.x.floor(), p.y - p.y.floor(), p.z - p.z.floor());
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v, w) = (s(fx), s(fy), s(fz));
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let c = |dx, dy, dz| hash3(xi + dx, yi + dy, zi + dz);
    l(l(l(c(0, 0, 0), c(1, 0, 0), u), l(c(0, 1, 0), c(1, 1, 0), u), v),
      l(l(c(0, 0, 1), c(1, 0, 1), u), l(c(0, 1, 1), c(1, 1, 1), u), v), w)
}
fn fbm(p: V3) -> f32 { noise(p) * 0.5 + noise(p * 2.03) * 0.25 + noise(p * 4.01) * 0.125 + noise(p * 8.05) * 0.0625 }

/// the surface colour before lighting, and how shiny it is (0..1)
fn albedo(m: &Mat, p: V3, n: V3) -> ([f32; 3], f32) {
    let base = lin(m.c);
    match m.pat {
        Pat::Plain => (base, 0.05),
        Pat::Wood(axis, ring) => {
            let (a, b, c) = match axis { 0 => (p.y, p.z, p.x), 1 => (p.x, p.z, p.y), _ => (p.x, p.y, p.z) };
            let warp = fbm(v3(a * 3.0, b * 3.0, c * 0.6)) * 2.0;
            let rings = ((a * a + b * b).sqrt() / ring + warp).fract();
            let streak = fbm(v3(a * 40.0, b * 40.0, c * 1.5));
            let t = (rings * 0.6 + streak * 0.4).clamp(0.0, 1.0);
            (mixc(mulc(base, 0.72), mulc(base, 1.12), t), 0.18)
        }
        Pat::Fabric => {
            let s = 26.0;
            let weave = ((p.x * s).sin() * (p.y * s).sin() * (p.z * s).sin()).abs();
            let fuzz = fbm(p * 30.0);
            (mulc(base, 0.86 + weave * 0.08 + fuzz * 0.12), 0.02)
        }
        Pat::Tiles(size, grout) => {
            let (u, v) = if n.z.abs() > 0.7 { (p.x, p.y) } else if n.x.abs() > n.y.abs() { (p.y, p.z) } else { (p.x, p.z) };
            let (fu, fv) = ((u / size).fract(), (v / size).fract());
            let g = 0.06;
            if fu < g || fv < g { (lin(grout), 0.05) }
            else {
                let cell = hash3((u / size).floor() as i32, (v / size).floor() as i32, 7);
                (mulc(base, 0.93 + cell * 0.12), 0.45)
            }
        }
        Pat::Boards(wd) => {
            let row = (p.y / wd).floor();
            let off = hash3(row as i32, 3, 1) * 1.7;
            let along = p.x + off;
            let seam = (p.y / wd).fract() < 0.07 || (along / 1.3).fract() < 0.015;
            let tone = 0.85 + hash3(row as i32, (along / 1.3).floor() as i32, 5) * 0.25;
            let grain = fbm(v3(along * 2.5, p.y * 45.0, 0.0));
            if seam { (mulc(base, 0.55), 0.1) } else { (mulc(base, tone * (0.85 + grain * 0.3)), 0.28) }
        }
        Pat::Carpet => (mulc(base, 0.88 + fbm(p * 60.0) * 0.22), 0.0),
        Pat::Shiny => (base, 0.8),
        Pat::Stripes(wd, c2) => {
            let u = if n.x.abs() > n.y.abs() { p.y } else { p.x };
            let t = (u / wd).fract();
            let c = if t < 0.5 { base } else { lin(c2) };
            (mulc(c, 0.96 + fbm(p * 50.0) * 0.06), 0.05)
        }
        Pat::Dots(sp, c2) => {
            let u = if n.x.abs() > n.y.abs() { p.y } else { p.x };
            let (fu, fv) = ((u / sp).fract() - 0.5, (p.z / sp + if ((u / sp).floor() as i32) & 1 == 1 { 0.5 } else { 0.0 }).fract() - 0.5);
            let d = (fu * fu + fv * fv).sqrt();
            (if d < 0.16 { lin(c2) } else { mulc(base, 0.97 + fbm(p * 40.0) * 0.05) }, 0.05)
        }
        Pat::Leaf => {
            let k = fbm(p * 14.0);
            (mixc(mulc(base, 0.55), mulc(base, 1.25), k), 0.08)
        }
        Pat::Glow => (base, 0.0),
        Pat::Skin => (base, 0.12),
        Pat::Brick(mortar) => {
            let u = if n.x.abs() > n.y.abs() { p.y } else { p.x };
            let row = (p.z / 0.12).floor();
            let uu = u / 0.26 + if (row as i32) & 1 == 1 { 0.5 } else { 0.0 };
            if (p.z / 0.12).fract() < 0.14 || uu.fract() < 0.06 { (lin(mortar), 0.0) }
            else { (mulc(base, 0.82 + hash3(uu.floor() as i32, row as i32, 2) * 0.3), 0.05) }
        }
        Pat::Shingle => {
            let row = (p.z / 0.09).floor();
            let u = (p.x + p.y) / 0.18 + if (row as i32) & 1 == 1 { 0.5 } else { 0.0 };
            let edge = (p.z / 0.09).fract();
            (mulc(base, 0.7 + edge * 0.35 + hash3(u.floor() as i32, row as i32, 9) * 0.15), 0.05)
        }
        Pat::Rough => (mulc(base, 0.85 + fbm(p * 25.0) * 0.3), 0.03),
    }
}

/// lit colour (linear light) at a point
pub fn shade(m: &Mat, p: V3, n: V3, l: V3) -> [f32; 3] {
    let (a, shine) = albedo(m, p, n);
    if let Pat::Glow = m.pat { return a; }
    let ndl = n.dot(l);
    let wrap = if let Pat::Skin | Pat::Fabric = m.pat { 0.35 } else { 0.15 };
    let diff = ((ndl + wrap) / (1.0 + wrap)).max(0.0);
    // sky light from above, a little bounce from the floor
    let sky = 0.32 + 0.18 * n.z.max(0.0);
    let ground_ao = 0.72 + 0.28 * (p.z / 0.45).clamp(0.0, 1.0);    // darker where things meet the floor
    let mut c = mulc(a, (sky + diff * 0.85) * ground_ao);
    if shine > 0.0 {
        let view = v3(0.612_372, 0.612_372, 0.5);
        let h = (l + view).norm();
        let s = n.dot(h).max(0.0).powf(8.0 + shine * 60.0) * shine * 0.9;
        c = [c[0] + s, c[1] + s, c[2] + s];
    }
    c
}

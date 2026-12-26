//! A small software renderer for Tiny Town's art. Orthographic camera at 30 degrees elevation looking down the
//! (-1,-1) diagonal: true 2:1 dimetric, so a 1x1 tile is a 32x16 px diamond and 1 unit of height is ~19.6 px.
//! World: x runs to the screen's lower right, y to the lower left, z up; units are tiles.
//! Everything is rendered `ss` times larger and averaged down, which gives smooth edges and soft alpha.

use crate::mat::{shade, Mat};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3 { pub x: f32, pub y: f32, pub z: f32 }
pub const fn v3(x: f32, y: f32, z: f32) -> V3 { V3 { x, y, z } }
impl std::ops::Add for V3 { type Output = V3; fn add(self, o: V3) -> V3 { v3(self.x + o.x, self.y + o.y, self.z + o.z) } }
impl std::ops::Sub for V3 { type Output = V3; fn sub(self, o: V3) -> V3 { v3(self.x - o.x, self.y - o.y, self.z - o.z) } }
impl std::ops::Mul<f32> for V3 { type Output = V3; fn mul(self, k: f32) -> V3 { v3(self.x * k, self.y * k, self.z * k) } }
impl V3 {
    pub fn dot(self, o: V3) -> f32 { self.x * o.x + self.y * o.y + self.z * o.z }
    pub fn cross(self, o: V3) -> V3 { v3(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x) }
    pub fn len(self) -> f32 { self.dot(self).sqrt() }
    pub fn norm(self) -> V3 { let l = self.len(); if l > 0.0 { self * (1.0 / l) } else { self } }
}

pub const HALF_W: f32 = 16.0;                 // px per tile step, horizontally
pub const HALF_H: f32 = 8.0;                  // px per tile step, vertically
pub const Z_PX: f32 = 19.595918;              // px per unit of height (cos 30 * 16 * sqrt 2)

/// screen position (1x pixels, origin = world origin) and depth (bigger = nearer the viewer)
pub fn project(p: V3) -> (f32, f32, f32) {
    ((p.x - p.y) * HALF_W, (p.x + p.y) * HALF_H - p.z * Z_PX, (p.x + p.y) * 0.612_372 + p.z * 0.5)
}

#[derive(Clone, Copy)]
pub struct Vert { pub p: V3, pub n: V3 }
#[derive(Clone)]
pub struct Tri { pub v: [Vert; 3], pub mat: Mat }

#[derive(Clone, Default)]
pub struct Mesh { pub tris: Vec<Tri> }
impl Mesh {
    pub fn add(&mut self, other: Mesh) { self.tris.extend(other.tris); }
    pub fn tri(&mut self, a: V3, b: V3, c: V3, mat: Mat) {
        let n = (b - a).cross(c - a).norm();
        self.tris.push(Tri { v: [Vert { p: a, n }, Vert { p: b, n }, Vert { p: c, n }], mat });
    }
    pub fn tri_n(&mut self, v: [Vert; 3], mat: Mat) { self.tris.push(Tri { v, mat }); }
    /// flat triangle whose normal is made to point away from `inside`
    pub fn tri_out(&mut self, a: V3, b: V3, c: V3, inside: V3, mat: Mat) {
        let mut n = (b - a).cross(c - a).norm();
        if n.dot((a + b + c) * (1.0 / 3.0) - inside) < 0.0 { n = n * -1.0; }
        self.tris.push(Tri { v: [Vert { p: a, n }, Vert { p: b, n }, Vert { p: c, n }], mat });
    }
    pub fn quad_out(&mut self, a: V3, b: V3, c: V3, d: V3, inside: V3, mat: Mat) { self.tri_out(a, b, c, inside, mat); self.tri_out(a, c, d, inside, mat); }
    /// quad a b c d (counter-clockwise seen from outside)
    pub fn quad(&mut self, a: V3, b: V3, c: V3, d: V3, mat: Mat) { self.tri(a, b, c, mat); self.tri(a, c, d, mat); }
    pub fn map(mut self, f: impl Fn(V3) -> V3, fnorm: impl Fn(V3) -> V3) -> Mesh {
        for t in &mut self.tris { for v in &mut t.v { v.p = f(v.p); v.n = fnorm(v.n).norm(); } }
        self
    }
    pub fn translate(self, d: V3) -> Mesh { self.map(|p| p + d, |n| n) }
    /// turn by quarter turns (counter-clockwise seen from above) around (cx, cy)
    pub fn rotate_q(self, q: u32, cx: f32, cy: f32) -> Mesh {
        let r = move |p: V3| { let (mut x, mut y) = (p.x - cx, p.y - cy); for _ in 0..q % 4 { let t = x; x = -y; y = t; } v3(x + cx, y + cy, p.z) };
        let rn = move |n: V3| { let (mut x, mut y) = (n.x, n.y); for _ in 0..q % 4 { let t = x; x = -y; y = t; } v3(x, y, n.z) };
        self.map(r, rn)
    }
    pub fn bounds(&self) -> (V3, V3) {
        let mut lo = v3(f32::MAX, f32::MAX, f32::MAX); let mut hi = v3(f32::MIN, f32::MIN, f32::MIN);
        for t in &self.tris { for v in &t.v { lo = v3(lo.x.min(v.p.x), lo.y.min(v.p.y), lo.z.min(v.p.z)); hi = v3(hi.x.max(v.p.x), hi.y.max(v.p.y), hi.z.max(v.p.z)); } }
        (lo, hi)
    }
}

/// A rendered picture: straight-alpha RGBA, and where the world origin falls in it.
#[derive(Clone)]
pub struct Sprite { pub w: u32, pub h: u32, pub ox: i32, pub oy: i32, pub px: Vec<[u8; 4]> }
impl Sprite {
    pub fn get(&self, x: i32, y: i32) -> [u8; 4] {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 { [0; 4] } else { self.px[(y as u32 * self.w + x as u32) as usize] }
    }
}

pub struct Opts {
    pub ss: u32,
    /// soft shadow on the floor (z = 0) under the object
    pub shadow: f32,
    /// floor tiles: no edge smoothing (neighbouring tiles must meet without seams)
    pub hard_edges: bool,
}
impl Default for Opts { fn default() -> Self { Opts { ss: 4, shadow: 0.45, hard_edges: false } } }

/// where the light comes from (upper left, a little in front): the camera-left faces are lit, the right ones in shade
pub fn light_dir() -> V3 { v3(-0.35, 0.55, 0.78).norm() }

pub fn render(mesh: &Mesh, o: &Opts) -> Sprite {
    let ss = o.ss as f32;
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for t in &mesh.tris { for v in &t.v { let (x, y, _) = project(v.p); x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x); y1 = y1.max(y); } }
    // room for the shadow, which falls away from the light along the floor
    let pad = if o.shadow > 0.0 { 14.0 } else { 1.0 };
    let (bx0, by0) = ((x0 - pad).floor(), (y0 - 1.0).floor());
    let (bx1, by1) = ((x1 + pad).ceil(), (y1 + pad * 0.6).ceil());
    let (w, h) = ((bx1 - bx0) as usize, (by1 - by0) as usize);
    let (sw, sh) = (w * o.ss as usize, h * o.ss as usize);
    let mut depth = vec![f32::MIN; sw * sh];
    let mut col = vec![[0f32; 3]; sw * sh];
    let l = light_dir();
    for t in &mesh.tris {
        let p: Vec<(f32, f32, f32)> = t.v.iter().map(|v| { let (x, y, d) = project(v.p); ((x - bx0) * ss, (y - by0) * ss, d) }).collect();
        let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (p[1].1 - p[0].1);
        if area.abs() < 1e-6 { continue; }
        let minx = p.iter().map(|q| q.0).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
        let maxx = (p.iter().map(|q| q.0).fold(f32::MIN, f32::max).ceil() as usize).min(sw.saturating_sub(1));
        let miny = p.iter().map(|q| q.1).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
        let maxy = (p.iter().map(|q| q.1).fold(f32::MIN, f32::max).ceil() as usize).min(sh.saturating_sub(1));
        for yy in miny..=maxy {
            for xx in minx..=maxx {
                let (fx, fy) = (xx as f32 + 0.5, yy as f32 + 0.5);
                let w0 = ((p[1].0 - fx) * (p[2].1 - fy) - (p[2].0 - fx) * (p[1].1 - fy)) / area;
                let w1 = ((p[2].0 - fx) * (p[0].1 - fy) - (p[0].0 - fx) * (p[2].1 - fy)) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < -1e-5 || w1 < -1e-5 || w2 < -1e-5 { continue; }
                let d = w0 * p[0].2 + w1 * p[1].2 + w2 * p[2].2;
                let i = yy * sw + xx;
                if d <= depth[i] { continue; }
                depth[i] = d;
                let wp = t.v[0].p * w0 + t.v[1].p * w1 + t.v[2].p * w2;
                let n = (t.v[0].n * w0 + t.v[1].n * w1 + t.v[2].n * w2).norm();
                col[i] = shade(&t.mat, wp, n, l);
            }
        }
    }
    // floor shadow: the mesh squashed onto z = 0 along the light, as a coverage mask, blurred
    let mut shadow = vec![0f32; sw * sh];
    if o.shadow > 0.0 {
        let k = 1.0 / l.z;
        for t in &mesh.tris {
            let p: Vec<(f32, f32)> = t.v.iter().map(|v| {
                let q = v3(v.p.x - l.x * v.p.z * k, v.p.y - l.y * v.p.z * k, 0.0);
                let (x, y, _) = project(q); ((x - bx0) * ss, (y - by0) * ss)
            }).collect();
            let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (p[1].1 - p[0].1);
            if area.abs() < 1e-6 { continue; }
            let minx = p.iter().map(|q| q.0).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
            let maxx = (p.iter().map(|q| q.0).fold(f32::MIN, f32::max).ceil() as usize).min(sw.saturating_sub(1));
            let miny = p.iter().map(|q| q.1).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
            let maxy = (p.iter().map(|q| q.1).fold(f32::MIN, f32::max).ceil() as usize).min(sh.saturating_sub(1));
            for yy in miny..=maxy { for xx in minx..=maxx {
                let (fx, fy) = (xx as f32 + 0.5, yy as f32 + 0.5);
                let w0 = ((p[1].0 - fx) * (p[2].1 - fy) - (p[2].0 - fx) * (p[1].1 - fy)) / area;
                let w1 = ((p[2].0 - fx) * (p[0].1 - fy) - (p[0].0 - fx) * (p[2].1 - fy)) / area;
                if w0 < 0.0 || w1 < 0.0 || w0 + w1 > 1.0 { continue; }
                shadow[yy * sw + xx] = 1.0;
            } }
        }
        let r = (2.0 * ss) as isize;
        shadow = blur(&shadow, sw, sh, r);
        shadow = blur(&shadow, sw, sh, r);
    }
    // average down
    let mut out = vec![[0u8; 4]; w * h];
    let n = (o.ss * o.ss) as f32;
    for y in 0..h { for x in 0..w {
        let (mut c, mut cov, mut sh_sum) = ([0f32; 3], 0f32, 0f32);
        for j in 0..o.ss as usize { for i in 0..o.ss as usize {
            let k = (y * o.ss as usize + j) * sw + x * o.ss as usize + i;
            if depth[k] > f32::MIN { c[0] += col[k][0]; c[1] += col[k][1]; c[2] += col[k][2]; cov += 1.0; }
            else { sh_sum += shadow[k]; }
        } }
        let a_obj = cov / n;
        let a_sh = (sh_sum / n) * o.shadow;
        let (mut r, mut g, mut b, mut a);
        if cov > 0.0 { r = c[0] / cov; g = c[1] / cov; b = c[2] / cov; } else { r = 0.0; g = 0.0; b = 0.0; }
        if o.hard_edges { a = if cov * 2.0 >= n { 1.0 } else { 0.0 }; }
        else {
            // object over its own shadow (shadow colour: near black, a little blue)
            a = a_obj + a_sh * (1.0 - a_obj);
            if a > 0.0 {
                let ks = a_sh * (1.0 - a_obj) / a; let ko = a_obj / a;
                r = r * ko + 0.02 * ks; g = g * ko + 0.02 * ks; b = b * ko + 0.06 * ks;
            }
        }
        let q = |v: f32| (v.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0 + 0.5) as u8;
        out[y * w + x] = if a <= 0.0 { [0; 4] } else { [q(r), q(g), q(b), (a.clamp(0.0, 1.0) * 255.0 + 0.5) as u8] };
    } }
    Sprite { w: w as u32, h: h as u32, ox: -bx0 as i32, oy: -by0 as i32, px: out }
}

fn blur(src: &[f32], w: usize, h: usize, r: isize) -> Vec<f32> {
    let mut tmp = vec![0f32; w * h];
    let mut out = vec![0f32; w * h];
    let k = (2 * r + 1) as f32;
    for y in 0..h { for x in 0..w {
        let mut s = 0.0; for d in -r..=r { let xx = x as isize + d; if xx >= 0 && (xx as usize) < w { s += src[y * w + xx as usize]; } }
        tmp[y * w + x] = s / k;
    } }
    for y in 0..h { for x in 0..w {
        let mut s = 0.0; for d in -r..=r { let yy = y as isize + d; if yy >= 0 && (yy as usize) < h { s += tmp[yy as usize * w + x]; } }
        out[y * w + x] = s / k;
    } }
    out
}

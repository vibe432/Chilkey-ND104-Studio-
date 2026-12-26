//! Building blocks for models: boxes, rounded boxes (cushions, soft edges), cylinders / cones, ellipsoids.
use crate::mat::Mat;
use crate::raster::{v3, Mesh, Vert, V3};

/// plain box, flat faces
pub fn cuboid(lo: V3, hi: V3, m: Mat) -> Mesh {
    let mut s = Mesh::default();
    let (a, b) = (lo, hi);
    let ctr = (lo + hi) * 0.5;
    let p = |x: f32, y: f32, z: f32| v3(x, y, z);
    s.quad_out(p(a.x, a.y, b.z), p(a.x, b.y, b.z), p(b.x, b.y, b.z), p(b.x, a.y, b.z), ctr, m);   // top
    s.quad_out(p(a.x, a.y, a.z), p(b.x, a.y, a.z), p(b.x, b.y, a.z), p(a.x, b.y, a.z), ctr, m);   // bottom
    s.quad(p(b.x, a.y, a.z), p(b.x, a.y, b.z), p(b.x, b.y, b.z), p(b.x, b.y, a.z), m);   // +x
    s.quad_out(p(a.x, a.y, a.z), p(a.x, b.y, a.z), p(a.x, b.y, b.z), p(a.x, a.y, b.z), ctr, m);   // -x
    s.quad_out(p(a.x, b.y, a.z), p(b.x, b.y, a.z), p(b.x, b.y, b.z), p(a.x, b.y, b.z), ctr, m);   // +y
    s.quad_out(p(a.x, a.y, a.z), p(a.x, a.y, b.z), p(b.x, a.y, b.z), p(b.x, a.y, a.z), ctr, m);   // -y
    s
}

/// box with rounded edges and corners of radius r (smooth normals)
pub fn rbox(lo: V3, hi: V3, r: f32, m: Mat) -> Mesh {
    let r = r.min((hi.x - lo.x) / 2.0).min((hi.y - lo.y) / 2.0).min((hi.z - lo.z) / 2.0);
    let (ilo, ihi) = (lo + v3(r, r, r), hi - v3(r, r, r));
    let n = 7usize;
    let mut s = Mesh::default();
    // each face of the outer box as an n x n grid, every point pulled onto the rounded surface
    let faces: [(V3, V3, V3); 6] = [
        (v3(lo.x, lo.y, hi.z), v3(hi.x - lo.x, 0.0, 0.0), v3(0.0, hi.y - lo.y, 0.0)),      // top
        (v3(lo.x, lo.y, lo.z), v3(0.0, hi.y - lo.y, 0.0), v3(hi.x - lo.x, 0.0, 0.0)),      // bottom
        (v3(hi.x, lo.y, lo.z), v3(0.0, hi.y - lo.y, 0.0), v3(0.0, 0.0, hi.z - lo.z)),      // +x
        (v3(lo.x, lo.y, lo.z), v3(0.0, 0.0, hi.z - lo.z), v3(0.0, hi.y - lo.y, 0.0)),      // -x
        (v3(lo.x, hi.y, lo.z), v3(0.0, 0.0, hi.z - lo.z), v3(hi.x - lo.x, 0.0, 0.0)),      // +y
        (v3(lo.x, lo.y, lo.z), v3(hi.x - lo.x, 0.0, 0.0), v3(0.0, 0.0, hi.z - lo.z)),      // -y
    ];
    let pull = |q: V3| -> Vert {
        let c = v3(q.x.clamp(ilo.x, ihi.x), q.y.clamp(ilo.y, ihi.y), q.z.clamp(ilo.z, ihi.z));
        let d = q - c;
        let nn = if d.len() > 1e-6 { d.norm() } else { v3(0.0, 0.0, 1.0) };
        Vert { p: c + nn * r, n: nn }
    };
    // grid spacing denser near the edges, where the rounding happens
    let t = |i: usize| { let u = i as f32 / n as f32; 0.5 - 0.5 * (std::f32::consts::PI * u).cos() };
    for (o, du, dv) in faces {
        for j in 0..n { for i in 0..n {
            let q = |a: usize, b: usize| pull(o + du * t(a) + dv * t(b));
            let (a, b, c, d) = (q(i, j), q(i + 1, j), q(i + 1, j + 1), q(i, j + 1));
            s.tri_n([a, b, c], m); s.tri_n([a, c, d], m);
        } }
    }
    s
}

/// upright cylinder or cone (r0 at the bottom, r1 at the top), with caps
pub fn cyl(cx: f32, cy: f32, r0: f32, r1: f32, z0: f32, z1: f32, m: Mat) -> Mesh {
    let seg = 24;
    let mut s = Mesh::default();
    let slope = (r0 - r1) / (z1 - z0);
    for i in 0..seg {
        let a0 = i as f32 / seg as f32 * std::f32::consts::TAU;
        let a1 = (i + 1) as f32 / seg as f32 * std::f32::consts::TAU;
        let (c0, s0, c1, s1) = (a0.cos(), a0.sin(), a1.cos(), a1.sin());
        let n0 = v3(c0, s0, slope).norm(); let n1 = v3(c1, s1, slope).norm();
        let b0 = v3(cx + c0 * r0, cy + s0 * r0, z0); let b1 = v3(cx + c1 * r0, cy + s1 * r0, z0);
        let t0 = v3(cx + c0 * r1, cy + s0 * r1, z1); let t1 = v3(cx + c1 * r1, cy + s1 * r1, z1);
        s.tri_n([Vert { p: b0, n: n0 }, Vert { p: b1, n: n1 }, Vert { p: t1, n: n1 }], m);
        s.tri_n([Vert { p: b0, n: n0 }, Vert { p: t1, n: n1 }, Vert { p: t0, n: n0 }], m);
        let ctr = v3(cx, cy, (z0 + z1) * 0.5);
        s.tri_out(v3(cx, cy, z1), t0, t1, ctr, m);
        s.tri_out(v3(cx, cy, z0), b1, b0, ctr, m);
    }
    s
}

/// ellipsoid (smooth)
pub fn ellipsoid(c: V3, rx: f32, ry: f32, rz: f32, m: Mat) -> Mesh {
    let (st, sl) = (14usize, 24usize);
    let mut s = Mesh::default();
    let pt = |i: usize, j: usize| -> Vert {
        let th = i as f32 / st as f32 * std::f32::consts::PI;
        let ph = j as f32 / sl as f32 * std::f32::consts::TAU;
        let u = v3(th.sin() * ph.cos(), th.sin() * ph.sin(), th.cos());
        Vert { p: c + v3(u.x * rx, u.y * ry, u.z * rz), n: v3(u.x / rx, u.y / ry, u.z / rz).norm() }
    };
    for i in 0..st { for j in 0..sl {
        let (a, b, cc, d) = (pt(i, j), pt(i + 1, j), pt(i + 1, j + 1), pt(i, j + 1));
        s.tri_n([a, b, cc], m); s.tri_n([a, cc, d], m);
    } }
    s
}

/// a box between two points that need not be axis aligned in x/y (thin rods, legs at an angle): square section `t`
pub fn rod(a: V3, b: V3, t: f32, m: Mat) -> Mesh {
    let d = (b - a).norm();
    let up = if d.z.abs() > 0.9 { v3(1.0, 0.0, 0.0) } else { v3(0.0, 0.0, 1.0) };
    let u = d.cross(up).norm() * (t / 2.0);
    let w = d.cross(u).norm() * (t / 2.0);
    let c = [a + u + w, a - u + w, a - u - w, a + u - w];
    let e = [b + u + w, b - u + w, b - u - w, b + u - w];
    let mut s = Mesh::default();
    let ctr = (a + b) * 0.5;
    for k in 0..4 { let k2 = (k + 1) % 4; s.quad_out(c[k], c[k2], e[k2], e[k], ctr, m); }
    s.quad_out(e[0], e[1], e[2], e[3], ctr, m);
    s.quad_out(c[3], c[2], c[1], c[0], ctr, m);
    s
}

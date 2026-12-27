//! Walls and floors. A wall piece stands on a tile edge, one tile long: "x" pieces run along x (on the y = 0 edge,
//! room side +y), "y" pieces along y (on the x = 0 edge, room side +x). Front walls are drawn cut away (short).
use crate::mat::{mat, Mat, Pat};
use crate::raster::{v3, Mesh, V3};
use crate::shapes::cuboid;

pub const WALL_H: f32 = 2.3;
pub const CUT_H: f32 = 0.32;
const T: f32 = 0.1;          // thickness

#[derive(Clone, Copy, PartialEq)]
pub enum Hole { None, Window, Door }

/// a wall piece along x: x 0..1, y -T..0, the room face at y = 0 papered with `paper`
pub fn wall_x(h: f32, paper: Mat, outside: Mat, hole: Hole) -> Mesh {
    let mut s = Mesh::default();
    let trim = mat(0xF4F1EA, Pat::Plain);
    let mut slab = |x0: f32, x1: f32, z0: f32, z1: f32| {
        // the room face and the edges in the paper, the back in the outside material
        s.quad_out(v3(x0, 0.0, z0), v3(x1, 0.0, z0), v3(x1, 0.0, z1), v3(x0, 0.0, z1), v3(0.5, -T / 2.0, 1.0), paper);
        s.add(cuboid(v3(x0, -T, z0), v3(x1, -0.002, z1), outside));
    };
    match hole {
        Hole::None => slab(0.0, 1.0, 0.0, h),
        Hole::Window if h > 1.8 => { slab(0.0, 1.0, 0.0, 0.85); slab(0.0, 1.0, 1.75, h); slab(0.0, 0.2, 0.85, 1.75); slab(0.8, 1.0, 0.85, 1.75); }
        Hole::Door if h > 1.8 => { slab(0.0, 1.0, 1.95, h); slab(0.0, 0.15, 0.0, 1.95); slab(0.85, 1.0, 0.0, 1.95); }
        _ => slab(0.0, 1.0, 0.0, h),
    }
    if hole == Hole::Window && h > 1.8 {
        s.add(cuboid(v3(0.2, -T, 0.85), v3(0.8, 0.04, 0.9), trim));                      // sill
        s.add(cuboid(v3(0.2, -T * 0.6, 0.9), v3(0.8, -T * 0.4, 1.75), mat(0x9ED4EE, Pat::Glow)));   // sky through the glass
        s.add(cuboid(v3(0.48, -T * 0.4, 0.9), v3(0.52, -T * 0.3, 1.75), trim));          // glazing bar
        s.add(cuboid(v3(0.2, -T * 0.4, 1.3), v3(0.8, -T * 0.3, 1.34), trim));
        s.add(cuboid(v3(0.17, -0.01, 0.85), v3(0.2, 0.02, 1.78), trim));                  // frame
        s.add(cuboid(v3(0.8, -0.01, 0.85), v3(0.83, 0.02, 1.78), trim));
        s.add(cuboid(v3(0.17, -0.01, 1.75), v3(0.83, 0.02, 1.78), trim));
    }
    if hole == Hole::Door && h > 1.8 {
        s.add(cuboid(v3(0.12, -0.01, 0.0), v3(0.15, 0.02, 1.98), trim));
        s.add(cuboid(v3(0.85, -0.01, 0.0), v3(0.88, 0.02, 1.98), trim));
        s.add(cuboid(v3(0.12, -0.01, 1.95), v3(0.88, 0.02, 1.98), trim));
        s.add(cuboid(v3(0.15, -T * 0.7, 0.0), v3(0.85, -T * 0.3, 1.95), mat(0x8A5A34, Pat::Wood(2, 0.07))));   // door leaf
        s.add(cuboid(v3(0.74, -T * 0.3, 0.92), v3(0.78, -T * 0.2, 0.98), mat(0xD4B06A, Pat::Shiny)));
    }
    // baseboard, and a cap on top (cut-away walls show their thickness)
    if hole != Hole::Door { s.add(cuboid(v3(0.0, 0.0, 0.0), v3(1.0, 0.025, 0.1), trim)); }
    else { s.add(cuboid(v3(0.0, 0.0, 0.0), v3(0.12, 0.025, 0.1), trim)); s.add(cuboid(v3(0.88, 0.0, 0.0), v3(1.0, 0.025, 0.1), trim)); }
    s.add(cuboid(v3(0.0, -T, h), v3(1.0, 0.0, h + 0.02), mat(0xE9E4DA, Pat::Plain)));
    s
}

/// the same piece along y (on the x = 0 edge, room side +x)
pub fn wall_y(h: f32, paper: Mat, outside: Mat, hole: Hole) -> Mesh {
    // mirror x <-> y (and turn the normals with it)
    wall_x(h, paper, outside, hole).map(|p| v3(p.y, p.x, p.z), |n| v3(n.y, n.x, n.z))
}

/// a floor tile: the unit square at z = 0
pub fn floor_tile(m: Mat) -> Mesh {
    let mut s = Mesh::default();
    s.quad_out(v3(0.0, 0.0, 0.0), v3(1.0, 0.0, 0.0), v3(1.0, 1.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.5, 0.5, -1.0), m);
    s
}

/// a floor tile with its world position, so patterns run across tiles (boards, carpet) without repeating per tile
pub fn floor_tile_at(m: Mat, tx: i32, ty: i32) -> Mesh {
    floor_tile(m).translate(v3(tx as f32, ty as f32, 0.0))
}

pub fn walls_paper() -> [(&'static str, Mat); 4] {
    [
        ("Cream stripes", crate::mat::mat2(0xEADFC4, 0xDCCDA8, Pat::Stripes(0.12, 0xDCCDA8))),
        ("Sage dots", crate::mat::mat2(0xB9C9A8, 0xF1EAD2, Pat::Dots(0.22, 0xF1EAD2))),
        ("Plain blue", mat(0xA8C4DA, Pat::Plain)),
        ("Peach", mat(0xF0C9A8, Pat::Plain)),
    ]
}

pub fn origin() -> V3 { v3(0.0, 0.0, 0.0) }

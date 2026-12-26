//! The furniture catalogue. Each item is modelled with its back against a wall along y = 0, facing +y, inside its
//! footprint [0, w] x [0, d] (tiles). `build(id, rot)` turns it by quarter turns and moves it back to the origin.
use crate::mat::{mat, mat2, Mat, Pat};
use crate::raster::{v3, Mesh};
use crate::shapes::{cuboid, cyl, ellipsoid, rbox, rod};

pub struct Item { pub id: &'static str, pub name: &'static str, pub w: u32, pub d: u32, pub price: u32, pub make: fn() -> Mesh }

const OAK: Mat = mat(0xB07A45, Pat::Wood(0, 0.06));
const OAK_Y: Mat = mat(0xB07A45, Pat::Wood(1, 0.06));
const WALNUT: Mat = mat(0x6B4426, Pat::Wood(0, 0.05));
const WALNUT_Y: Mat = mat(0x6B4426, Pat::Wood(1, 0.05));
const WHITE_ENAMEL: Mat = mat(0xEEF1F3, Pat::Shiny);
const CHROME: Mat = mat(0xC9D1D8, Pat::Shiny);
const BLACK: Mat = mat(0x1E2024, Pat::Shiny);
const PORCELAIN: Mat = mat(0xF6F7F8, Pat::Shiny);

fn legs4(x0: f32, y0: f32, x1: f32, y1: f32, h: f32, t: f32, m: Mat) -> Mesh {
    let mut s = Mesh::default();
    for (x, y) in [(x0, y0), (x1 - t, y0), (x0, y1 - t), (x1 - t, y1 - t)] { s.add(cuboid(v3(x, y, 0.0), v3(x + t, y + t, h), m)); }
    s
}

fn double_bed() -> Mesh {
    let mut s = Mesh::default();
    let frame = WALNUT;
    s.add(cuboid(v3(0.06, 0.02, 0.0), v3(1.94, 0.12, 1.05), WALNUT));                     // headboard
    s.add(rbox(v3(0.04, 0.0, 0.95), v3(1.96, 0.14, 1.12), 0.04, WALNUT));                 // its top rail
    s.add(cuboid(v3(0.08, 0.12, 0.12), v3(1.92, 1.92, 0.34), frame));                     // base
    s.add(cuboid(v3(0.06, 1.88, 0.0), v3(1.94, 1.98, 0.5), WALNUT));                      // footboard
    s.add(rbox(v3(0.12, 0.14, 0.32), v3(1.88, 1.88, 0.52), 0.06, mat(0xF2EFE8, Pat::Fabric)));   // mattress
    let blanket = mat(0x3F6FB5, Pat::Fabric);
    s.add(rbox(v3(0.1, 0.62, 0.42), v3(1.9, 1.9, 0.58), 0.08, blanket));                  // blanket
    s.add(rbox(v3(0.1, 0.56, 0.44), v3(1.9, 0.76, 0.6), 0.07, mat(0xF7F5F0, Pat::Fabric)));      // folded sheet
    for x in [0.22, 1.06] { s.add(rbox(v3(x, 0.18, 0.5), v3(x + 0.72, 0.5, 0.68), 0.09, mat(0xFFFFFF, Pat::Fabric))); }   // pillows
    s
}
fn single_bed() -> Mesh {
    let mut s = Mesh::default();
    s.add(cuboid(v3(0.06, 0.02, 0.0), v3(0.94, 0.12, 0.9), OAK));
    s.add(cuboid(v3(0.08, 0.12, 0.12), v3(0.92, 1.92, 0.32), OAK));
    s.add(cuboid(v3(0.06, 1.9, 0.0), v3(0.94, 1.98, 0.42), OAK));
    s.add(rbox(v3(0.1, 0.14, 0.3), v3(0.9, 1.88, 0.5), 0.06, mat(0xF2EFE8, Pat::Fabric)));
    s.add(rbox(v3(0.08, 0.66, 0.4), v3(0.92, 1.9, 0.56), 0.08, mat(0xC24B4B, Pat::Fabric)));
    s.add(rbox(v3(0.16, 0.18, 0.48), v3(0.84, 0.5, 0.64), 0.09, mat(0xFFFFFF, Pat::Fabric)));
    s
}
fn fridge() -> Mesh {
    let mut s = Mesh::default();
    s.add(rbox(v3(0.08, 0.06, 0.02), v3(0.92, 0.9, 1.95), 0.07, WHITE_ENAMEL));
    s.add(cuboid(v3(0.1, 0.9, 1.22), v3(0.9, 0.91, 1.24), mat(0x9AA3AB, Pat::Plain)));    // door gap
    s.add(rbox(v3(0.78, 0.9, 1.35), v3(0.83, 0.96, 1.75), 0.02, CHROME));                 // handles
    s.add(rbox(v3(0.78, 0.9, 0.7), v3(0.83, 0.96, 1.1), 0.02, CHROME));
    s.add(cuboid(v3(0.12, 0.88, 0.02), v3(0.88, 0.91, 0.1), mat(0x50565C, Pat::Plain)));  // vent
    s
}
fn stove() -> Mesh {
    let mut s = Mesh::default();
    s.add(cuboid(v3(0.04, 0.04, 0.0), v3(0.96, 0.92, 0.86), WHITE_ENAMEL));
    s.add(cuboid(v3(0.04, 0.04, 0.86), v3(0.96, 0.92, 0.9), BLACK));                      // cooktop
    for (x, y) in [(0.28, 0.3), (0.72, 0.3), (0.28, 0.68), (0.72, 0.68)] { s.add(cyl(x, y, 0.13, 0.13, 0.9, 0.91, mat(0x3A3D42, Pat::Shiny))); s.add(cyl(x, y, 0.07, 0.07, 0.91, 0.915, mat(0x6A6E74, Pat::Shiny))); }
    s.add(cuboid(v3(0.04, 0.0, 0.86), v3(0.96, 0.08, 1.06), WHITE_ENAMEL));               // back panel
    s.add(cuboid(v3(0.14, 0.92, 0.18), v3(0.86, 0.93, 0.66), BLACK));                     // oven window
    s.add(rbox(v3(0.16, 0.92, 0.7), v3(0.84, 0.98, 0.74), 0.015, CHROME));                // handle
    for x in [0.2, 0.4, 0.6, 0.8] { s.add(cyl(x, 0.93, 0.03, 0.03, 0.78, 0.8, BLACK)); }
    s
}
fn counter() -> Mesh {
    let mut s = Mesh::default();
    s.add(cuboid(v3(0.0, 0.04, 0.08), v3(1.0, 0.9, 0.86), mat(0x8C5A33, Pat::Wood(2, 0.08))));
    s.add(cuboid(v3(0.0, 0.08, 0.0), v3(1.0, 0.86, 0.08), mat(0x2C2A28, Pat::Plain)));    // toe kick
    s.add(cuboid(v3(0.0, 0.0, 0.86), v3(1.0, 0.98, 0.92), mat2(0xE8E4DC, 0x9A9690, Pat::Tiles(0.25, 0xB8B2A8))));   // top
    s.add(cuboid(v3(0.5, 0.9, 0.12), v3(0.51, 0.905, 0.8), mat(0x4A2E1A, Pat::Plain)));   // door split
    for x in [0.38, 0.62] { s.add(rbox(v3(x, 0.9, 0.62), v3(x + 0.03, 0.94, 0.72), 0.01, CHROME)); }
    s
}
fn sink_counter() -> Mesh {
    let mut s = counter();
    s.add(cuboid(v3(0.18, 0.2, 0.9), v3(0.82, 0.78, 0.925), CHROME));
    s.add(cuboid(v3(0.22, 0.24, 0.86), v3(0.78, 0.74, 0.93), mat(0x8E979F, Pat::Shiny)));
    s.add(cyl(0.5, 0.12, 0.03, 0.03, 0.92, 1.12, CHROME));
    s.add(rod(v3(0.5, 0.12, 1.12), v3(0.5, 0.34, 1.1), 0.04, CHROME));
    s
}
fn toilet() -> Mesh {
    let mut s = Mesh::default();
    s.add(rbox(v3(0.25, 0.04, 0.42), v3(0.75, 0.24, 0.82), 0.05, PORCELAIN));             // tank
    s.add(cyl(0.5, 0.52, 0.12, 0.16, 0.0, 0.3, PORCELAIN));                               // foot
    s.add(ellipsoid(v3(0.5, 0.52, 0.36), 0.2, 0.27, 0.1, PORCELAIN));                    // bowl
    s.add(ellipsoid(v3(0.5, 0.52, 0.45), 0.21, 0.28, 0.025, mat(0xE6E8EA, Pat::Shiny)));  // seat
    s.add(cuboid(v3(0.62, 0.18, 0.76), v3(0.7, 0.26, 0.79), CHROME));                     // flush lever
    s
}
fn shower() -> Mesh {
    let mut s = Mesh::default();
    s.add(cuboid(v3(0.02, 0.02, 0.0), v3(0.98, 0.98, 0.1), PORCELAIN));                   // tray
    s.add(cuboid(v3(0.02, 0.02, 0.1), v3(0.98, 0.06, 2.1), mat2(0xDDEFF4, 0xB0C8CE, Pat::Tiles(0.2, 0xB7C5C9))));  // back tiles
    s.add(cuboid(v3(0.02, 0.06, 0.1), v3(0.06, 0.98, 2.1), mat2(0xDDEFF4, 0xB0C8CE, Pat::Tiles(0.2, 0xB7C5C9))));
    let glass = mat(0xA9D8E6, Pat::Shiny);
    s.add(cuboid(v3(0.94, 0.06, 0.1), v3(0.97, 0.98, 1.95), glass));                     // glass sides (tinted)
    s.add(cuboid(v3(0.06, 0.94, 0.1), v3(0.5, 0.97, 1.95), glass));
    s.add(cuboid(v3(0.94, 0.94, 0.1), v3(0.98, 0.98, 2.0), CHROME));                      // corner post
    s.add(cyl(0.5, 0.1, 0.02, 0.02, 1.4, 1.9, CHROME));
    s.add(cyl(0.5, 0.18, 0.07, 0.05, 1.86, 1.9, CHROME));                                 // head
    s
}
fn bathtub() -> Mesh {
    let mut s = Mesh::default();
    s.add(rbox(v3(0.04, 0.04, 0.0), v3(0.96, 1.96, 0.6), 0.08, PORCELAIN));
    s.add(rbox(v3(0.14, 0.16, 0.3), v3(0.86, 1.84, 0.62), 0.12, mat(0x9FD3E6, Pat::Shiny)));   // water
    s.add(cyl(0.5, 0.1, 0.03, 0.03, 0.6, 0.78, CHROME));
    s
}
fn sofa() -> Mesh {
    let mut s = Mesh::default();
    let f = mat(0x4F7A5C, Pat::Fabric);
    let fd = mat(0x45694F, Pat::Fabric);
    s.add(rbox(v3(0.04, 0.04, 0.12), v3(1.96, 0.3, 0.92), 0.1, fd));                      // back
    s.add(rbox(v3(0.04, 0.04, 0.12), v3(0.24, 0.9, 0.62), 0.08, fd));                     // arms
    s.add(rbox(v3(1.76, 0.04, 0.12), v3(1.96, 0.9, 0.62), 0.08, fd));
    s.add(rbox(v3(0.2, 0.2, 0.12), v3(1.8, 0.88, 0.32), 0.05, fd));                       // base
    for x in [0.22, 1.0] { s.add(rbox(v3(x, 0.26, 0.3), v3(x + 0.78, 0.9, 0.48), 0.07, f)); }    // seat cushions
    for x in [0.24, 1.0] { s.add(rbox(v3(x, 0.24, 0.44), v3(x + 0.76, 0.42, 0.84), 0.08, f)); }  // back cushions
    for (x, y) in [(0.1, 0.1), (1.86, 0.1), (0.1, 0.82), (1.86, 0.82)] { s.add(cyl(x, y, 0.035, 0.025, 0.0, 0.12, WALNUT)); }
    s
}
fn armchair() -> Mesh {
    let mut s = Mesh::default();
    let f = mat(0xB5483E, Pat::Fabric);
    let fd = mat(0x9C3D35, Pat::Fabric);
    s.add(rbox(v3(0.06, 0.06, 0.12), v3(0.94, 0.3, 0.96), 0.1, fd));
    s.add(rbox(v3(0.06, 0.06, 0.12), v3(0.24, 0.9, 0.64), 0.08, fd));
    s.add(rbox(v3(0.76, 0.06, 0.12), v3(0.94, 0.9, 0.64), 0.08, fd));
    s.add(rbox(v3(0.22, 0.24, 0.12), v3(0.78, 0.9, 0.48), 0.07, f));
    for (x, y) in [(0.12, 0.12), (0.88, 0.12), (0.12, 0.84), (0.88, 0.84)] { s.add(cyl(x, y, 0.035, 0.025, 0.0, 0.12, WALNUT)); }
    s
}
fn coffee_table() -> Mesh {
    let mut s = Mesh::default();
    s.add(rbox(v3(0.08, 0.14, 0.36), v3(0.92, 0.86, 0.44), 0.03, WALNUT));
    s.add(legs4(0.12, 0.18, 0.88, 0.82, 0.37, 0.06, WALNUT_Y));
    s.add(cuboid(v3(0.14, 0.2, 0.1), v3(0.86, 0.8, 0.13), WALNUT));                       // shelf
    s.add(cuboid(v3(0.3, 0.36, 0.44), v3(0.56, 0.56, 0.47), mat(0xD8C27A, Pat::Plain)));  // magazine
    s.add(cyl(0.68, 0.62, 0.05, 0.05, 0.44, 0.56, mat(0xE8E8E8, Pat::Shiny)));            // mug
    s
}
fn tv() -> Mesh {
    let mut s = Mesh::default();
    s.add(cuboid(v3(0.06, 0.1, 0.0), v3(0.94, 0.8, 0.5), WALNUT));                        // stand
    s.add(cuboid(v3(0.1, 0.78, 0.06), v3(0.9, 0.81, 0.44), mat(0x5A3820, Pat::Plain)));
    s.add(rbox(v3(0.16, 0.12, 0.5), v3(0.84, 0.66, 1.08), 0.06, mat(0x2C2F34, Pat::Shiny)));   // tube TV body
    s.add(rbox(v3(0.2, 0.64, 0.55), v3(0.8, 0.7, 1.03), 0.04, mat(0x1A1C1F, Pat::Plain)));     // bezel
    s.add(rbox(v3(0.24, 0.69, 0.6), v3(0.72, 0.71, 0.98), 0.03, mat(0x6FC4E8, Pat::Glow)));    // screen
    s.add(rod(v3(0.4, 0.3, 1.08), v3(0.28, 0.36, 1.38), 0.015, CHROME));                  // antenna
    s.add(rod(v3(0.6, 0.3, 1.08), v3(0.74, 0.34, 1.36), 0.015, CHROME));
    s
}
fn dining_table() -> Mesh {
    let mut s = Mesh::default();
    s.add(cuboid(v3(0.04, 0.04, 0.7), v3(0.96, 0.96, 0.76), OAK));
    s.add(legs4(0.1, 0.1, 0.9, 0.9, 0.7, 0.07, OAK_Y));
    s.add(cyl(0.5, 0.5, 0.06, 0.05, 0.76, 0.9, mat(0x5E8FC9, Pat::Shiny)));               // vase
    s.add(ellipsoid(v3(0.5, 0.5, 0.98), 0.1, 0.1, 0.09, mat(0xE8B23A, Pat::Leaf)));       // flowers
    s
}
fn chair() -> Mesh {
    let mut s = Mesh::default();
    s.add(cuboid(v3(0.22, 0.22, 0.42), v3(0.78, 0.78, 0.47), OAK));
    s.add(legs4(0.24, 0.24, 0.76, 0.76, 0.42, 0.05, OAK_Y));
    for x in [0.24, 0.71] { s.add(cuboid(v3(x, 0.22, 0.47), v3(x + 0.05, 0.27, 0.98), OAK_Y)); }
    s.add(cuboid(v3(0.24, 0.22, 0.78), v3(0.76, 0.27, 0.96), OAK));
    s.add(rbox(v3(0.25, 0.26, 0.46), v3(0.75, 0.74, 0.52), 0.025, mat(0xC0503F, Pat::Fabric)));
    s
}
fn floor_lamp() -> Mesh {
    let mut s = Mesh::default();
    s.add(cyl(0.5, 0.5, 0.14, 0.14, 0.0, 0.03, mat(0x2E3136, Pat::Shiny)));
    s.add(cyl(0.5, 0.5, 0.02, 0.02, 0.03, 1.5, mat(0xB08D57, Pat::Shiny)));
    s.add(cyl(0.5, 0.5, 0.22, 0.13, 1.42, 1.78, mat(0xF4E6C4, Pat::Glow)));
    s
}
fn plant() -> Mesh {
    let mut s = Mesh::default();
    s.add(cyl(0.5, 0.5, 0.16, 0.2, 0.0, 0.34, mat(0xB8643A, Pat::Rough)));
    s.add(cyl(0.5, 0.5, 0.18, 0.18, 0.3, 0.33, mat(0x4A3020, Pat::Rough)));
    let leaf = mat(0x3E8E45, Pat::Leaf);
    for (dx, dy, z, r) in [(0.0, 0.0, 0.75, 0.24), (-0.12, 0.08, 0.6, 0.18), (0.13, -0.05, 0.62, 0.17), (0.05, 0.12, 0.95, 0.16), (-0.06, -0.1, 0.9, 0.15)] {
        s.add(ellipsoid(v3(0.5 + dx, 0.5 + dy, z), r, r, r * 0.9, leaf));
    }
    s
}
fn bookshelf() -> Mesh {
    let mut s = Mesh::default();
    let w = WALNUT;
    s.add(cuboid(v3(0.04, 0.04, 0.0), v3(0.96, 0.08, 1.8), w));                            // back
    s.add(cuboid(v3(0.04, 0.04, 0.0), v3(0.09, 0.42, 1.8), w));                            // sides
    s.add(cuboid(v3(0.91, 0.04, 0.0), v3(0.96, 0.42, 1.8), w));
    let cols = [0xB23A3A, 0x2F5DA8, 0xD9A63B, 0x3F8A4E, 0x6B3F8E, 0xE3E0D6, 0x1F6E73, 0xC9622E];
    for (k, z) in [0.0f32, 0.45, 0.9, 1.35].iter().enumerate() {
        s.add(cuboid(v3(0.09, 0.08, *z), v3(0.91, 0.42, z + 0.05), w));
        let mut x = 0.11;
        let mut i = k * 3;
        while x < 0.86 {
            let bw = 0.05 + ((i * 7) % 5) as f32 * 0.012;
            let bh = 0.26 + ((i * 5) % 4) as f32 * 0.03;
            if x + bw > 0.89 { break; }
            s.add(cuboid(v3(x, 0.12, z + 0.05), v3(x + bw, 0.38, z + 0.05 + bh), mat(cols[i % cols.len()], Pat::Plain)));
            x += bw + 0.008; i += 1;
        }
    }
    s.add(cuboid(v3(0.04, 0.04, 1.78), v3(0.96, 0.44, 1.84), w));
    s
}
fn dresser() -> Mesh {
    let mut s = Mesh::default();
    s.add(cuboid(v3(0.06, 0.06, 0.06), v3(0.94, 0.62, 0.92), OAK));
    s.add(cuboid(v3(0.04, 0.04, 0.92), v3(0.96, 0.64, 0.96), OAK));
    for z in [0.16, 0.42, 0.68] {
        s.add(cuboid(v3(0.1, 0.62, z), v3(0.9, 0.64, z + 0.2), mat(0xA06C3C, Pat::Wood(0, 0.05))));
        s.add(rbox(v3(0.44, 0.63, z + 0.08), v3(0.56, 0.67, z + 0.12), 0.01, mat(0xD4B06A, Pat::Shiny)));
    }
    s.add(legs4(0.08, 0.08, 0.92, 0.6, 0.06, 0.06, OAK));
    s
}
fn desk_computer() -> Mesh {
    let mut s = Mesh::default();
    s.add(cuboid(v3(0.02, 0.04, 0.7), v3(0.98, 0.7, 0.75), OAK));
    s.add(cuboid(v3(0.04, 0.06, 0.0), v3(0.32, 0.68, 0.7), OAK));                          // drawers
    s.add(cuboid(v3(0.9, 0.06, 0.0), v3(0.96, 0.68, 0.7), OAK));
    s.add(rbox(v3(0.3, 0.1, 0.75), v3(0.74, 0.44, 1.12), 0.04, mat(0xE6E1D3, Pat::Plain)));    // beige monitor
    s.add(cuboid(v3(0.34, 0.43, 0.8), v3(0.7, 0.45, 1.08), mat(0x4FB3E0, Pat::Glow)));
    s.add(cuboid(v3(0.3, 0.5, 0.75), v3(0.74, 0.64, 0.77), mat(0xD9D4C6, Pat::Plain)));     // keyboard
    s
}

pub const CATALOG: &[Item] = &[
    Item { id: "bed_double", name: "Double Bed", w: 2, d: 2, price: 450, make: double_bed },
    Item { id: "bed_single", name: "Single Bed", w: 1, d: 2, price: 250, make: single_bed },
    Item { id: "fridge", name: "Fridge", w: 1, d: 1, price: 600, make: fridge },
    Item { id: "stove", name: "Stove", w: 1, d: 1, price: 400, make: stove },
    Item { id: "counter", name: "Counter", w: 1, d: 1, price: 150, make: counter },
    Item { id: "sink", name: "Kitchen Sink", w: 1, d: 1, price: 250, make: sink_counter },
    Item { id: "toilet", name: "Toilet", w: 1, d: 1, price: 300, make: toilet },
    Item { id: "shower", name: "Shower", w: 1, d: 1, price: 650, make: shower },
    Item { id: "bathtub", name: "Bathtub", w: 1, d: 2, price: 800, make: bathtub },
    Item { id: "sofa", name: "Sofa", w: 2, d: 1, price: 500, make: sofa },
    Item { id: "armchair", name: "Armchair", w: 1, d: 1, price: 250, make: armchair },
    Item { id: "coffee_table", name: "Coffee Table", w: 1, d: 1, price: 120, make: coffee_table },
    Item { id: "tv", name: "TV", w: 1, d: 1, price: 500, make: tv },
    Item { id: "dining_table", name: "Dining Table", w: 1, d: 1, price: 200, make: dining_table },
    Item { id: "chair", name: "Dining Chair", w: 1, d: 1, price: 80, make: chair },
    Item { id: "floor_lamp", name: "Floor Lamp", w: 1, d: 1, price: 90, make: floor_lamp },
    Item { id: "plant", name: "Potted Plant", w: 1, d: 1, price: 60, make: plant },
    Item { id: "bookshelf", name: "Bookshelf", w: 1, d: 1, price: 300, make: bookshelf },
    Item { id: "dresser", name: "Dresser", w: 1, d: 1, price: 250, make: dresser },
    Item { id: "desk_pc", name: "Desk + Computer", w: 1, d: 1, price: 900, make: desk_computer },
];

pub fn item(id: &str) -> Option<&'static Item> { CATALOG.iter().find(|i| i.id == id) }

/// the item turned by `rot` quarter turns (0 = facing +y, 1 = facing -x? see rotate_q), placed back at the origin;
/// returns the mesh and its footprint (w, d) after turning
pub fn build(it: &Item, rot: u32) -> (Mesh, u32, u32) {
    let m = (it.make)().rotate_q(rot, it.w as f32 / 2.0, it.d as f32 / 2.0);
    let (w, d) = if rot % 2 == 1 { (it.d, it.w) } else { (it.w, it.d) };
    // after turning about the centre, the footprint is centred on the same point: move its corner back to 0,0
    let (cx, cy) = (it.w as f32 / 2.0, it.d as f32 / 2.0);
    (m.translate(v3(w as f32 / 2.0 - cx, d as f32 / 2.0 - cy, 0.0)), w, d)
}

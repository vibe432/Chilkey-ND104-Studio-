//! Render the furniture catalogue (sheet) and a furnished room at the screen's size (320x172), to look at the art.
//! usage: roompreview <out dir>
use nd104_town::build::{floor_tile_at, wall_x, wall_y, walls_paper, Hole, WALL_H, CUT_H};
use nd104_town::compose::{save_sprite, tile_px, Canvas};
use nd104_town::mat::{mat, mat2, Pat};
use nd104_town::objects::{build, item, CATALOG};
use nd104_town::raster::{render, v3, Opts, Sprite};

fn main() -> anyhow::Result<()> {
    let out = std::env::args().nth(1).unwrap_or(".".into());
    std::fs::create_dir_all(&out)?;

    // ---- catalogue sheet: every item, 4 turns each
    let cell = (84i32, 92i32);
    let mut sheet = Canvas::new(cell.0 as u32 * 4, cell.1 as u32 * CATALOG.len() as u32, 0x3A3F47);
    for (i, it) in CATALOG.iter().enumerate() {
        for rot in 0..4 {
            let (m, w, d) = build(it, rot);
            let s = render(&m, &Opts::default());
            let (cx, cy) = (rot as i32 * cell.0 + cell.0 / 2, i as i32 * cell.1 + cell.1 - 18);
            // centre the footprint in the cell
            let fx = ((w as f32 - d as f32) * 16.0 / 2.0) as i32; let fy = ((w + d) as f32 * 8.0) as i32;
            sheet.blit(&s, cx - fx, cy - fy);
            if rot == 0 { save_sprite(&s, &format!("{out}/item_{}.png", it.id))?; }
        }
    }
    sheet.save(&format!("{out}/catalog.png"), 2)?;

    // ---- a room: 9 x 7 tiles, back walls papered, front walls cut away
    let (rw, rh) = (9i32, 7i32);
    let mut c = Canvas::new(320, 172, 0x22262C);
    let cam = (160 + 8, 52);
    let floor = mat(0xB98552, Pat::Boards(0.2));
    let tiles = mat2(0xE9EEF0, 0xC9D2D6, Pat::Tiles(0.25, 0xAEB8BC));
    let bath = |x: i32, y: i32| x >= 6 && y <= 2;
    let mut draws: Vec<(f32, Sprite)> = vec![];
    let flat = Opts { ss: 4, shadow: 0.0, hard_edges: true };
    let mut floor_sprites = vec![];
    for y in 0..rh { for x in 0..rw {
        floor_sprites.push(render(&floor_tile_at(if bath(x, y) { tiles } else { floor }, x, y), &flat));
    } }
    let paper = walls_paper()[0].1;
    let bath_paper = mat2(0xDDEFF4, 0xB0C8CE, Pat::Tiles(0.2, 0xB7C5C9));
    let outside = mat(0xC8BCA8, Pat::Plain);
    let wall_opts = Opts { ss: 4, shadow: 0.0, hard_edges: false };
    for x in 0..rw {   // back right wall (y = 0)
        let hole = if x == 3 || x == 4 { Hole::Window } else { Hole::None };
        let m = wall_x(WALL_H, if x >= 6 { bath_paper } else { paper }, outside, hole).translate(v3(x as f32, 0.0, 0.0));
        draws.push((x as f32 + 0.5, render(&m, &wall_opts)));
    }
    for y in 0..rh {   // back left wall (x = 0)
        let hole = if y == 4 { Hole::Door } else { Hole::None };
        let m = wall_y(WALL_H, paper, outside, hole).translate(v3(0.0, y as f32, 0.0));
        draws.push((y as f32 + 0.5, render(&m, &wall_opts)));
    }
    // the bathroom's own walls (cut away: they face the camera)
    for y in 0..3 { let m = wall_y(CUT_H, bath_paper, paper, Hole::None).translate(v3(6.0, y as f32, 0.0)); draws.push((6.0 + y as f32 + 0.6, render(&m, &wall_opts))); }
    for x in 6..rw { if x == 7 { continue; } let m = wall_x(CUT_H, paper, bath_paper, Hole::None).translate(v3(x as f32, 3.0, 0.0)); draws.push((x as f32 + 3.6, render(&m, &wall_opts))); }
    // front walls, cut away
    for x in 0..rw { let m = wall_x(CUT_H, outside, paper, Hole::None).translate(v3(x as f32, rh as f32 + 0.1, 0.0)); draws.push((x as f32 + rh as f32 + 1.0, render(&m, &wall_opts))); }
    for y in 0..rh { let m = wall_y(CUT_H, outside, paper, Hole::None).translate(v3(rw as f32 + 0.1, y as f32, 0.0)); draws.push((y as f32 + rw as f32 + 1.0, render(&m, &wall_opts))); }

    let place = [("bed_double", 0, 0, 0), ("dresser", 2, 0, 0), ("bookshelf", 5, 0, 0), ("toilet", 6, 0, 0), ("shower", 8, 0, 0), ("bathtub", 7, 1, 1),
                 ("plant", 0, 2, 3), ("floor_lamp", 0, 3, 3), ("sofa", 2, 5, 2), ("coffee_table", 2, 4, 0), ("armchair", 0, 5, 3), ("tv", 2, 3, 0), ("desk_pc", 4, 0, 0),
                 ("fridge", 8, 3, 1), ("stove", 8, 4, 1), ("sink", 8, 5, 1), ("counter", 8, 6, 1), ("dining_table", 6, 5, 0), ("chair", 5, 5, 3), ("chair", 6, 4, 0)];
    for (id, x, y, rot) in place {
        let it = item(id).unwrap();
        let (m, w, d) = build(it, rot);
        let s = render(&m.translate(v3(x as f32, y as f32, 0.0)), &Opts::default());
        draws.push(((x + w as i32) as f32 + (y + d as i32) as f32 - 0.5, s));
    }
    let o = tile_px(cam, 0.0, 0.0);
    for s in &floor_sprites { c.blit(s, o.0, o.1); }
    draws.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    for (_, s) in &draws { c.blit(s, o.0, o.1); }
    c.save(&format!("{out}/room.png"), 3)?;
    println!("wrote {out}/catalog.png and {out}/room.png");
    Ok(())
}

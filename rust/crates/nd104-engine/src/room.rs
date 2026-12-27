//! Drawing the pet's house: every item in pet_home::CATALOG as a few scene shapes, in its spot.
//! Spots (the screen is 320x172; the pet stands at 72-152 x 46-126, the stats card is at 216-314 x 8-106):
//!   wall 0-320 x 0-114 · window 4-64 x 14-72 · art 166-208 x 22-58 · lights along the top · floor 114-172 ·
//!   rug under the pet · left 4-66 x 74-132 · right 186-214 x 70-128 · corner 218-316 x 104-146.
//! `glow`: the night pass (after the room is dimmed): only the parts that give light are drawn again.
use nd104_core::scene::{mix, Scene};

pub struct Ctx { pub acc: u32, pub night: bool, pub dusk: bool, pub tick: u32 }

fn heart(s: &mut Scene, cx: i32, cy: i32, r: i32, c: u32) {
    s.circle(cx - r + 1, cy, r, c); s.circle(cx + r - 1, cy, r, c);
    s.triangle([(cx - 2 * r + 1, cy + 1), (cx + 2 * r - 1, cy + 1), (cx, cy + 2 * r + 1)], c);
}
fn star(s: &mut Scene, cx: i32, cy: i32, r: i32, c: u32) {
    s.triangle([(cx, cy - r), (cx - r, cy + r / 2), (cx + r, cy + r / 2)], c);
    s.triangle([(cx, cy + r), (cx - r, cy - r / 2), (cx + r, cy - r / 2)], c);
}
fn pot(s: &mut Scene, cx: i32, base: i32, w: i32, h: i32, c: u32) {
    s.rounded(cx - w / 2, base - h, w, h, 3, c);
    s.fill(cx - w / 2 - 2, base - h, w + 4, 3, mix(c, 0xFFFFFF, 0.2));
}
fn frame(s: &mut Scene, x: i32, y: i32, w: i32, h: i32, wood: u32) { s.rounded(x - 3, y - 3, w + 6, h + 6, 3, wood); }
fn glow_dot(s: &mut Scene, x: i32, y: i32, r: i32, c: u32) { s.circle(x, y, r + 3, mix(c, 0x000000, 0.55)); s.circle(x, y, r, c); }
fn planks(s: &mut Scene, top: u32, bot: u32, line: u32) {
    s.gradient(0, 114, 320, 58, top, bot);
    for y in [124, 136, 150, 164] { s.fill(0, y, 320, 1, line); }
    for (i, x) in [30, 90, 150, 210, 270, 60, 180, 240].iter().enumerate() { let y = [114, 124, 136, 150][i % 4]; s.fill(*x, y, 1, 12, line); }
}
fn checker(s: &mut Scene, a: u32, b: u32, size: i32) {
    s.fill(0, 114, 320, 58, a);
    let mut r = 0;
    let mut y = 114;
    while y < 172 { let mut x = if r % 2 == 0 { 0 } else { size }; while x < 320 { s.fill(x, y, size, size, b); x += size * 2; } y += size; r += 1; }
}
fn pastel(s: &mut Scene, top: u32, bot: u32) {
    s.gradient(0, 0, 320, 114, top, bot);
    for x in (16..320).step_by(32) { s.fill(x, 0, 1, 108, mix(top, 0xFFFFFF, 0.25)); }
}
fn drapes(s: &mut Scene, c: u32) {
    s.fill(2, 12, 64, 5, mix(c, 0x000000, 0.3));
    for x in [2, 54] { s.rounded(x, 14, 12, 56, 4, c); s.fill(x + 3, 16, 1, 50, mix(c, 0x000000, 0.25)); }
    s.fill(2, 44, 12, 3, 0xF5D27A); s.fill(54, 44, 12, 3, 0xF5D27A);
}
fn armchair(s: &mut Scene, c: u32) {
    let d = mix(c, 0x000000, 0.3);
    s.rounded(236, 104, 56, 30, 10, d); s.rounded(230, 120, 68, 22, 8, c); s.rounded(226, 114, 14, 28, 6, d); s.rounded(288, 114, 14, 28, 6, d);
    s.rounded(240, 118, 48, 10, 5, mix(c, 0xFFFFFF, 0.15)); s.fill(232, 140, 4, 6, 0x3E2A1C); s.fill(292, 140, 4, 6, 0x3E2A1C);
}
fn bed(s: &mut Scene, c: u32) {
    s.ellipse(266, 136, 40, 11, mix(c, 0x000000, 0.25)); s.ellipse(266, 132, 40, 10, c); s.ellipse(266, 132, 30, 6, mix(c, 0xFFFFFF, 0.35));
    s.ellipse(256, 131, 8, 4, 0xFFFFFF);
}
fn beanbag(s: &mut Scene, c: u32) { s.ellipse(34, 120, 28, 14, mix(c, 0x000000, 0.25)); s.ellipse(34, 114, 24, 16, c); s.ellipse(26, 108, 8, 5, mix(c, 0xFFFFFF, 0.3)); }
fn sky(s: &mut Scene, c: &Ctx) {
    let (a, b) = if c.night { (0x0B1026, 0x1B2550) } else if c.dusk { (0xF59E6B, 0x7C5CC4) } else { (0x7DD3FC, 0xBAE6FD) };
    s.gradient(12, 20, 42, 42, a, b);
    if c.night { s.circle(44, 30, 6, 0xF1EAD2); s.circle(47, 28, 5, a); s.circle(20, 28, 1, 0xFFFFFF); s.circle(28, 50, 1, 0xFFFFFF); }
    else if c.dusk { s.half(33, 58, 9, true, 0xFDBA74); s.half(33, 58, 9, false, 0xFDBA74); }
    else { s.circle(44, 30, 6, 0xFDE047); s.ellipse(24, 48, 9, 4, 0xFFFFFF); s.ellipse(30, 45, 6, 4, 0xFFFFFF); }
}

/// Draw one house item (or, with `glow`, just its light at night).
pub fn item(s: &mut Scene, id: &str, c: &Ctx, glow: bool) {
    let acc = c.acc;
    if glow {
        match id {
            "lights.fairy" | "lights.rainbow" => for k in 0..15 {
                let x = 6 + k * 14; let y = 6 + ((k % 5) as i32 - 2).abs();
                let col = if id == "lights.fairy" { 0xFFD58A } else { [0xF87171, 0xFBBF24, 0x4ADE80, 0x60A5FA, 0xC084FC][k as usize % 5] };
                glow_dot(s, x, y + 3, 2, col);
            },
            "lights.lantern" => for x in [30, 80, 130, 180] { glow_dot(s, x, 16, 5, 0xFFB86B); },
            "lights.bulbs" => for x in [40, 100, 160] { glow_dot(s, x, 26, 4, 0xFFE3A3); },
            "lights.disco" => { glow_dot(s, 110, 10, 7, 0xE5E7EB); for (k, (x, y)) in [(30, 40), (70, 70), (150, 30), (190, 80), (20, 90), (120, 60)].iter().enumerate() {
                s.circle(*x, *y, 3, [0xF472B6, 0x60A5FA, 0xFBBF24, 0x4ADE80][(k + c.tick as usize) % 4]); } }
            "lights.aurora" => { s.tint(0, 0, 320, 18, 0x34D399, 60); s.tint(0, 10, 320, 14, 0xA78BFA, 50); }
            "lights.stars" => for k in 0..7 { star(s, 14 + k * 30, 14, 3, 0xFDE68A); },
            "left.lamp" => { s.tint(8, 92, 56, 40, 0xFFD58A, 40); s.triangle([(24, 82), (44, 82), (34, 70)], 0xFFE3A3); }
            "left.tv" => { s.fill(14, 94, 36, 22, 0x93C5FD); }
            "left.robot" => { s.circle(28, 86, 2, 0x22D3EE); s.circle(38, 86, 2, 0x22D3EE); }
            "right.candle" => for (x, h) in [(192, 16), (200, 22), (208, 12)] { glow_dot(s, x, 126 - h - 4, 2, 0xFFB347); },
            "right.mushroom" => { s.tint(186, 92, 28, 36, 0xF87171, 40); s.half(200, 104, 11, true, 0xFCA5A5); s.half(200, 104, 11, false, 0xFCA5A5); }
            "right.lamp" => { s.tint(184, 92, 30, 36, 0xFFD58A, 40); s.triangle([(192, 98), (208, 98), (200, 88)], 0xFFE3A3); }
            "right.crystal" => glow_dot(s, 200, 106, 9, 0xC4B5FD),
            "corner.fire" => { s.tint(220, 104, 96, 42, 0xFF8A3D, 40); for (x, h) in [(258, 14), (266, 20), (274, 12)] { s.triangle([(x - 5, 140), (x + 5, 140), (x, 140 - h)], 0xFFB347); } }
            "corner.xmas" => for (x, y, col) in [(258, 112, 0xF87171), (272, 120, 0xFBBF24), (262, 128, 0x60A5FA), (276, 134, 0xF472B6), (254, 136, 0x4ADE80)] { glow_dot(s, x, y, 2, col); },
            "corner.aquarium" => { s.tint(226, 108, 84, 30, 0x38BDF8, 50); }
            "window.stained" => { s.tint(12, 20, 42, 42, 0xFDE68A, 30); }
            _ => {}
        }
        return;
    }
    match id {
        // ---------------------------------------------------------------- walls
        "wall.stripes" | "wall.plain" => {
            let (w0, w1) = if c.night { (mix(0x1A1628, acc, 0.10), mix(0x120F1E, acc, 0.06)) } else { (mix(0x2E2840, acc, 0.22), mix(0x221D30, acc, 0.15)) };
            s.gradient(0, 0, 320, 114, w0, w1);
            if id == "wall.stripes" { for x in (8..320).step_by(24) { s.fill(x, 0, 2, 114, mix(w0, 0xFFFFFF, 0.05)); } }
        }
        "wall.dots" => { s.gradient(0, 0, 320, 114, 0x3B3350, 0x2B2540); for r in 0..4 { for k in 0..9 { s.circle(10 + k * 24 + (r % 2) * 12, 12 + r * 26, 2, 0x5A4E78); } } }
        "wall.hearts" => { s.gradient(0, 0, 320, 114, 0x5A2E45, 0x41213A); for (k, (x, y)) in [(20, 14), (70, 30), (120, 12), (170, 34), (14, 64), (96, 66), (150, 80), (190, 70), (44, 92), (130, 96)].iter().enumerate() { heart(s, *x, *y, 3, if k % 2 == 0 { 0x7A3D5C } else { 0x6B3550 }); } }
        "wall.stars" => { s.gradient(0, 0, 320, 114, 0x1E2548, 0x151A36); s.stars(7, 40, 0xFFF2B3); for (x, y) in [(30, 20), (110, 40), (180, 16), (60, 80), (150, 90)] { star(s, x, y, 4, 0xFDE68A); } }
        "wall.checks" => { s.fill(0, 0, 320, 114, 0x2F3A4A); for r in 0..4 { for k in 0..6 { s.fill(k * 56 + (r % 2) * 28, r * 28, 28, 28, 0x3A475A); } } }
        "wall.wood" => { s.gradient(0, 0, 320, 114, 0x7A5236, 0x5E3E28); for x in (0..320).step_by(18) { s.fill(x, 0, 1, 114, 0x4A3020); } for (x, y) in [(40, 30), (130, 70), (90, 14), (190, 50)] { s.ellipse(x, y, 3, 2, 0x4A3020); } }
        "wall.brick" => { s.fill(0, 0, 320, 114, 0x8A4A36); for r in 0..8 { let y = r * 14; s.fill(0, y, 320, 1, 0xC9B8A8); let off = if r % 2 == 0 { 0 } else { 20 }; for k in 0..6 { s.fill(off + k * 40, y, 1, 14, 0xC9B8A8); } } }
        "wall.waves" => { s.gradient(0, 0, 320, 114, 0x24425A, 0x1B3346); for r in 0..4 { for k in 0..11 { s.arc(k * 20 + (r % 2) * 10, 22 + r * 26, 10, 2, 192, 64, 0x3A6680); } } }
        "wall.diamond" => { s.gradient(0, 0, 320, 114, 0x3A2F4A, 0x2C2338); for r in 0..3 { for k in 0..5 { let (x, y) = (20 + k * 44 + (r % 2) * 22, 18 + r * 34); s.triangle([(x - 8, y), (x + 8, y), (x, y - 12)], 0x4E3F66); s.triangle([(x - 8, y), (x + 8, y), (x, y + 12)], 0x4E3F66); } } }
        "wall.pink" => pastel(s, 0xF9C6D3, 0xE8A8BA),
        "wall.mint" => pastel(s, 0xBDEBD7, 0x9DD5BE),
        "wall.sky" => pastel(s, 0xBFE3F7, 0x9CCBEA),
        "wall.lemon" => pastel(s, 0xFBEAA0, 0xEBD27E),
        "wall.lilac" => pastel(s, 0xD9C8F2, 0xC2AEE3),
        "wall.plaid" => { s.fill(0, 0, 320, 114, 0x6B2E2E); for x in (0..320).step_by(40) { s.tint(x, 0, 14, 114, 0x1F2937, 90); } for y in (0..114).step_by(38) { s.tint(0, y, 320, 12, 0x1F2937, 90); } for x in (20..320).step_by(40) { s.fill(x, 0, 1, 114, 0xE8C66A); } }
        "wall.flowers" => { s.gradient(0, 0, 320, 114, 0x2E4A3A, 0x24392D); for (k, (x, y)) in [(20, 16), (80, 36), (140, 14), (190, 40), (40, 70), (110, 84), (170, 92), (12, 100)].iter().enumerate() {
            let pc = [0xF9A8D4, 0xFDE68A, 0xC4B5FD, 0xFCA5A5][k % 4];
            for (dx, dy) in [(-3, 0), (3, 0), (0, -3), (0, 3)] { s.circle(x + dx, y + dy, 2, pc); } s.circle(*x, *y, 1, 0xFFFFFF); } }
        "wall.clouds" => { s.gradient(0, 0, 320, 114, 0x8EC9EE, 0x6FB2E0); for (x, y) in [(30, 24), (120, 14), (190, 44), (70, 74), (160, 90)] { s.ellipse(x, y, 14, 5, 0xF0F8FF); s.ellipse(x - 6, y - 3, 7, 5, 0xF0F8FF); s.ellipse(x + 5, y - 4, 8, 5, 0xF0F8FF); } }
        "wall.galaxy" => { s.gradient(0, 0, 320, 114, 0x1A0B3A, 0x0B0620); s.tint(40, 20, 140, 50, 0xC026D3, 40); s.tint(100, 50, 120, 40, 0x2563EB, 40); s.stars(11, 70, 0xFFFFFF);
            s.circle(170, 26, 8, 0xF59E0B); s.ellipse(170, 26, 14, 3, 0xFDE68A); s.circle(170, 26, 7, 0xF59E0B); s.circle(40, 84, 5, 0x60A5FA); }
        "wall.gold" => { s.gradient(0, 0, 320, 114, 0x6B5320, 0x4A3912); for r in 0..3 { for k in 0..5 { let (x, y) = (20 + k * 44 + (r % 2) * 22, 18 + r * 34); s.line(x - 8, y, x, y - 12, 1, 0xE8C66A); s.line(x, y - 12, x + 8, y, 1, 0xE8C66A); s.line(x - 8, y, x, y + 12, 1, 0xE8C66A); s.line(x, y + 12, x + 8, y, 1, 0xE8C66A); } } }
        // ---------------------------------------------------------------- floors
        "floor.oak" => planks(s, 0x6B4A33, 0x4A3222, 0x3E2A1C),
        "floor.dark" => planks(s, 0x3E2A1E, 0x2A1C14, 0x1E140E),
        "floor.light" => planks(s, 0xC9A97E, 0xA88862, 0x8C6E4C),
        "floor.cherry" => planks(s, 0x8A3B2A, 0x66291D, 0x4E1F16),
        "floor.sand" => { s.gradient(0, 114, 320, 58, 0xE6CFA0, 0xD1B582); s.stars(5, 30, 0xC4A574); }
        "floor.tiles" => checker(s, 0xE5E7EB, 0x374151, 14),
        "floor.pinktile" => checker(s, 0xFBCFE8, 0xF9A8D4, 14),
        "floor.minttile" => checker(s, 0xD1FAE5, 0x86EFAC, 14),
        "floor.carpet" => { s.gradient(0, 114, 320, 58, 0x8B3A4A, 0x6B2A38); s.stars(3, 40, 0x9E4A5A); }
        "floor.bluecarp" => { s.gradient(0, 114, 320, 58, 0x34508A, 0x263C6A); s.stars(4, 40, 0x44609A); }
        "floor.grass" => { s.gradient(0, 114, 320, 58, 0x5FA04E, 0x3F7A34); for k in 0..20 { let x = 8 + k * 16; s.line(x, 128 + (k % 3) * 10, x + 2, 122 + (k % 3) * 10, 1, 0x7CC46A); } }
        "floor.stone" => { s.fill(0, 114, 320, 58, 0x6B7280); for (k, x) in (0..320).step_by(40).enumerate() { for r in 0..3i32 { s.rounded(x + (r % 2) * 20 + 2, 116 + r * 18, 36, 15, 5, if (k as i32 + r) % 2 == 0 { 0x8A919C } else { 0x7C8390 }); } } }
        "floor.marble" => { s.gradient(0, 114, 320, 58, 0xF1F1F4, 0xD9DAE0); for (x0, y0, x1, y1) in [(10, 120, 80, 150), (120, 116, 180, 160), (220, 130, 300, 118), (260, 160, 310, 140)] { s.line(x0, y0, x1, y1, 1, 0xB8BAC4); } }
        "floor.parquet" => { s.fill(0, 114, 320, 58, 0x8C6239); for r in 0..3 { for k in 0..16 { let (x, y) = (k * 20, 114 + r * 20); if (k + r) % 2 == 0 { s.fill(x + 1, y + 1, 18, 8, 0xA67646); } else { s.fill(x + 1, y + 1, 8, 18, 0x9C6E40); } } } }
        "floor.cloud" => { s.gradient(0, 114, 320, 58, 0xBFE3F7, 0x9CCBEA); for (x, y) in [(20, 130), (90, 150), (170, 128), (250, 152), (300, 126)] { s.ellipse(x, y, 22, 7, 0xFFFFFF); s.ellipse(x + 8, y - 4, 10, 6, 0xFFFFFF); } }
        "floor.candy" => { s.fill(0, 114, 320, 58, 0xFCE7F3); for x in (-40..320).step_by(22) { s.line(x, 172, x + 40, 114, 6, 0xF9A8D4); } }
        // ---------------------------------------------------------------- rugs
        "rug.none" => {}
        "rug.round" => { s.ellipse(112, 130, 58, 11, mix(acc, 0x3A2A22, 0.45)); s.ellipse(112, 130, 50, 8, mix(acc, 0x3A2A22, 0.2)); }
        "rug.pink" | "rug.blue" | "rug.green" => { let c0 = match id { "rug.pink" => 0xF472B6, "rug.blue" => 0x60A5FA, _ => 0x4ADE80 }; s.ellipse(112, 130, 58, 11, mix(c0, 0x3A2A22, 0.4)); s.ellipse(112, 130, 50, 8, c0); s.ellipse(112, 130, 30, 4, mix(c0, 0xFFFFFF, 0.3)); }
        "rug.rainbow" => for (k, col) in [0xF87171, 0xFBBF24, 0x4ADE80, 0x60A5FA, 0xC084FC].iter().enumerate() { s.ellipse(112, 130, 60 - k as i32 * 10, 12 - k as i32 * 2, *col); },
        "rug.fluffy" => { s.ellipse(112, 130, 56, 10, 0xF3F4F6); for k in 0..12 { let a = k as f32 * std::f32::consts::TAU / 12.0; s.circle(112 + (56.0 * a.cos()) as i32, 130 + (10.0 * a.sin()) as i32, 4, 0xF3F4F6); } s.ellipse(112, 130, 44, 6, 0xFFFFFF); }
        "rug.heart" => { s.ellipse(94, 126, 26, 8, 0xEC4899); s.ellipse(130, 126, 26, 8, 0xEC4899); s.triangle([(68, 128), (156, 128), (112, 142)], 0xEC4899); s.ellipse(112, 130, 30, 5, 0xF472B6); }
        "rug.star" => { s.ellipse(112, 130, 54, 10, 0x1E3A8A); s.triangle([(70, 134), (154, 134), (112, 120)], 0xFBBF24); s.triangle([(84, 124), (140, 124), (112, 140)], 0xFBBF24); }
        "rug.striped" => for (k, col) in [0x7C3AED, 0xFDE68A, 0x7C3AED, 0xFDE68A].iter().enumerate() { s.ellipse(112, 130, 58 - k as i32 * 13, 11 - k as i32 * 2, *col); },
        "rug.checks" => { s.ellipse(112, 130, 58, 11, 0x991B1B); for k in 0..7 { s.fill(68 + k * 13, 124 + (k % 2) * 6, 6, 6, 0xF3F4F6); } }
        "rug.leaf" => { s.ellipse(112, 130, 58, 11, 0x166534); s.ellipse(112, 130, 50, 8, 0x22C55E); s.line(60, 130, 164, 130, 2, 0x166534); for k in 0..5 { let x = 76 + k * 18; s.line(x, 130, x + 8, 124, 1, 0x166534); s.line(x, 130, x + 8, 136, 1, 0x166534); } }
        "rug.gold" => { s.ellipse(112, 130, 60, 12, 0x7F1D1D); s.ellipse(112, 130, 54, 9, 0xB91C1C); s.ellipse(112, 130, 40, 6, 0xE8C66A); s.ellipse(112, 130, 30, 4, 0xB91C1C); for x in [50, 174] { for k in 0..3 { s.fill(x - 2 + k * 2, 128, 1, 6, 0xE8C66A); } } }
        "rug.paw" => { s.ellipse(112, 130, 58, 11, 0xD6B48A); for cx in [88, 136] { s.ellipse(cx, 132, 6, 4, 0x6B4A33); for dx in [-6, -2, 2, 6] { s.circle(cx + dx, 125, 2, 0x6B4A33); } } }
        // ---------------------------------------------------------------- string lights (daytime look; they glow at night)
        "lights.none" => {}
        "lights.fairy" | "lights.rainbow" => { for k in 0..3 { s.line(k * 70, 6, k * 70 + 70, 6, 1, 0x2A2A2A); } for k in 0..15 {
            let x = 6 + k * 14; let y = 6 + ((k % 5) as i32 - 2).abs();
            s.circle(x, y + 3, 2, if id == "lights.fairy" { 0xFFE7B0 } else { [0xF87171, 0xFBBF24, 0x4ADE80, 0x60A5FA, 0xC084FC][k as usize % 5] }); } }
        "lights.flags" => { s.line(0, 4, 212, 4, 1, 0x3A3A3A); for k in 0..11 { let x = 4 + k * 19; s.triangle([(x, 4), (x + 14, 4), (x + 7, 16)], [0xF87171, 0xFBBF24, 0x60A5FA, 0x4ADE80, 0xF472B6][k as usize % 5]); } }
        "lights.lantern" => { s.line(0, 4, 212, 4, 1, 0x3A3A3A); for (k, x) in [30, 80, 130, 180].iter().enumerate() { s.fill(*x, 4, 1, 6, 0x3A3A3A); s.rounded(x - 6, 10, 13, 13, 5, [0xF87171, 0xFBBF24, 0xF472B6, 0x60A5FA][k]); s.fill(x - 3, 9, 7, 2, 0x3A3A3A); } }
        "lights.stars" => { s.line(0, 6, 212, 6, 1, 0x3A3A3A); for k in 0..7 { star(s, 14 + k * 30, 14, 4, 0xFDE68A); } }
        "lights.hearts" => { s.line(0, 6, 212, 6, 1, 0x3A3A3A); for k in 0..7 { heart(s, 14 + k * 30, 11, 3, if k % 2 == 0 { 0xF472B6 } else { 0xF87171 }); } }
        "lights.vines" => { s.line(0, 6, 212, 10, 2, 0x166534); for k in 0..12 { s.ellipse(8 + k * 17, 10 + (k % 2) * 4, 4, 2, 0x22C55E); } }
        "lights.bulbs" => for x in [40, 100, 160] { s.fill(x, 0, 1, 20, 0x3A3A3A); s.fill(x - 2, 19, 5, 3, 0x6B7280); s.circle(x, 26, 4, 0xFFF3C4); },
        "lights.disco" => { s.fill(110, 0, 1, 4, 0x6B7280); s.circle(110, 10, 7, 0x9CA3AF); for k in 0..3 { s.fill(103, 6 + k * 4, 14, 1, 0x6B7280); s.fill(106 + k * 4, 3, 1, 14, 0x6B7280); } }
        "lights.aurora" => { s.tint(0, 0, 320, 18, 0x34D399, 35); s.tint(0, 10, 320, 14, 0xA78BFA, 30); }
        // ---------------------------------------------------------------- window (the window itself is always there)
        _ if id.starts_with("window.") => {
            s.rounded(8, 16, 50, 50, 6, 0x5B4636);
            if id == "window.stained" {
                for (k, (x, y)) in [(12, 20), (33, 20), (12, 41), (33, 41)].iter().enumerate() { s.gradient(*x, *y, 21, 21, [0xF87171, 0x60A5FA, 0xFBBF24, 0x4ADE80][k], [0xB91C1C, 0x1D4ED8, 0xB45309, 0x15803D][k]); }
                s.circle(33, 41, 6, 0xC084FC);
            } else { sky(s, c); }
            s.fill(32, 20, 2, 42, 0x5B4636); s.fill(12, 40, 42, 2, 0x5B4636);
            s.fill(4, 66, 58, 4, 0x6B5444);
            match id {
                "window.redcurt" => drapes(s, 0xB91C1C), "window.bluecurt" => drapes(s, 0x1D4ED8),
                "window.pinkcurt" => drapes(s, 0xEC4899), "window.greencurt" => drapes(s, 0x15803D),
                "window.flowers" => { s.rounded(8, 68, 50, 8, 2, 0x8B5A2B); for (k, x) in [14, 24, 34, 44, 52].iter().enumerate() { s.fill(*x, 62, 1, 7, 0x15803D); s.circle(*x, 61, 3, [0xF472B6, 0xFBBF24, 0xF87171, 0xC084FC, 0xFFFFFF][k]); } }
                "window.kitty" => { s.ellipse(40, 60, 8, 6, 0x1F2937); s.circle(40, 51, 5, 0x1F2937); s.triangle([(36, 48), (38, 43), (40, 48)], 0x1F2937); s.triangle([(40, 48), (42, 43), (44, 48)], 0x1F2937); s.line(47, 64, 54, 56, 2, 0x1F2937); s.circle(38, 51, 1, 0xFDE047); s.circle(42, 51, 1, 0xFDE047); }
                "window.plant" => { pot(s, 20, 66, 10, 7, 0xC2410C); s.ellipse(17, 56, 4, 3, 0x22C55E); s.ellipse(23, 55, 4, 3, 0x22C55E); s.ellipse(20, 52, 3, 3, 0x16A34A); }
                "window.blinds" => for k in 0..6 { s.fill(12, 20 + k * 4, 42, 3, 0xE5E7EB); },
                "window.ivy" => { s.line(6, 14, 60, 14, 2, 0x166534); s.line(60, 14, 60, 60, 2, 0x166534); for (x, y) in [(10, 14), (24, 15), (40, 14), (54, 15), (60, 26), (59, 40), (61, 52)] { s.ellipse(x, y + 2, 3, 2, 0x22C55E); } }
                "window.owl" => { s.ellipse(22, 58, 7, 8, 0x8B5A2B); s.circle(19, 54, 3, 0xFFFFFF); s.circle(25, 54, 3, 0xFFFFFF); s.circle(19, 54, 1, 0x111111); s.circle(25, 54, 1, 0x111111); s.triangle([(21, 57), (23, 57), (22, 60)], 0xF59E0B); s.triangle([(15, 50), (18, 50), (16, 46)], 0x8B5A2B); s.triangle([(26, 50), (29, 50), (28, 46)], 0x8B5A2B); }
                _ => {}
            }
        }
        // ---------------------------------------------------------------- wall art (166-208 x 22-58)
        "art.mountain" => { frame(s, 170, 28, 32, 24, 0x6B5444); s.gradient(170, 28, 32, 24, 0x86EFAC, 0x22C55E); s.triangle([(173, 50), (182, 36), (191, 50)], 0x15803D); s.triangle([(184, 50), (192, 40), (200, 50)], 0x166534); }
        "art.sunset" => { frame(s, 170, 28, 32, 24, 0x6B5444); s.gradient(170, 28, 32, 16, 0xF97316, 0xA855F7); s.half(186, 44, 6, true, 0xFDE047); s.half(186, 44, 6, false, 0xFDE047); s.fill(170, 44, 32, 8, 0x1E3A8A); }
        "art.ocean" => { frame(s, 170, 28, 32, 24, 0xE5E7EB); s.gradient(170, 28, 32, 24, 0x7DD3FC, 0x0369A1); s.triangle([(180, 44), (190, 44), (185, 34)], 0xFFFFFF); s.fill(179, 44, 12, 3, 0x7C2D12); }
        "art.clock" => {
            s.circle(186, 40, 15, 0x6B5444); s.circle(186, 40, 13, 0xF8FAFC);
            for k in 0..4 { let a = k as f32 * std::f32::consts::FRAC_PI_2; s.circle(186 + (10.0 * a.sin()) as i32, 40 - (10.0 * a.cos()) as i32, 1, 0x374151); }
            let now = chrono::Local::now(); use chrono::Timelike;
            let (h, m) = (now.hour() % 12, now.minute());
            let ha = (h as f32 + m as f32 / 60.0) / 12.0 * std::f32::consts::TAU; let ma = m as f32 / 60.0 * std::f32::consts::TAU;
            s.line(186, 40, 186 + (6.0 * ha.sin()) as i32, 40 - (6.0 * ha.cos()) as i32, 2, 0x111827);
            s.line(186, 40, 186 + (10.0 * ma.sin()) as i32, 40 - (10.0 * ma.cos()) as i32, 1, 0x111827);
        }
        "art.heart" => { frame(s, 172, 28, 28, 24, 0xF9A8D4); s.fill(172, 28, 28, 24, 0xFDF2F8); heart(s, 186, 36, 5, 0xEC4899); }
        "art.mirror" => { s.ellipse(186, 40, 14, 18, 0xD1D5DB); s.ellipse(186, 40, 11, 15, 0xBAE6FD); s.line(180, 32, 184, 28, 2, 0xFFFFFF); }
        "art.poster" => { s.fill(172, 24, 28, 34, 0x1E3A8A); star(s, 186, 38, 8, 0xFDE68A); s.circle(176, 28, 1, 0xFFFFFF); s.circle(196, 52, 1, 0xFFFFFF); s.circle(194, 30, 1, 0xFFFFFF); s.fill(180, 25, 12, 2, 0xD1D5DB); }
        "art.shelf" => { s.fill(166, 52, 42, 4, 0x8B5A2B); for (k, (x, h)) in [(170, 18), (175, 22), (180, 16), (185, 20)].iter().enumerate() { s.fill(*x, 52 - h, 4, *h, [0xF87171, 0x60A5FA, 0xFBBF24, 0x4ADE80][k]); } pot(s, 200, 52, 8, 6, 0xC2410C); s.ellipse(200, 42, 5, 4, 0x22C55E); }
        "art.plantshelf" => { s.fill(166, 52, 42, 4, 0x8B5A2B); pot(s, 176, 52, 10, 8, 0xE5E7EB); s.ellipse(173, 40, 4, 5, 0x22C55E); s.ellipse(179, 40, 4, 5, 0x16A34A); pot(s, 198, 52, 10, 8, 0xC2410C); s.line(198, 44, 192, 58, 2, 0x22C55E); s.line(198, 44, 204, 60, 2, 0x22C55E); }
        "art.cat" => { frame(s, 172, 28, 28, 24, 0x6B5444); s.fill(172, 28, 28, 24, 0xFDE68A); s.circle(186, 42, 7, 0xF97316); s.triangle([(180, 38), (182, 31), (185, 37)], 0xF97316); s.triangle([(187, 37), (190, 31), (192, 38)], 0xF97316); s.circle(184, 41, 1, 0x111111); s.circle(189, 41, 1, 0x111111); }
        "art.rainbow" => { frame(s, 170, 28, 32, 24, 0xF8FAFC); s.fill(170, 28, 32, 24, 0xE0F2FE); for (k, col) in [0xF87171, 0xFBBF24, 0x4ADE80, 0x60A5FA].iter().enumerate() { s.arc(186, 50, 14 - k as i32 * 3, 3, 192, 64, *col); } }
        "art.music" => { s.fill(172, 26, 28, 30, 0xFEF3C7); for k in 0..4 { s.fill(174, 32 + k * 5, 24, 1, 0x9CA3AF); } s.circle(180, 46, 3, 0x111827); s.fill(182, 34, 1, 12, 0x111827); s.circle(192, 42, 3, 0x111827); s.fill(194, 30, 1, 12, 0x111827); s.fill(182, 34, 13, 2, 0x111827); }
        "art.moon" => { frame(s, 170, 28, 32, 24, 0x374151); s.fill(170, 28, 32, 24, 0x0F172A); s.circle(184, 40, 8, 0xFDE68A); s.circle(188, 37, 7, 0x0F172A); s.circle(196, 32, 1, 0xFFFFFF); s.circle(176, 48, 1, 0xFFFFFF); }
        "art.flower" => { frame(s, 172, 26, 28, 30, 0x6B5444); s.fill(172, 26, 28, 30, 0xF0FDF4); s.rounded(182, 44, 8, 10, 2, 0x60A5FA); for (k, (x, y)) in [(181, 36), (186, 32), (191, 37)].iter().enumerate() { s.fill(186, 38, 1, 8, 0x15803D); s.circle(*x, *y, 3, [0xF472B6, 0xFBBF24, 0xF87171][k]); } }
        "art.mona" => { frame(s, 170, 24, 32, 32, 0xD4A537); s.rounded(169, 23, 34, 34, 3, 0xB8860B); s.gradient(172, 26, 28, 28, 0x5B6B3A, 0x2F3A20); s.ellipse(186, 37, 5, 6, 0xE0B98A); s.ellipse(186, 33, 6, 4, 0x3E2A1C); s.triangle([(176, 54), (196, 54), (186, 42)], 0x3E2A1C); }
        "art.goldframe" => { s.rounded(164, 22, 46, 36, 4, 0xD4A537); s.rounded(167, 25, 40, 30, 2, 0xB8860B); s.gradient(169, 27, 36, 26, 0x7DD3FC, 0xBBF7D0); s.circle(198, 32, 3, 0xFDE047); s.triangle([(170, 52), (182, 36), (194, 52)], 0x16A34A); s.triangle([(184, 52), (196, 40), (204, 52)], 0x15803D); }
        // ---------------------------------------------------------------- left of the pet (4-66 x 74-132)
        "left.none" => {}
        "left.lamp" => { s.ellipse(34, 130, 10, 3, 0x374151); s.fill(33, 84, 2, 46, 0x374151); s.triangle([(22, 84), (46, 84), (38, 70)], 0xFDE68A); s.triangle([(22, 84), (30, 70), (38, 70)], 0xFDE68A); }
        "left.books" => { s.fill(10, 76, 48, 56, 0x6B4A33); s.fill(13, 79, 42, 50, 0x4A3222); for sh in 0..3 { let y = 79 + sh * 17; s.fill(13, y + 15, 42, 2, 0x6B4A33);
            for k in 0..6 { s.fill(15 + k * 6, y + 3 + (k % 3), 5, 12 - (k % 3), [0xF87171, 0x60A5FA, 0xFBBF24, 0x4ADE80, 0xC084FC, 0xF472B6][((k + sh * 2) % 6) as usize]); } } }
        "left.monstera" => { pot(s, 34, 132, 20, 16, 0xE5E7EB); for (x, y, rx) in [(24, 104, 10), (44, 100, 11), (34, 90, 10), (20, 88, 8), (48, 86, 8)] { s.ellipse(x, y, rx, 7, 0x15803D); s.line(x - rx + 3, y, x + rx - 3, y, 1, 0x166534); } }
        "left.cactus" => { pot(s, 34, 132, 18, 14, 0xC2410C); s.rounded(29, 88, 10, 32, 5, 0x16A34A); s.rounded(20, 98, 8, 14, 4, 0x16A34A); s.rounded(40, 94, 8, 14, 4, 0x16A34A); s.circle(34, 87, 3, 0xF472B6); }
        "left.teddy" => { s.circle(34, 118, 13, 0x92400E); s.circle(34, 98, 10, 0x92400E); s.circle(26, 90, 4, 0x92400E); s.circle(42, 90, 4, 0x92400E); s.ellipse(34, 101, 4, 3, 0xD6B48A); s.circle(31, 96, 1, 0x111111); s.circle(37, 96, 1, 0x111111); s.circle(21, 120, 5, 0x92400E); s.circle(47, 120, 5, 0x92400E); s.ellipse(34, 120, 6, 7, 0xD6B48A); }
        "left.guitar" => { s.line(40, 80, 30, 114, 4, 0x4A3222); s.rounded(36, 74, 8, 10, 2, 0x3E2A1C); s.circle(28, 122, 9, 0xB45309); s.circle(31, 110, 7, 0xB45309); s.circle(29, 118, 3, 0x3E2A1C); }
        "left.beanred" => beanbag(s, 0xDC2626),
        "left.beanblue" => beanbag(s, 0x2563EB),
        "left.snake" => { pot(s, 34, 132, 18, 14, 0x374151); for (x, h, c0) in [(26, 34, 0x15803D), (31, 44, 0x166534), (37, 40, 0x15803D), (42, 30, 0x166534)] { s.triangle([(x - 3, 118), (x + 3, 118), (x, 118 - h)], c0); } }
        "left.fern" => { pot(s, 34, 132, 18, 14, 0x8B5A2B); for (x, y) in [(20, 112), (48, 112), (24, 100), (44, 100), (34, 94), (28, 106), (40, 106), (34, 104)] { s.ellipse(x, y, 7, 3, 0x22C55E); } }
        "left.tv" => { s.fill(16, 120, 2, 12, 0x3E2A1C); s.fill(46, 120, 2, 12, 0x3E2A1C); s.rounded(10, 90, 44, 32, 5, 0x7C4A2A); s.rounded(14, 94, 36, 22, 4, 0x1F2937); s.line(26, 90, 20, 78, 1, 0x9CA3AF); s.line(36, 90, 44, 78, 1, 0x9CA3AF); s.circle(50, 104, 1, 0xFBBF24); }
        "left.drawers" => { s.rounded(10, 90, 48, 42, 3, 0xA16207); for k in 0..3 { s.fill(13, 93 + k * 13, 42, 11, 0xCA8A04); s.circle(34, 98 + k * 13, 1, 0x713F12); } pot(s, 22, 90, 8, 6, 0xE5E7EB); s.ellipse(22, 82, 4, 4, 0x22C55E); }
        "left.robot" => { s.fill(32, 74, 2, 6, 0x9CA3AF); s.circle(33, 74, 2, 0xF87171); s.rounded(22, 80, 22, 16, 4, 0x9CA3AF); s.circle(28, 86, 3, 0x1F2937); s.circle(38, 86, 3, 0x1F2937); s.rounded(20, 98, 26, 24, 4, 0x6B7280); s.fill(26, 104, 14, 8, 0x374151); s.fill(24, 122, 6, 10, 0x6B7280); s.fill(36, 122, 6, 10, 0x6B7280); }
        "left.harp" => { s.arc(36, 104, 24, 4, 200, 20, 0xD4A537); s.line(16, 128, 50, 82, 4, 0xD4A537); for k in 0..6 { s.line(20 + k * 5, 124 - k * 6, 20 + k * 5, 90 + k * 2, 1, 0xF8FAFC); } }
        // ---------------------------------------------------------------- right of the pet (186-214 x 70-128)
        "right.none" => {}
        "right.plant" => { s.rounded(192, 104, 16, 22, 4, 0xB45309); s.ellipse(200, 98, 10, 8, 0x16A34A); s.ellipse(194, 92, 6, 6, 0x22C55E); s.ellipse(206, 91, 6, 6, 0x22C55E); }
        "right.sunflower" => { pot(s, 200, 128, 14, 12, 0xC2410C); s.fill(199, 86, 2, 30, 0x15803D); s.ellipse(194, 104, 5, 2, 0x22C55E); s.ellipse(206, 98, 5, 2, 0x22C55E); s.circle(200, 84, 9, 0xFBBF24); s.circle(200, 84, 4, 0x78350F); }
        "right.fish" => { s.fill(190, 118, 22, 10, 0x6B4A33); s.circle(201, 106, 12, 0xBAE6FD); s.circle(201, 108, 10, 0x7DD3FC); s.ellipse(200, 106, 4, 3, 0xF97316); s.triangle([(204, 106), (208, 103), (208, 109)], 0xF97316); }
        "right.candle" => { for (x, h) in [(192, 16), (200, 22), (208, 12)] { s.fill(x - 3, 126 - h, 6, h, 0xFEF3C7); s.ellipse(x, 126 - h - 4, 2, 3, 0xFB923C); } s.ellipse(200, 127, 14, 2, 0x9CA3AF); }
        "right.tulips" => { pot(s, 200, 128, 16, 12, 0x60A5FA); for (k, x) in [193, 200, 207].iter().enumerate() { s.fill(*x, 96, 1, 22, 0x15803D); s.half(*x, 94, 4, true, [0xF87171, 0xF472B6, 0xFBBF24][k]); s.half(*x, 94, 4, false, [0xF87171, 0xF472B6, 0xFBBF24][k]); s.triangle([(x - 4, 94), (*x, 89), (x + 4, 94)], [0xF87171, 0xF472B6, 0xFBBF24][k]); } }
        "right.bonsai" => { s.rounded(188, 120, 26, 8, 2, 0x1E3A8A); s.line(200, 120, 196, 104, 3, 0x78350F); s.line(198, 110, 206, 100, 2, 0x78350F); s.ellipse(194, 100, 9, 5, 0x15803D); s.ellipse(207, 96, 8, 5, 0x16A34A); }
        "right.mushroom" => { s.rounded(197, 104, 6, 22, 2, 0xFEF3C7); s.half(200, 104, 11, true, 0xDC2626); s.half(200, 104, 11, false, 0xDC2626); s.circle(196, 99, 2, 0xFFFFFF); s.circle(204, 98, 2, 0xFFFFFF); s.circle(200, 96, 1, 0xFFFFFF); }
        "right.globe" => { s.fill(194, 124, 12, 3, 0x6B4A33); s.fill(199, 112, 2, 12, 0x6B4A33); s.circle(200, 102, 10, 0x3B82F6); s.ellipse(197, 99, 4, 3, 0x22C55E); s.ellipse(203, 106, 3, 2, 0x22C55E); s.arc(200, 102, 12, 2, 128, 0, 0xD4A537); }
        "right.minicac" => { pot(s, 200, 128, 12, 10, 0xF472B6); s.rounded(196, 104, 8, 16, 4, 0x16A34A); s.circle(200, 103, 2, 0xFDE047); }
        "right.vase" => { s.rounded(194, 108, 12, 20, 5, 0x0EA5E9); s.fill(197, 104, 6, 6, 0x0EA5E9); for (k, (x, y)) in [(194, 92), (200, 88), (206, 94)].iter().enumerate() { s.line(200, 104, *x, y + 3, 1, 0x15803D); s.circle(*x, *y, 3, [0xF9A8D4, 0xFFFFFF, 0xC4B5FD][k]); } }
        "right.lamp" => { s.fill(188, 116, 26, 3, 0x8B5A2B); s.fill(190, 119, 2, 9, 0x8B5A2B); s.fill(210, 119, 2, 9, 0x8B5A2B); s.fill(199, 100, 2, 16, 0x374151); s.triangle([(190, 100), (210, 100), (200, 88)], 0xFDE68A); }
        "right.crystal" => { s.fill(192, 118, 16, 8, 0xD4A537); s.triangle([(192, 118), (208, 118), (200, 112)], 0xB8860B); s.circle(200, 106, 9, 0xA78BFA); s.circle(197, 102, 2, 0xEDE9FE); }
        "right.chest" => { s.rounded(188, 104, 26, 22, 3, 0x92400E); s.half(201, 106, 13, true, 0x78350F); s.half(201, 106, 13, false, 0x78350F); s.fill(188, 104, 26, 3, 0xD4A537); s.fill(199, 104, 4, 22, 0xD4A537); for x in [192, 197, 206] { s.circle(x, 100, 2, 0xFBBF24); } }
        // ---------------------------------------------------------------- the corner (218-316 x 104-146)
        "corner.none" => {}
        "corner.bedpink" => bed(s, 0xF472B6),
        "corner.bedblue" => bed(s, 0x60A5FA),
        "corner.chair" => armchair(s, 0xB45309),
        "corner.greenchair" => armchair(s, 0x15803D),
        "corner.fire" => { s.fill(224, 104, 84, 42, 0x9CA3AF); s.fill(220, 102, 92, 6, 0xE5E7EB); s.rounded(240, 116, 52, 30, 6, 0x1F2937); s.fill(248, 138, 36, 4, 0x78350F);
            for (x, h) in [(258, 14), (266, 20), (274, 12)] { s.triangle([(x - 5, 140), (x + 5, 140), (x, 140 - h)], 0xF97316); } pot(s, 230, 102, 8, 8, 0xE5E7EB); s.ellipse(230, 92, 4, 4, 0x22C55E); }
        "corner.bigplant" => { pot(s, 266, 146, 26, 18, 0xE5E7EB); for (x0, y0) in [(244, 104), (290, 106), (256, 100), (280, 100), (266, 104)] { s.line(266, 128, x0, y0, 2, 0x15803D); s.ellipse(x0, y0, 8, 4, 0x16A34A); } }
        "corner.gifts" => { for (x, y, w, h, c0, r) in [(228, 124, 24, 22, 0xF87171, 0xFDE68A), (256, 116, 28, 30, 0x60A5FA, 0xF472B6), (288, 128, 22, 18, 0x4ADE80, 0xFFFFFF)] {
            s.fill(x, y, w, h, c0); s.fill(x + w / 2 - 2, y, 4, h, r); s.fill(x, y + h / 2 - 2, w, 4, r); s.circle(x + w / 2 - 4, y - 2, 3, r); s.circle(x + w / 2 + 4, y - 2, 3, r); } }
        "corner.xmas" => { s.fill(264, 136, 6, 10, 0x78350F); for (k, w) in [24, 18, 12].iter().enumerate() { let y = 136 - k as i32 * 12; s.triangle([(267 - w, y), (267 + w, y), (267, y - 18)], 0x15803D); } star(s, 267, 102, 4, 0xFDE047); for (x, y) in [(258, 112), (272, 120), (262, 128), (276, 134), (254, 136)] { s.circle(x, y, 2, 0xF87171); } }
        "corner.sofa" => { s.rounded(222, 108, 92, 22, 8, 0x6D28D9); s.rounded(220, 122, 96, 20, 8, 0x7C3AED); s.rounded(222, 116, 12, 26, 5, 0x5B21B6); s.rounded(302, 116, 12, 26, 5, 0x5B21B6); s.rounded(240, 112, 16, 12, 4, 0xFDE68A); s.rounded(282, 112, 16, 12, 4, 0xF9A8D4); s.fill(228, 142, 4, 4, 0x3E2A1C); s.fill(304, 142, 4, 4, 0x3E2A1C); }
        "corner.piano" => { s.fill(232, 104, 72, 34, 0x1F2937); s.fill(232, 104, 72, 4, 0x374151); s.fill(234, 124, 68, 8, 0xF8FAFC); for k in 0..10 { s.fill(238 + k * 7, 124, 3, 5, 0x111827); } s.fill(236, 138, 4, 8, 0x1F2937); s.fill(296, 138, 4, 8, 0x1F2937); s.fill(250, 110, 36, 8, 0xFEF3C7); }
        "corner.books" => for (k, (w, c0)) in [(40, 0xDC2626), (36, 0x2563EB), (44, 0x16A34A), (34, 0xF59E0B), (38, 0x7C3AED)].iter().enumerate() { s.rounded(250 + (k as i32 % 2) * 4, 140 - k as i32 * 7, *w, 7, 2, *c0); s.fill(252 + (k as i32 % 2) * 4, 142 - k as i32 * 7, w - 4, 2, 0xF8FAFC); },
        "corner.aquarium" => { s.fill(230, 136, 76, 10, 0x374151); s.rounded(226, 104, 84, 34, 3, 0x0EA5E9); s.gradient(228, 106, 80, 30, 0x38BDF8, 0x0369A1); s.fill(228, 130, 80, 6, 0xE6CFA0);
            for (x, y, col) in [(246, 116, 0xF97316), (276, 122, 0xFDE047), (292, 112, 0xF472B6)] { s.ellipse(x, y, 4, 3, col); s.triangle([(x + 3, y), (x + 7, y - 3), (x + 7, y + 3)], col); } for x in [236, 300] { s.line(x, 130, x - 2, 112, 2, 0x22C55E); } }
        "corner.throne" => { s.rounded(244, 98, 48, 44, 8, 0xD4A537); s.rounded(250, 104, 36, 26, 6, 0xB91C1C); s.rounded(240, 122, 56, 16, 5, 0xD4A537); s.rounded(246, 124, 44, 8, 3, 0xDC2626);
            for (x, col) in [(256, 0x60A5FA), (268, 0x4ADE80), (280, 0xF472B6)] { s.circle(x, 100, 3, col); } s.fill(244, 138, 6, 8, 0xB8860B); s.fill(286, 138, 6, 8, 0xB8860B); }
        _ => {}
    }
}

/// A small grave where the pet stood (it died).
pub fn grave(s: &mut Scene) {
    s.ellipse(112, 128, 30, 5, 0x3E5A2E);
    s.rounded(98, 84, 28, 42, 12, 0x9CA3AF);
    s.rounded(101, 87, 22, 36, 10, 0xB8BCC6);
    s.fill(110, 94, 4, 16, 0x6B7280); s.fill(105, 99, 14, 4, 0x6B7280);
    for (x, col) in [(92, 0xF472B6), (130, 0xFDE047), (86, 0xFFFFFF)] { s.fill(x, 118, 1, 8, 0x15803D); s.circle(x, 117, 3, col); }
}

#[cfg(test)]
mod tests {
    use nd104_core::pet_home::{CATALOG, SPOTS, spot_of};
    fn room_with(spots: Vec<String>, dead: bool) -> nd104_core::pet::RoomView { nd104_core::pet::RoomView { spots, dead, danger_h: Some(20.0) } }
    fn view() -> (Vec<String>, Vec<u8>) {
        let f: Vec<String> = ["Dumpling", "DANGER - 28 h left", "Please help me... a long one", "NEW PET", "MEDICINE", "SLEEP", "PRAISE >"].iter().map(|x| x.to_string()).collect();
        (f, vec![10, 20, 30, 40, 1, 0, 1, 7])
    }
    /// Every item draws, and the heaviest thing in every spot together (night, with the glow pass) still fits a scene.
    #[test]
    fn every_room_fits_a_scene() {
        let (f, n) = view();
        let mut heaviest: Vec<(usize, String)> = vec![(0, String::new()); SPOTS.len()];
        for i in CATALOG {
            let mut s = nd104_core::scene::Scene::new();
            let c = super::Ctx { acc: 0x2DD4BF, night: true, dusk: false, tick: 1 };
            super::item(&mut s, i.id, &c, false); super::item(&mut s, i.id, &c, true);
            assert!(!s.bytes.is_empty() || i.id.ends_with(".none") || i.id == "rug.none", "{} draws nothing", i.id);
            let k = SPOTS.iter().position(|x| x.0 == spot_of(i.id)).unwrap();
            if s.bytes.len() > heaviest[k].0 { heaviest[k] = (s.bytes.len(), i.id.to_string()); }
        }
        // measured in the real room at night (tint + glow pass), one spot at a time
        #[allow(unused_unsafe)] unsafe { std::env::set_var("ND104_HOUR", "22"); }
        let base: Vec<String> = SPOTS.iter().map(|s| format!("{}.none", s.0)).map(|id| if nd104_core::pet_home::item(&id).is_some() { id } else { nd104_core::pet_home::default_for(id.split('.').next().unwrap()).to_string() }).collect();
        let size = |spots: Vec<String>| crate::pagescenes::pet_room(&f, &n, 1, &room_with(spots, false)).bytes.len();
        let b0 = size(base.clone());
        let mut worst = base.clone();
        for (k, _) in SPOTS.iter().enumerate() {
            let best = CATALOG.iter().filter(|i| spot_of(i.id) == SPOTS[k].0).max_by_key(|i| { let mut sp = base.clone(); sp[k] = i.id.to_string(); size(sp) }).unwrap();
            worst[k] = best.id.to_string();
        }
        let w = size(worst.clone());
        println!("base {b0} bytes, worst room {w} bytes: {worst:?}");
        let spots = worst;
        for dead in [false, true] {
            let sc = crate::pagescenes::pet_room(&f, &n, 1, &room_with(spots.clone(), dead));
            let night_bytes = sc.bytes.len();
            assert!(night_bytes <= 3000, "the heaviest room is {night_bytes} bytes: {heaviest:?}");
            assert!(nd104_core::scene::rasterize(&sc.bytes).1.len() <= 12);
        }
    }
}

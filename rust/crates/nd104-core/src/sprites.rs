//! The pets' pictures: 5 species x 4 stages x 9 moods, drawn once in pixel art with a "marker" body
//! colour that is swapped for the colour you pick, plus 32x32 item icons. All bundled in the program.
use image::{Rgb, RgbImage};

include!(concat!(env!("OUT_DIR"), "/pet_assets.rs"));

pub const SPECIES: [&str; 5] = ["sprout", "puff", "pip", "blub", "ember"];
pub const SPECIES_NAMES: [&str; 5] = ["Sprout (plant)", "Puff (fluffball)", "Pip (chick)", "Blub (droplet)", "Ember (flame)"];
pub const COLORS: [(&str, [u8; 3], [u8; 3]); 8] = [
    ("mint", [124, 220, 150], [88, 176, 112]), ("pink", [255, 168, 196], [214, 120, 152]),
    ("sky", [124, 190, 255], [84, 144, 214]), ("sun", [255, 210, 96], [214, 166, 60]),
    ("lilac", [190, 162, 255], [146, 118, 214]), ("peach", [255, 176, 128], [214, 132, 92]),
    ("snow", [236, 236, 242], [186, 186, 198]), ("charcoal", [118, 118, 130], [84, 84, 96])];
pub const ITEMS: [&str; 30] = ["mess", "riceball", "salad", "fish", "cake", "candy", "berry", "ball", "yarn", "blocks", "plush", "pill", "heart", "anger",
    "pizza", "sushi", "icecream", "cookie", "apple", "smoothie", "kite", "drum", "bubbles", "robot", "book",
    "goldapple", "starcandy", "potion", "rainbowkite", "robopal"];

/// Mood frame numbers.
pub const IDLE: usize = 0; pub const IDLE2: usize = 1; pub const HAPPY: usize = 2; pub const HAPPY2: usize = 3;
pub const EAT: usize = 4; pub const SLEEP: usize = 5; pub const SAD: usize = 6; pub const SICK: usize = 7; pub const NAUGHTY: usize = 8;

fn load(name: &str) -> Option<RgbImage> {
    PET_ASSETS.iter().find(|(n, _)| *n == name).and_then(|(_, b)| image::load_from_memory(b).ok()).map(|i| i.to_rgb8())
}

pub fn default_color(species: &str) -> &'static str {
    match species { "puff" => "pink", "pip" => "sun", "blub" => "sky", "ember" => "peach", _ => "mint" }
}

/// One mood frame (80x80), painted in `color`.
pub fn frame(species: &str, stage: &str, mood: usize, color: &str) -> RgbImage {
    let sp = if SPECIES.contains(&species) { species } else { "sprout" };
    let mut im = load(&format!("{sp}_{stage}_{mood}")).or_else(|| load(&format!("sprout_{stage}_{mood}"))).unwrap_or_else(|| RgbImage::new(80, 80));
    let (b, s) = COLORS.iter().find(|c| c.0 == color).map(|c| (c.1, c.2)).unwrap_or((COLORS[0].1, COLORS[0].2));
    for p in im.pixels_mut() {
        if p.0 == [1, 254, 1] { *p = Rgb(b) } else if p.0 == [1, 180, 1] { *p = Rgb(s) }
    }
    im
}

pub fn item(name: &str) -> RgbImage { load(&format!("item_{name}")).unwrap_or_else(|| RgbImage::new(32, 32)) }

/// Legacy helper: the 8 upload slots for a stage (0-6 moods, 7 the mess icon).
pub fn frames(stage: &str) -> Vec<RgbImage> {
    let mut v: Vec<RgbImage> = (0..7).map(|m| frame("sprout", stage, m, "mint")).collect();
    v.push(item("mess"));
    v
}

/// For drawn scenes (the pet's room): the dark tile / page background becomes see-through (magenta = the screen's
/// transparent colour), so the pet stands in its room instead of in a box.
pub fn cutout(mut im: RgbImage) -> RgbImage {
    for p in im.pixels_mut() { if matches!(p.0, [40, 40, 40] | [18, 18, 18] | [0, 0, 0]) { *p = Rgb([255, 0, 255]); } }
    im
}

/// Light theme: pictures drawn on the dark tile / page colours get the light ones instead.
pub fn themed(mut im: RgbImage) -> RgbImage {
    if crate::config::Config::load().str("firmware", "theme", "dark") != "light" { return im; }
    for p in im.pixels_mut() {
        match p.0 { [40, 40, 40] => *p = Rgb([227, 227, 220]), [18, 18, 18] => *p = Rgb([246, 246, 241]), _ => {} }
    }
    im
}

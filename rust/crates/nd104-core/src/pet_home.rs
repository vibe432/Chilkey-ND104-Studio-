//! The pet's house: what stands in each spot, what you own, and the catalogue (132 things; 18 rare ones are only
//! sold by the traveling merchant). Kept in its own file (pet_home.json) so the house, your collection and the
//! memories of pets that died survive a new pet.
use crate::paths;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The spots: (key, menu label).
pub const SPOTS: [(&str, &str); 9] = [("wall", "WALLS"), ("floor", "FLOOR"), ("rug", "RUG"), ("lights", "LIGHTS"), ("window", "WINDOW"),
                                       ("art", "WALL ART"), ("left", "LEFT"), ("right", "RIGHT"), ("corner", "CORNER")];

/// One thing for the house. `id` is "spot.name"; labels fit a menu tile with the price ("*MONSTR 18"; the test measures it).
#[derive(Clone, Copy, Debug)]
pub struct Item { pub id: &'static str, pub label: &'static str, pub price: u32, pub rare: bool }

const fn it(id: &'static str, label: &'static str, price: u32) -> Item { Item { id, label, price, rare: false } }
const fn rare(id: &'static str, label: &'static str, price: u32) -> Item { Item { id, label, price, rare: true } }

pub const CATALOG: &[Item] = &[
    // walls (20)
    it("wall.stripes", "STRIPES", 0), it("wall.plain", "PLAIN", 0), it("wall.dots", "DOTS", 8), it("wall.hearts", "HEARTS", 15),
    it("wall.stars", "STARS", 15), it("wall.checks", "CHECKS", 10), it("wall.wood", "WOOD", 20), it("wall.brick", "BRICK", 20),
    it("wall.waves", "WAVES", 12), it("wall.diamond", "DIAMND", 14), it("wall.pink", "PINK", 8), it("wall.mint", "MINT", 8),
    it("wall.sky", "SKY", 10), it("wall.lemon", "LEMON", 8), it("wall.lilac", "LILAC", 8), it("wall.plaid", "PLAID", 16),
    it("wall.flowers", "FLORAL", 18), it("wall.clouds", "CLOUDS", 18), rare("wall.galaxy", "GALAXY", 60), rare("wall.gold", "GOLD", 70),
    // floors (16)
    it("floor.oak", "OAK", 0), it("floor.dark", "DARK", 10), it("floor.light", "LIGHT", 10), it("floor.cherry", "CHERRY", 12),
    it("floor.tiles", "TILES", 14), it("floor.pinktile", "PKTILE", 14), it("floor.minttile", "MTILE", 14), it("floor.carpet", "CARPET", 15),
    it("floor.bluecarp", "BLURUG", 15), it("floor.grass", "GRASS", 20), it("floor.stone", "STONE", 16), it("floor.marble", "MARBLE", 22),
    it("floor.sand", "SAND", 18), it("floor.parquet", "PARQET", 20), rare("floor.cloud", "CLOUDS", 55), rare("floor.candy", "CANDY", 50),
    // rugs (14)
    it("rug.round", "ROUND", 0), it("rug.none", "NONE", 0), it("rug.pink", "PINK", 8), it("rug.blue", "BLUE", 8), it("rug.green", "GREEN", 8),
    it("rug.rainbow", "RAINBW", 20), it("rug.fluffy", "FLUFFY", 15), it("rug.heart", "HEART", 18), it("rug.star", "STAR", 18),
    it("rug.striped", "STRIPE", 12), it("rug.checks", "CHECKS", 12), it("rug.leaf", "LEAF", 14), rare("rug.gold", "GOLD", 50), rare("rug.paw", "PAWS", 45),
    // string lights (11)
    it("lights.none", "NONE", 0), it("lights.fairy", "FAIRY", 20), it("lights.rainbow", "RAINBW", 24), it("lights.flags", "FLAGS", 12),
    it("lights.lantern", "LANTRN", 25), it("lights.stars", "STARS", 22), it("lights.hearts", "HEARTS", 22), it("lights.vines", "VINES", 16),
    it("lights.bulbs", "BULBS", 18), rare("lights.disco", "DISCO", 65), rare("lights.aurora", "AURORA", 75),
    // window (12)
    it("window.plain", "PLAIN", 0), it("window.redcurt", "REDCRT", 12), it("window.bluecurt", "BLUCRT", 12), it("window.pinkcurt", "PNKCRT", 12),
    it("window.greencurt", "GRNCRT", 12), it("window.flowers", "FLORAL", 15), it("window.kitty", "KITTY", 30), it("window.plant", "PLANT", 10),
    it("window.blinds", "BLINDS", 10), it("window.ivy", "IVY", 14), rare("window.stained", "STAIND", 60), rare("window.owl", "OWL", 55),
    // wall art (16)
    it("art.mountain", "MOUNTN", 0), it("art.sunset", "SUNSET", 10), it("art.ocean", "OCEAN", 10), it("art.clock", "CLOCK", 12),
    it("art.heart", "HEART", 10), it("art.mirror", "MIRROR", 15), it("art.poster", "POSTER", 12), it("art.shelf", "SHELF", 18),
    it("art.plantshelf", "PLNTSH", 18), it("art.cat", "CATPIC", 14), it("art.rainbow", "RAINBW", 14), it("art.music", "MUSIC", 12),
    it("art.moon", "MOON", 14), it("art.flower", "FLOWER", 12), rare("art.mona", "MONA", 70), rare("art.goldframe", "GLDFRM", 60),
    // left of the pet (15)
    it("left.none", "NONE", 0), it("left.lamp", "LAMP", 15), it("left.books", "BOOKS", 22), it("left.monstera", "MONSTR", 18),
    it("left.cactus", "CACTUS", 10), it("left.teddy", "TEDDY", 20), it("left.guitar", "GUITAR", 25), it("left.beanred", "BEANBG", 18),
    it("left.beanblue", "BLUBAG", 18), it("left.snake", "SNAKE", 14), it("left.fern", "FERN", 14), it("left.tv", "TV", 30),
    it("left.drawers", "DRAWER", 20), rare("left.robot", "ROBOT", 70), rare("left.harp", "HARP", 65),
    // right of the pet (14)
    it("right.plant", "PLANT", 0), it("right.none", "NONE", 0), it("right.sunflower", "SUNFLR", 12), it("right.fish", "FISH", 25),
    it("right.candle", "CANDLE", 8), it("right.tulips", "TULIPS", 12), it("right.bonsai", "BONSAI", 20), it("right.mushroom", "FUNGI", 18),
    it("right.globe", "GLOBE", 16), it("right.minicac", "MINICAC", 8), it("right.vase", "VASE", 10), it("right.lamp", "TBLAMP", 15),
    rare("right.crystal", "CRYSTL", 60), rare("right.chest", "CHEST", 55),
    // the corner under the stats (14)
    it("corner.none", "NONE", 0), it("corner.bedpink", "PETBED", 25), it("corner.bedblue", "BLUBED", 25), it("corner.chair", "ARMCHR", 30),
    it("corner.greenchair", "GRNCHR", 30), it("corner.fire", "FIRE", 45), it("corner.bigplant", "BIGPLT", 20), it("corner.gifts", "GIFTS", 15),
    it("corner.xmas", "XMAS", 35), it("corner.sofa", "SOFA", 40), it("corner.piano", "PIANO", 45), it("corner.books", "BKPILE", 12),
    rare("corner.aquarium", "TANK", 75), rare("corner.throne", "THRONE", 80),
];

pub fn item(id: &str) -> Option<&'static Item> { CATALOG.iter().find(|i| i.id == id) }
pub fn spot_of(id: &str) -> &str { id.split('.').next().unwrap_or("") }
/// What a spot shows when nothing was chosen: the house as it always looked.
pub fn default_for(spot: &str) -> &'static str {
    match spot { "wall" => "wall.stripes", "floor" => "floor.oak", "rug" => "rug.round", "lights" => "lights.none", "window" => "window.plain",
                 "art" => "art.mountain", "left" => "left.none", "right" => "right.plant", _ => "corner.none" }
}
/// The things a spot can hold, in shop order.
pub fn for_spot(spot: &str) -> Vec<&'static Item> { CATALOG.iter().filter(|i| spot_of(i.id) == spot).collect() }
pub fn rares() -> Vec<&'static Item> { CATALOG.iter().filter(|i| i.rare).collect() }

/// A pet that died, remembered.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Grave { pub name: String, pub species: String, pub color: String, pub born: f64, pub died: f64 }

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Home {
    #[serde(default)] pub placed: BTreeMap<String, String>,   // spot -> item id
    #[serde(default)] pub owned: Vec<String>,                  // bought item ids (free ones are always yours)
    #[serde(default)] pub graves: Vec<Grave>,
}

fn file() -> std::path::PathBuf { paths::config_dir().join("pet_home.json") }

impl Home {
    pub fn load() -> Home { std::fs::read_to_string(file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default() }
    pub fn save(&self) { let _ = paths::write_atomic(&file(), serde_json::to_string_pretty(self).unwrap().as_bytes()); }
    pub fn get(&self, spot: &str) -> String {
        self.placed.get(spot).filter(|id| item(id).is_some()).cloned().unwrap_or_else(|| default_for(spot).to_string())
    }
    pub fn owns(&self, id: &str) -> bool { item(id).is_some_and(|i| (i.price == 0 && !i.rare) || self.owned.iter().any(|o| o == id)) }
    /// What every spot shows, spot order.
    pub fn all(&self) -> Vec<String> { SPOTS.iter().map(|(k, _)| self.get(k)).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Approximate widths of the screen's bold 12 font (measured with DejaVu Sans Bold 12, which runs a little wider):
    /// on the screen "HEARTS 15c" (82 here) fits a tile and "GRNCHR 30c" (85) doesn't.
    fn width(t: &str) -> f32 {
        const W: &[(char, f32)] = &[('A', 9.3), ('B', 9.1), ('C', 8.8), ('D', 10.0), ('E', 8.2), ('F', 8.2), ('G', 9.8), ('H', 10.0), ('I', 4.5), ('J', 4.5), ('K', 9.3), ('L', 7.6), ('M', 11.9), ('N', 10.0), ('O', 10.2), ('P', 8.8), ('Q', 10.2), ('R', 9.2), ('S', 8.6), ('T', 8.2), ('U', 9.8), ('V', 9.3), ('W', 13.2), ('X', 9.2), ('Y', 8.7), ('Z', 8.7), ('0', 8.3), ('1', 8.3), ('2', 8.3), ('3', 8.3), ('4', 8.3), ('5', 8.3), ('6', 8.3), ('7', 8.3), ('8', 8.3), ('9', 8.3), (' ', 4.2), ('*', 6.3), ('>', 10.1)];
        t.chars().map(|c| W.iter().find(|w| w.0 == c).map(|w| w.1).unwrap_or(9.0)).sum()
    }
    #[test]
    fn catalogue() {
        assert!(CATALOG.len() > 100, "{} items", CATALOG.len());
        let mut ids: Vec<&str> = CATALOG.iter().map(|i| i.id).collect();
        ids.sort(); ids.dedup();
        assert_eq!(ids.len(), CATALOG.len(), "ids are unique");
        for i in CATALOG {
            assert!(SPOTS.iter().any(|s| s.0 == spot_of(i.id)), "{} has a spot", i.id);
            for tile in [format!("*{}", i.label), format!("{} {}", i.label, i.price)] {     // placed / for sale
                assert!(width(&tile) <= 80.0, "{tile} is {:.0} px: too wide for a menu tile", width(&tile));
            }
            assert!(!i.rare || i.price > 0);
        }
        for (s, _) in SPOTS { assert!(item(default_for(s)).is_some_and(|i| i.price == 0 && !i.rare), "{s} default is free"); }
    }
}

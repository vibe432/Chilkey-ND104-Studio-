//! The fish tank: fresh or salt water, 20 fish each, plants, wood, rocks and decorations to buy, finds on the gravel.
//! Neglect has consequences: hungry fish in dirty water lose health and die.
//! Saved to tank.json; the screen animates the tank itself, this is the bookkeeping and the menu.
use crate::paths;
use rand::Rng;
use serde::{Deserialize, Serialize};

pub fn now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0) }
const H: f64 = 3600.0;

/// key (= picture name), shop label (fits a menu tile), price, swim speed 0-6, depth band 0 top .. 3 bottom
pub struct Species { pub key: &'static str, pub name: &'static str, pub price: u32, pub speed: u8, pub depth: u8 }
impl Species {
    pub fn sell(&self) -> u32 { self.price * 9 / 5 }
    pub fn find(&self) -> u32 { (self.price / 6).max(1) }
}
macro_rules! sp { ($k:expr, $n:expr, $p:expr, $s:expr, $d:expr) => { Species { key: $k, name: $n, price: $p, speed: $s, depth: $d } } }
pub const FRESH: [Species; 20] = [
    sp!("neon", "NEON", 6, 6, 1), sp!("guppy", "GUPPY", 5, 6, 0), sp!("zebra", "ZEBRA", 5, 6, 0), sp!("cherry", "CHERRY", 6, 5, 1),
    sp!("rasbora", "RASBORA", 6, 5, 1), sp!("molly", "MOLLY", 6, 4, 0), sp!("cardinal", "CARDNL", 8, 6, 1), sp!("swordtail", "SWORD", 8, 5, 1),
    sp!("cory", "CORY", 9, 3, 3), sp!("goldfish", "GOLDFSH", 10, 3, 1), sp!("killi", "KILLI", 12, 5, 0), sp!("glasscat", "GLASSCT", 12, 3, 1),
    sp!("moor", "MOOR", 14, 2, 2), sp!("gourami", "GOURAMI", 15, 3, 0), sp!("betta", "BETTA", 18, 2, 0), sp!("pleco", "PLECO", 20, 1, 3),
    sp!("ram", "RAM", 22, 3, 2), sp!("angel", "ANGEL", 28, 2, 1), sp!("oscar", "OSCAR", 45, 2, 2), sp!("discus", "DISCUS", 55, 2, 1),
];
pub const SALT: [Species; 20] = [
    sp!("chromis", "CHROMIS", 8, 5, 0), sp!("clown", "CLOWN", 12, 4, 2), sp!("banggai", "BANGGAI", 15, 2, 1), sp!("pajama", "PAJAMA", 15, 2, 1),
    sp!("goby", "GOBY", 16, 2, 3), sp!("firefish", "FIREFSH", 18, 4, 2), sp!("gramma", "GRAMMA", 20, 3, 2), sp!("hawk", "HAWK", 22, 2, 3),
    sp!("ytang", "Y.TANG", 25, 4, 1), sp!("btang", "B.TANG", 30, 4, 1), sp!("rabbit", "FOXFACE", 30, 3, 1), sp!("beauty", "BEAUTY", 35, 3, 2),
    sp!("powder", "POWDER", 40, 4, 0), sp!("puffer", "PUFFER", 40, 1, 1), sp!("flame", "FLAME", 45, 3, 2), sp!("seahorse", "S.HORSE", 45, 1, 2),
    sp!("mandarin", "MANDRN", 50, 2, 3), sp!("trigger", "TRIGGER", 60, 3, 1), sp!("idol", "IDOL", 70, 3, 1), sp!("lion", "LION", 80, 1, 1),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { Plant, Wood, Rock, Decor }
/// key (= picture name), shop label, price, kind, fresh, salt
pub struct Item { pub key: &'static str, pub name: &'static str, pub price: u32, pub kind: Kind, pub fresh: bool, pub salt: bool }
macro_rules! it { ($k:expr, $n:expr, $p:expr, $kind:ident, $f:expr, $s:expr) => { Item { key: $k, name: $n, price: $p, kind: Kind::$kind, fresh: $f, salt: $s } } }
pub const ITEMS: [Item; 89] = [
    // plants (fresh)
    it!("vallis", "TAPE GR", 4, Plant, true, false), it!("hornwort", "HORNWRT", 3, Plant, true, false), it!("duckweed", "DUCKWD", 2, Plant, true, false),
    it!("javamoss", "MOSS", 3, Plant, true, false), it!("mossball", "MOSSBAL", 4, Plant, true, false), it!("wisteria", "WISTERA", 4, Plant, true, false),
    it!("javafern", "JAVA FN", 5, Plant, true, false), it!("crypt", "CRYPT", 5, Plant, true, false), it!("amazon", "AMAZON", 6, Plant, true, false),
    it!("anubias", "ANUBIAS", 6, Plant, true, false),
    // wood (fresh)
    it!("cholla", "CHOLLA", 8, Wood, true, false), it!("malaysian", "DRIFTWD", 10, Wood, true, false), it!("bogwood", "BOGWOOD", 10, Wood, true, false),
    it!("spider", "SPIDER", 12, Wood, true, false), it!("mopani", "MOPANI", 12, Wood, true, false), it!("ribbon", "RIBBON", 12, Wood, true, false),
    it!("manzanita", "MANZANT", 14, Wood, true, false), it!("horn", "HORN WD", 14, Wood, true, false), it!("azalea", "AZALEA", 15, Wood, true, false),
    it!("bonsai", "BONSAI", 25, Wood, true, false),
    // rocks (both)
    it!("pebbles", "PEBBLES", 4, Rock, true, true), it!("slate", "SLATE", 6, Rock, true, true), it!("dragon", "DRAGON", 8, Rock, true, true),
    it!("seiryu", "SEIRYU", 8, Rock, true, true), it!("elephant", "ELEPHNT", 9, Rock, true, true), it!("basalt", "BASALT", 9, Rock, true, true),
    it!("lava", "LAVA", 10, Rock, true, true), it!("holey", "LIVE RK", 10, Rock, true, true), it!("quartz", "QUARTZ", 10, Rock, true, true),
    it!("pagoda_stone", "PAGODA", 12, Rock, true, true),
    // freshwater decorations
    it!("nofishing", "SIGN", 8, Decor, true, false), it!("snail", "SNAIL", 8, Decor, true, false), it!("barrel", "BARREL", 10, Decor, true, false),
    it!("skull", "SKULL", 12, Decor, true, false), it!("anchor", "ANCHOR", 12, Decor, true, false), it!("amphora", "AMPHORA", 12, Decor, true, false),
    it!("wheel", "WHEEL", 14, Decor, true, false), it!("skelwheel", "SKELWHL", 14, Decor, true, false), it!("arch", "ARCH", 15, Decor, true, false),
    it!("tower", "TOWER", 15, Decor, true, false), it!("tiki", "TIKI", 15, Decor, true, false), it!("bridge", "BRIDGE", 16, Decor, true, false),
    it!("diver", "DIVER", 16, Decor, true, false), it!("helmet", "HELMET", 18, Decor, true, false), it!("columns", "COLUMNS", 18, Decor, true, false),
    it!("well", "WELL", 18, Decor, true, false), it!("castle", "CASTLE", 20, Decor, true, false), it!("buddha", "BUDDHA", 20, Decor, true, false),
    it!("moai", "MOAI", 20, Decor, true, false), it!("shellbubbler", "CLAM", 20, Decor, true, false), it!("coralarch_f", "C.ARCH", 20, Decor, true, false),
    it!("submarine", "SUB", 22, Decor, true, false), it!("pagoda", "PAGODA", 22, Decor, true, false), it!("gate", "GATE", 22, Decor, true, false),
    it!("chest", "CHEST", 25, Decor, true, false), it!("volcano", "VOLCANO", 25, Decor, true, false), it!("shipwreck", "WRECK", 30, Decor, true, false),
    it!("crystal", "CRYSTAL", 30, Decor, true, false), it!("treasure", "TREASUR", 35, Decor, true, false),
    // saltwater decorations
    it!("seastar", "SEASTAR", 8, Decor, false, true), it!("urchin", "URCHIN", 10, Decor, false, true), it!("barnacle", "BARNACL", 12, Decor, false, true),
    it!("deepanchor", "ANCHOR", 12, Decor, false, true), it!("trident", "TRIDENT", 12, Decor, false, true), it!("barrelnet", "BARREL", 12, Decor, false, true),
    it!("seafan", "SEA FAN", 14, Decor, false, true), it!("nautilus", "NAUTILS", 14, Decor, false, true), it!("skullrock", "SKULL", 14, Decor, false, true),
    it!("sponge", "SPONGE", 14, Decor, false, true), it!("jelly", "JELLY", 15, Decor, false, true), it!("bell", "BELL", 15, Decor, false, true),
    it!("anemone", "ANEMONE", 16, Decor, false, true), it!("diver_s", "DIVER", 16, Decor, false, true), it!("reefpillar", "PILLAR", 16, Decor, false, true),
    it!("lighthouse", "LIGHTHS", 18, Decor, false, true), it!("braincoral", "BRAIN C", 18, Decor, false, true), it!("clam", "CLAM", 20, Decor, false, true),
    it!("coraltower", "C.TOWER", 20, Decor, false, true), it!("sharkjaw", "JAWS", 20, Decor, false, true), it!("sub", "SUB", 22, Decor, false, true),
    it!("mermaid", "MERMAID", 22, Decor, false, true), it!("octo", "OCTO", 22, Decor, false, true), it!("coralarch", "C.ARCH", 25, Decor, false, true),
    it!("piratechest", "CHEST", 25, Decor, false, true), it!("coralcastle", "C.CASTL", 25, Decor, false, true), it!("plane", "PLANE", 25, Decor, false, true),
    it!("grotto", "GROTTO", 28, Decor, false, true), it!("galleon", "GALLEON", 35, Decor, false, true), it!("treasure_s", "TREASUR", 35, Decor, false, true),
];

// ================================================================ the fish store game
// Two tanks (fresh and salt) side by side, one purse. Every species has its own needs (temperature, food, a school,
// space, temperament), every fish its own happiness, health, sex and colour. Happy pairs breed; babies inherit colour
// and now and then mutate into a rare one; two generations of rare parents can give a legendary Rainbow fish.
// Customers come into the store over time wanting a fish (sometimes a colour) and pay by your reputation.

pub const MAX_FISH: usize = 12;      // the screen animates up to 12
pub const MAX_DECOR: usize = 14;
pub const MAX_FINDS: usize = 8;
/// The finds on the gravel: kind -> picture
pub const FIND_PICTURES: [(&str, &str); 4] = [("coin", "coin1"), ("silver", "coin5"), ("gold", "coin10"), ("pearl", "pearl")];

/// Colours: 0 normal, then the rare ones; 7 Rainbow is legendary (only on LEGENDS species).
pub const MORPHS: [&str; 8] = ["", "Pastel", "Golden", "Albino", "Midnight", "Ruby", "Emerald", "Rainbow"];
const MORPH_VALUE: [f64; 8] = [1.0, 1.3, 2.0, 2.5, 2.5, 2.0, 2.0, 6.0];
/// The 7 legendary fish: a Rainbow one of these species.
pub const LEGENDS: [&str; 7] = ["betta", "discus", "angel", "goldfish", "btang", "seahorse", "mandarin"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Diet { Flakes, Pellets, Frozen, Algae }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Temper { Peaceful, Semi, Aggressive }
/// What a species needs.
#[derive(Clone, Copy, Debug)]
pub struct Needs { pub cold: bool, pub both: bool, pub diet: Diet, pub school: u8, pub size: u8, pub temper: Temper }

pub fn needs(key: &str) -> Needs {
    use Diet::*; use Temper::*;
    let n = |cold, both, diet, school, size, temper| Needs { cold, both, diet, school, size, temper };
    match key {
        "neon" | "cardinal" | "rasbora" => n(false, false, Flakes, 5, 1, Peaceful),
        "zebra" => n(false, true, Flakes, 4, 1, Peaceful),
        "cherry" => n(false, false, Flakes, 3, 1, Peaceful),
        "guppy" | "molly" | "swordtail" | "killi" => n(false, false, Flakes, 1, 1, Peaceful),
        "cory" => n(false, false, Pellets, 3, 1, Peaceful),
        "glasscat" => n(false, false, Frozen, 3, 1, Peaceful),
        "goldfish" | "moor" => n(true, false, Flakes, 1, 3, Peaceful),
        "gourami" | "ram" => n(false, false, Flakes, 1, 2, Peaceful),
        "betta" => n(false, false, Pellets, 1, 2, Semi),
        "pleco" => n(false, false, Algae, 1, 3, Peaceful),
        "angel" => n(false, false, Flakes, 1, 3, Semi),
        "oscar" => n(false, false, Frozen, 1, 6, Aggressive),
        "discus" => n(false, false, Frozen, 2, 4, Peaceful),
        "chromis" => n(false, false, Flakes, 4, 1, Peaceful),
        "clown" | "banggai" | "pajama" | "gramma" | "firefish" | "beauty" => n(false, false, Pellets, 1, 2, Peaceful),
        "goby" => n(false, false, Frozen, 1, 1, Peaceful),
        "hawk" => n(false, false, Frozen, 1, 2, Semi),
        "ytang" | "btang" | "powder" | "rabbit" => n(false, false, Algae, 1, 4, Semi),
        "puffer" => n(false, false, Frozen, 1, 4, Aggressive),
        "flame" => n(false, false, Pellets, 1, 2, Semi),
        "seahorse" => n(false, false, Frozen, 2, 1, Peaceful),
        "mandarin" => n(false, false, Frozen, 1, 2, Peaceful),
        "trigger" | "lion" => n(false, false, Frozen, 1, 5, Aggressive),
        "idol" => n(false, false, Frozen, 1, 3, Semi),
        _ => n(false, false, Flakes, 1, 2, Peaceful),
    }
}
/// Which foods a diet takes: flakes, pellets, frozen, algae wafers.
fn eats(d: Diet, food: usize) -> bool {
    match d { Diet::Flakes => food <= 1, Diet::Pellets => food == 1 || food == 2, Diet::Frozen => food == 2, Diet::Algae => food == 3 || food == 0 }
}
pub const FOODS: [(&str, &str, u32); 4] = [("Flakes", "most fish", 5), ("Pellets", "bottom fish, clowns, bettas", 6),
                                           ("Frozen food", "hunters: oscar, lionfish, seahorse...", 9), ("Algae wafers", "plecos and tangs", 6)];
const CAPACITY: [u32; 4] = [0, 16, 26, 40];   // space by tank size
const FILTER_PRICE: [u32; 4] = [0, 0, 40, 80];
const SIZE_PRICE: [u32; 4] = [0, 0, 60, 150];
const MEDICINE_PRICE: u32 = 12;
const EGGS_PRICE: u32 = 15;

pub fn item(key: &str) -> Option<&'static Item> { ITEMS.iter().find(|i| i.key == key) }
pub fn species_any(key: &str) -> Option<&'static Species> { FRESH.iter().chain(SALT.iter()).find(|s| s.key == key) }
pub fn is_salt_species(key: &str) -> bool { SALT.iter().any(|s| s.key == key) }

fn d_true() -> bool { true }
fn d_one() -> u8 { 1 }
fn d_happy() -> f64 { 70.0 }
fn d_rep() -> u32 { 10 }

#[derive(Clone, Serialize, Deserialize)]
pub struct Fish {
    pub species: String, pub name: String, pub born: f64, pub full: f64, pub health: f64, #[serde(default)] pub grown_h: f64,
    #[serde(default)] pub sex: u8,                         // 1 male, 2 female (0: older saves, given one on load)
    #[serde(default)] pub morph: u8,
    #[serde(default)] pub sick: bool,
    #[serde(default = "d_happy")] pub happy: f64,
    #[serde(default)] pub why: String,                     // what bothers it most (for the menu)
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Find { pub kind: String, pub value: u32, pub x: u8 }   // x: half-pixels across the gravel

/// A customer in the store: wants a grown fish of `species` (and colour `morph`, 0 = any), pays `pay`, leaves at `until`.
#[derive(Clone, Serialize, Deserialize)]
pub struct Customer { pub who: String, pub species: String, pub morph: u8, pub pay: u32, pub until: f64 }

/// tank.json. The fields up to `born_count` are the tank on show (older saves and Studio read those); `other` is the
/// second tank; the purse, supplies, store and book are shared.
#[derive(Clone, Serialize, Deserialize)]
pub struct TankState {
    pub name: String,
    pub water: String,               // "fresh" | "salt"
    pub coins: u32,
    pub food: u32,                   // flakes (feedings)
    pub clean: f64,
    pub light: u8,                   // 100 day, 60 dusk, 30 night
    pub fish: Vec<Fish>,
    pub decor: Vec<String>,
    pub finds: Vec<Find>,
    pub last: f64,
    #[serde(default)] pub keys_seen: u64,
    #[serde(default)] pub key_rest: u64,
    #[serde(default)] pub collector: Option<(String, f64)>,   // (older saves)
    #[serde(default)] pub next_collector: f64,
    #[serde(default)] pub graveyard: u32,
    #[serde(default)] pub born_count: u32,
    // this tank's equipment
    #[serde(default = "d_true")] pub heater: bool,
    #[serde(default = "d_true")] pub light_auto: bool,     // the light follows the clock (day, dusk, night)
    #[serde(default = "d_one")] pub filter: u8,
    #[serde(default = "d_one")] pub size: u8,
    // shared
    #[serde(default)] pub pellets: u32,
    #[serde(default)] pub frozen: u32,
    #[serde(default)] pub wafers: u32,
    #[serde(default)] pub meds: u32,
    #[serde(default)] pub other: Option<Box<TankState>>,
    #[serde(default)] pub customers: Vec<Customer>,
    #[serde(default)] pub next_customer: f64,
    #[serde(default = "d_rep")] pub rep: u32,
    #[serde(default)] pub sales: u32,
    #[serde(default)] pub book: std::collections::BTreeMap<String, u16>,   // species -> colours seen (bit per morph)
}

const NAMES: [&str; 32] = ["Bubbles", "Finn", "Nemo", "Coral", "Splash", "Goldie", "Blue", "Ziggy", "Pebble", "Sunny", "Echo", "Mango",
    "Kiwi", "Pip", "Sushi", "Wave", "Luna", "Taco", "Biscuit", "Comet", "Noodle", "Peach", "Dot", "Flash",
    "Pearl", "Marlin", "Ripple", "Jelly", "Skipper", "Mochi", "Sprinkle", "Tide"];
const CUSTOMERS: [&str; 16] = ["Ana", "Ben", "Cleo", "Dev", "Ema", "Finn", "Gus", "Hana", "Ivo", "Jun", "Kai", "Lea", "Max", "Nia", "Oto", "Pia"];

fn new_fish(species: &str, name: &str, morph: u8, rng: &mut impl Rng) -> Fish {
    Fish { species: species.into(), name: name.into(), born: now(), full: 70.0, health: 100.0, grown_h: 0.0,
           sex: if rng.gen_bool(0.5) { 1 } else { 2 }, morph, sick: false, happy: 70.0, why: String::new() }
}

/// A new tank, already planted (fresh) or with live rock (salt), and a few starter fish.
pub fn new_tank(name: &str, water: &str) -> TankState {
    let salt = water == "salt";
    let t = now();
    let mut rng = rand::thread_rng();
    let mut s = TankState { name: name.into(), water: if salt { "salt" } else { "fresh" }.into(), coins: 30, food: 10, clean: 100.0,
        light: 100, fish: Vec::new(), decor: Vec::new(), finds: Vec::new(), last: t, keys_seen: 0, key_rest: 0,
        collector: None, next_collector: 0.0, graveyard: 0, born_count: 0, heater: true, light_auto: true, filter: 1, size: 1,
        pellets: 5, frozen: 0, wafers: 0, meds: 1, other: None, customers: Vec::new(), next_customer: t + 0.5 * H, rep: 10, sales: 0,
        book: Default::default() };
    let (decor, fish): (&[&str], &[&str]) = if salt { (&["holey", "anemone", "seastar"], &["clown", "clown"]) }
                                            else { (&["vallis", "hornwort", "amazon", "javafern"], &["neon", "neon", "neon", "neon", "neon"]) };
    s.decor = decor.iter().map(|d| d.to_string()).collect();
    for (i, f) in fish.iter().enumerate() {
        let mut x = new_fish(f, NAMES[i * 5 % NAMES.len()], 0, &mut rng);
        x.sex = if i % 2 == 0 { 1 } else { 2 };
        s.fish.push(x);
    }
    s.born_count = fish.len() as u32;
    s
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Menu { Closed, Main, Feed, MyFish, Store, Shop, ShopList(u8), Supplies, Sell, Care, Book }

pub struct Tank {
    pub s: TankState,
    pub menu: Menu,
    pub sel: usize,
    pub note: Option<(String, f64)>,
    pub food_drop: u32,          // food to drop on the screen (taken by the engine)
    pub changed_fish: bool,      // fish list changed (the engine resends it)
    pub changed_decor: bool,
    menu_at: f64,
    saved_at: Option<std::time::SystemTime>,      // our last write: a newer file means Studio changed the tank
}

/// A finished day's events from one tank (simulated while you're away too).
#[derive(Default)]
struct Events { died: Vec<String>, born: Vec<String>, sick: Vec<String>, new_colours: Vec<String> }

impl Tank {
    pub fn load() -> Tank {
        let s = std::fs::read_to_string(paths::tank_file()).ok().and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_else(|| new_tank("My Tank", "fresh"));
        let saved_at = crate::store::mtime(&paths::tank_file());
        let mut t = Tank { s, menu: Menu::Closed, sel: 0, note: None, food_drop: 0, changed_fish: true, changed_decor: true, menu_at: 0.0, saved_at };
        t.tidy();
        t
    }
    pub fn save(&mut self) {
        if let Ok(t) = serde_json::to_string_pretty(&self.s) { let _ = paths::write_atomic(&paths::tank_file(), t.as_bytes()); }
        self.saved_at = crate::store::mtime(&paths::tank_file());
    }
    /// Drop anything this water can't have (older saves, a switched tank); give older fish a sex; fill in the book.
    fn tidy(&mut self) {
        let mut rng = rand::thread_rng();
        if self.s.other.is_none() {                        // the second tank: the other water
            let mut o = new_tank(if self.salt() { "Fresh Tank" } else { "Reef Tank" }, if self.salt() { "fresh" } else { "salt" });
            o.other = None;
            self.s.other = Some(Box::new(o));
        }
        Self::tidy_tank(&mut self.s, &mut rng);
        if let Some(o) = self.s.other.as_deref_mut() { Self::tidy_tank(o, &mut rng); o.other = None; }
        let mut seen = Vec::new();
        for f in self.s.fish.iter().chain(self.s.other.as_ref().map(|o| o.fish.iter()).into_iter().flatten()) { seen.push((f.species.clone(), f.morph)); }
        for (sp, m) in seen { *self.s.book.entry(sp).or_insert(0) |= 1 << m; }
    }
    fn tidy_tank(ts: &mut TankState, rng: &mut impl Rng) {
        let salt = ts.water == "salt";
        ts.fish.retain(|f| is_salt_species(&f.species) == salt && species_any(&f.species).is_some());
        ts.fish.truncate(MAX_FISH);
        for f in &mut ts.fish { if f.sex == 0 { f.sex = if rng.gen_bool(0.5) { 1 } else { 2 }; } if f.morph as usize >= MORPHS.len() { f.morph = 0; } }
        ts.decor.retain(|d| item(d).map(|i| if salt { i.salt } else { i.fresh }).unwrap_or(false));
        ts.decor.truncate(MAX_DECOR);
        ts.finds.retain(|f| FIND_PICTURES.iter().any(|p| p.0 == f.kind));
        ts.filter = ts.filter.clamp(1, 3); ts.size = ts.size.clamp(1, 3);
    }
    /// Studio changed tank.json (new tank, new name, other water): take it over.
    fn reload_if_changed(&mut self) {
        if cfg!(test) { return; }                          // tests run side by side on one file
        let m = crate::store::mtime(&paths::tank_file());
        if m.is_some() && m != self.saved_at {
            if let Some(s) = std::fs::read_to_string(paths::tank_file()).ok().and_then(|t| serde_json::from_str::<TankState>(&t).ok()) {
                self.s = s;
                self.tidy();
                self.changed_fish = true;
                self.changed_decor = true;
                self.menu = Menu::Closed;
            }
            self.saved_at = m;
        }
    }
    pub fn salt(&self) -> bool { self.s.water == "salt" }
    pub fn species(&self) -> &'static [Species; 20] { if self.salt() { &SALT } else { &FRESH } }
    pub fn sp(&self, key: &str) -> Option<&'static Species> { species_any(key) }
    fn say(&mut self, m: impl Into<String>) { self.note = Some((m.into(), now() + 6.0)); }
    pub fn adult(f: &Fish) -> bool { f.grown_h >= 48.0 }
    /// The picture for a fish: its species, and its colour after an @ (the engine recolours it).
    pub fn picture(f: &Fish) -> String { if f.morph == 0 { f.species.clone() } else { format!("{}@{}", f.species, f.morph) } }
    pub fn fish_title(f: &Fish) -> String {
        let m = MORPHS.get(f.morph as usize).copied().unwrap_or("");
        let n = nice(&f.species, species_any(&f.species).map(|s| s.name).unwrap_or(""));
        if m.is_empty() { n } else { format!("{m} {}", n.to_lowercase()) }
    }
    fn categories(&self) -> Vec<(&'static str, Option<Kind>)> {
        if self.salt() { vec![("FISH", None), ("ROCKS", Some(Kind::Rock)), ("DECOR", Some(Kind::Decor))] }
        else { vec![("FISH", None), ("PLANTS", Some(Kind::Plant)), ("WOOD", Some(Kind::Wood)), ("ROCKS", Some(Kind::Rock)), ("DECOR", Some(Kind::Decor))] }
    }
    fn shop_items(&self, kind: Kind) -> Vec<&'static Item> {
        let salt = self.salt();
        ITEMS.iter().filter(|i| i.kind == kind && (if salt { i.salt } else { i.fresh })).collect()
    }
    fn space_used(ts: &TankState) -> u32 { ts.fish.iter().map(|f| if Self::adult(f) { needs(&f.species).size as u32 } else { 1 }).sum() }
    /// The light by the clock: day 7-18 h, dusk around 18-20 h and 6-7 h, night otherwise.
    pub fn clock_light() -> u8 {
        use chrono::Timelike;
        match chrono::Local::now().hour() { 7..=17 => 100, 18 | 19 | 6 => 60, _ => 30 }
    }
    pub fn temperature(ts: &TankState) -> u8 { if ts.heater { 26 } else { 20 } }

    /// What bothers fish `i` and how happy it should be (0-100).
    fn mood(ts: &TankState, i: usize) -> (f64, String) {
        let f = &ts.fish[i];
        let nd = needs(&f.species);
        let mut score = 100.0;
        let mut worst: (f64, String) = (0.0, "Happy".into());
        let mut hit = |v: f64, why: String| { score -= v; if v > worst.0 { worst = (v, why); } };
        if f.full < 25.0 { hit(30.0, "Hungry".into()); }
        if ts.clean < 15.0 { hit(40.0, "The water is filthy".into()); } else if ts.clean < 40.0 { hit(18.0, "The water is dirty".into()); }
        let warm = ts.heater;
        if nd.cold && warm { hit(35.0, "Too warm: turn the heater off".into()); }
        if !nd.cold && !nd.both && !warm { hit(35.0, "Too cold: turn the heater on".into()); }
        let kin = ts.fish.iter().filter(|o| o.species == f.species).count() as i32;
        if (nd.school as i32) > kin { let miss = nd.school as i32 - kin; hit((miss * 9).min(30) as f64, format!("Lonely: wants {miss} more of its kind")); }
        if Self::space_used(ts) > CAPACITY[ts.size as usize] { hit(25.0, "Crowded: buy a bigger tank".into()); }
        if nd.temper == Temper::Peaceful && nd.size <= 2 {
            if let Some(b) = ts.fish.iter().find(|o| needs(&o.species).temper == Temper::Aggressive && Self::adult(o)) {
                hit(25.0, format!("Bullied by {}", b.name));
            }
        }
        if f.species == "betta" && f.sex == 1 && ts.fish.iter().filter(|o| o.species == "betta" && o.sex == 1).count() > 1 { hit(30.0, "Fighting the other male betta".into()); }
        if f.sick { hit(20.0, "Sick: needs medicine".into()); }
        let plants = ts.decor.iter().filter(|d| item(d).map(|x| x.kind == Kind::Plant).unwrap_or(false)).count();
        score += (ts.decor.len() as f64 * 1.5).min(10.0) + if !ts.water.eq("salt") && plants > 0 { 3.0 } else { 0.0 };
        (score.clamp(0.0, 100.0), worst.1)
    }

    /// One tank's time passing: hunger, dirt, mood, health, sickness, growth, breeding, finds.
    fn simulate(ts: &mut TankState, dt_h: f64, rng: &mut impl Rng) -> Events {
        let mut ev = Events::default();
        let n = ts.fish.len() as f64;
        let filter = [1.0, 1.0, 0.6, 0.35][ts.filter as usize];
        ts.clean = (ts.clean - dt_h * (0.6 + n * 0.35) * filter).max(0.0);
        let plants = ts.decor.iter().filter(|d| item(d).map(|i| i.kind == Kind::Plant).unwrap_or(false)).count() as f64;
        if plants > 0.0 { ts.clean = (ts.clean + dt_h * (plants * 0.06).min(0.4)).min(100.0); }
        for f in ts.fish.iter_mut() {
            f.full = (f.full - dt_h * 100.0 / 30.0).max(0.0);
            if f.species == "pleco" && ts.clean < 60.0 { f.full = (f.full + dt_h * 2.0).min(100.0); }   // plecos graze the algae
        }
        let moods: Vec<(f64, String)> = (0..ts.fish.len()).map(|i| Self::mood(ts, i)).collect();
        let mut died = Vec::new();
        for (i, f) in ts.fish.iter_mut().enumerate() {
            let (target, why) = moods[i].clone();
            f.happy += (target - f.happy) * (dt_h / 2.0).min(1.0);
            f.why = why;
            if !f.sick && f.happy < 40.0 && rng.gen::<f64>() < 0.04 * dt_h { f.sick = true; ev.sick.push(f.name.clone()); }
            let harm = if f.full <= 0.0 { 4.0 } else { 0.0 } + if ts.clean < 15.0 { 3.0 } else { 0.0 } + if f.sick { 1.5 } else { 0.0 } + if f.happy < 25.0 { 1.0 } else { 0.0 };
            if harm > 0.0 { f.health -= harm * dt_h; } else if f.full > 30.0 && f.happy > 50.0 { f.health = (f.health + 2.0 * dt_h).min(100.0); }
            if f.health <= 0.0 { died.push(i); continue; }
            if f.full > 30.0 && f.happy >= 40.0 { f.grown_h += dt_h; }
        }
        for i in died.into_iter().rev() {
            let f = ts.fish.remove(i);
            ts.graveyard += 1;
            ev.died.push(format!("{} ({})", f.name, f.why.to_lowercase()));
        }
        // breeding: a happy grown male and female of a species, room in the tank
        let mut kinds: Vec<String> = ts.fish.iter().map(|f| f.species.clone()).collect();
        kinds.sort(); kinds.dedup();
        for k in kinds {
            let pair: Vec<&Fish> = ts.fish.iter().filter(|f| f.species == k && Self::adult(f) && f.happy >= 70.0 && !f.sick).collect();
            let (Some(m), Some(fe)) = (pair.iter().find(|f| f.sex == 1), pair.iter().find(|f| f.sex == 2)) else { continue };
            if ts.fish.len() >= MAX_FISH || Self::space_used(ts) >= CAPACITY[ts.size as usize] { continue; }
            if rng.gen::<f64>() >= (0.02 * dt_h).min(0.9) { continue; }
            let (pm, fm) = (m.morph, fe.morph);
            let babies = rng.gen_range(1..=3).min(MAX_FISH - ts.fish.len());
            for _ in 0..babies {
                let rare_parent = (1..=6).contains(&pm) || (1..=6).contains(&fm);
                let mut morph = if rng.gen_bool(0.5) { pm } else { fm };
                if rare_parent && LEGENDS.contains(&k.as_str()) && rng.gen::<f64>() < 0.04 { morph = 7; }
                else if rng.gen::<f64>() < 0.07 { morph = rng.gen_range(1..=6); }
                let name = NAMES[(ts.born_count as usize * 7 + 3) % NAMES.len()].to_string();
                ts.born_count += 1;
                let baby = new_fish(&k, &name, morph, rng);
                if morph != pm && morph != fm && morph != 0 { ev.new_colours.push(format!("{} {}", MORPHS[morph as usize], nice(&k, "").to_lowercase())); }
                ev.born.push(name);
                ts.fish.push(baby);
            }
        }
        // finds: happy fish leave coins and pearls on the gravel
        let decor_bonus = (ts.decor.len() as f64 * 0.03).min(0.3);
        let mut new_finds = Vec::new();
        for f in &ts.fish {
            let Some(sp) = species_any(&f.species) else { continue };
            if f.happy < 60.0 || f.health < 60.0 || ts.finds.len() + new_finds.len() >= MAX_FINDS { continue; }
            let chance = (0.3 + decor_bonus) * dt_h * if Self::adult(f) { 1.5 } else { 1.0 };
            if rng.gen::<f64>() < chance.min(0.95) {
                let v = sp.find();
                let (kind, value) = if v >= 6 && rng.gen_bool(0.35) { ("pearl", v * 2) } else if v >= 5 { ("gold", v) }
                                    else if v >= 3 { ("silver", v) } else { ("coin", v) };
                new_finds.push(Find { kind: kind.into(), value, x: rng.gen_range(14..150) });
            }
        }
        ts.finds.extend(new_finds);
        ev
    }

    /// Time passes in both tanks; customers come and go; typing earns coins.
    pub fn update(&mut self, keystrokes: u64) {
        self.reload_if_changed();
        let t = now();
        let dt_h = ((t - self.s.last) / H).clamp(0.0, 24.0 * 14.0);
        self.s.last = t;
        if self.menu != Menu::Closed && t - self.menu_at > 60.0 { self.menu = Menu::Closed; }
        if keystrokes > self.s.keys_seen { self.s.key_rest += keystrokes - self.s.keys_seen; }
        self.s.keys_seen = keystrokes;
        if self.s.key_rest >= 250 { self.s.coins += (self.s.key_rest / 250) as u32; self.s.key_rest %= 250; }
        if self.s.light_auto { self.s.light = Self::clock_light(); }
        if dt_h <= 0.0 { return; }
        let mut rng = rand::thread_rng();
        // big gaps are simulated in steps so breeding and moods don't jump
        let steps = (dt_h / 2.0).ceil().max(1.0) as usize;
        let step = dt_h / steps as f64;
        let before = self.s.fish.len();
        let mut msgs = Vec::new();
        for _ in 0..steps {
            let ev = Self::simulate(&mut self.s, step, &mut rng);
            let mut other = self.s.other.take();
            let ev2 = other.as_deref_mut().map(|o| Self::simulate(o, step, &mut rng)).unwrap_or_default();
            self.s.other = other;
            for (e, here) in [(ev, true), (ev2, false)] {
                let where_ = if here { "" } else { " (other tank)" };
                for d in e.died { msgs.push(format!("{d} died{where_}")); }
                if !e.born.is_empty() { msgs.push(format!("{} bab{} born{where_}!", e.born.len(), if e.born.len() > 1 { "ies" } else { "y" })); }
                for c in e.new_colours { msgs.push(format!("A {c} was born!")); }
                for s in e.sick { msgs.push(format!("{s} is sick{where_}")); }
            }
        }
        if self.s.fish.len() != before || msgs.iter().any(|m| m.contains("born") || m.contains("died")) { self.changed_fish = true; }
        let mut book = Vec::new();
        for f in self.s.fish.iter().chain(self.s.other.as_ref().map(|o| o.fish.iter()).into_iter().flatten()) { book.push((f.species.clone(), f.morph)); }
        for (sp, m) in book { *self.s.book.entry(sp).or_insert(0) |= 1 << m; }
        // the store: customers come in now and then (more often with a better name), and leave if kept waiting
        let gone = self.s.customers.iter().filter(|c| c.until < t).count();
        if gone > 0 { self.s.rep = self.s.rep.saturating_sub(2 * gone as u32); self.s.customers.retain(|c| c.until >= t); msgs.push(format!("{gone} customer{} left", if gone > 1 { "s" } else { "" })); }
        if self.s.next_customer == 0.0 { self.s.next_customer = t + 0.5 * H; }
        while self.s.next_customer < t {
            if self.s.customers.len() < 3 { let c = self.new_customer(&mut rng); msgs.push(format!("{} wants a {}", c.who, Self::wanted(&c).to_lowercase())); self.s.customers.push(c); }
            self.s.next_customer += rng.gen_range(0.6..2.0) * H / (1.0 + self.s.rep as f64 / 50.0);
        }
        if let Some(m) = msgs.into_iter().last() { self.say(m); }
        self.save();
    }

    fn new_customer(&self, rng: &mut impl Rng) -> Customer {
        // mostly something you keep; sometimes anything; now and then a colour you've seen
        let have: Vec<&Fish> = self.s.fish.iter().chain(self.s.other.as_ref().map(|o| o.fish.iter()).into_iter().flatten()).collect();
        let species = if !have.is_empty() && rng.gen_bool(0.7) { have[rng.gen_range(0..have.len())].species.clone() }
                      else { let all: Vec<&Species> = FRESH.iter().chain(SALT.iter()).collect(); all[rng.gen_range(0..all.len())].key.to_string() };
        let seen = self.s.book.get(&species).copied().unwrap_or(0);
        let rare: Vec<u8> = (1..8u8).filter(|m| seen & (1 << m) != 0).collect();
        let morph = if !rare.is_empty() && rng.gen_bool(0.25) { rare[rng.gen_range(0..rare.len())] } else { 0 };
        let sp = species_any(&species).unwrap();
        let pay = (sp.sell() as f64 * MORPH_VALUE[morph as usize] * (1.0 + self.s.rep as f64 / 100.0)).round() as u32;
        Customer { who: CUSTOMERS[rng.gen_range(0..CUSTOMERS.len())].into(), species, morph, pay, until: now() + rng.gen_range(3.0..8.0) * H }
    }
    fn wanted(c: &Customer) -> String {
        let n = nice(&c.species, species_any(&c.species).map(|s| s.name).unwrap_or(""));
        if c.morph == 0 { n } else { format!("{} {}", MORPHS[c.morph as usize], n.to_lowercase()) }
    }
    /// All fish in both tanks that would do for a customer: (in this tank?, index).
    fn matches(&self, c: &Customer) -> Vec<(bool, usize)> {
        let ok = |f: &Fish| f.species == c.species && Self::adult(f) && (c.morph == 0 || f.morph == c.morph);
        let mut v: Vec<(bool, usize)> = self.s.fish.iter().enumerate().filter(|(_, f)| ok(f)).map(|(i, _)| (true, i)).collect();
        if let Some(o) = &self.s.other { v.extend(o.fish.iter().enumerate().filter(|(_, f)| ok(f)).map(|(i, _)| (false, i))); }
        v
    }

    // ---------------------------------------------------------------- the two tanks
    /// Show the other tank (fresh <-> salt). Coins, supplies, the store and the book stay.
    pub fn switch_tank(&mut self) {
        let Some(mut o) = self.s.other.take() else { return };
        let s = &mut self.s;
        std::mem::swap(&mut s.name, &mut o.name); std::mem::swap(&mut s.water, &mut o.water);
        std::mem::swap(&mut s.clean, &mut o.clean); std::mem::swap(&mut s.light, &mut o.light);
        std::mem::swap(&mut s.fish, &mut o.fish); std::mem::swap(&mut s.decor, &mut o.decor);
        std::mem::swap(&mut s.finds, &mut o.finds); std::mem::swap(&mut s.graveyard, &mut o.graveyard);
        std::mem::swap(&mut s.heater, &mut o.heater); std::mem::swap(&mut s.light_auto, &mut o.light_auto); std::mem::swap(&mut s.filter, &mut o.filter);
        std::mem::swap(&mut s.size, &mut o.size); std::mem::swap(&mut s.born_count, &mut o.born_count);
        self.s.other = Some(o);
        self.changed_fish = true; self.changed_decor = true;
        let m = format!("{} - {}", self.s.name, if self.salt() { "saltwater" } else { "freshwater" });
        self.say(m);
        self.save();
    }

    // ---------------------------------------------------------------- menu
    /// The labels press() goes by (same order as rows()).
    pub fn items(&self) -> Vec<String> { self.rows().into_iter().map(|r| r.name).collect() }

    pub fn rows(&self) -> Vec<Row> {
        let s = &self.s;
        let depth = |d: u8| ["near the top", "in the middle", "low down", "on the bottom"][d.min(3) as usize];
        let back = || row("Back", "<", "Back one step (or the Calc key)");
        let other_water = if self.salt() { "freshwater" } else { "saltwater" };
        match self.menu {
            Menu::Closed => Vec::new(),
            Menu::Main => {
                let finds = s.finds.len();
                let sick = s.fish.iter().filter(|f| f.sick).count();
                let unhappy = s.fish.iter().filter(|f| f.happy < 50.0).count();
                vec![row("Feed", ">", "Pick a food: each fish eats its own kind"),
                     row("My fish", if unhappy > 0 { format!("{unhappy} sad") } else { s.fish.len().to_string() }, "How each fish is doing and what it needs"),
                     row("Store", if s.customers.is_empty() { String::new() } else { s.customers.len().to_string() }, format!("Customers who want fish - reputation {}", s.rep)),
                     row("Shop", ">", "Fish, supplies and things for the tank"),
                     row("Tank care", if sick > 0 { format!("{sick} sick") } else if finds > 0 { format!("{finds} find{}", if finds > 1 { "s" } else { "" }) } else { format!("{:.0}%", s.clean) }, "Clean, medicine, heater, collect finds"),
                     row("Sell", ">", "Sell to the wholesaler (less than customers pay)"),
                     row("Book", ">", "Every fish and colour you've had"),
                     row("Light", if s.light_auto { "Auto" } else { match s.light { 100 => "Day", 60 => "Dusk", _ => "Night" } },
                         if s.light_auto { "Follows the clock - press for day, dusk or night" } else { "Day, dusk, night or Auto (follows the clock)" }),
                     row(format!("Go to {other_water}"), ">", "Your other tank (or turn the knob with the menu closed)"),
                     row("Close", "", "Back to watching your fish")]
            }
            Menu::Feed => {
                let mut v: Vec<Row> = FOODS.iter().enumerate().map(|(k, (name, who, _))| {
                    let n = [s.food, s.pellets, s.frozen, s.wafers][k];
                    let here: Vec<String> = s.fish.iter().filter(|f| eats(needs(&f.species).diet, k)).map(|f| f.name.clone()).collect();
                    row(*name, format!("{n} left"), if here.is_empty() { format!("For {who} - nobody here eats it") } else { format!("Feeds {}", here.join(", ")) })
                }).collect();
                v.push(back());
                v
            }
            Menu::MyFish => {
                let mut v: Vec<Row> = s.fish.iter().map(|f| {
                    let sex = if f.sex == 1 { "male" } else { "female" };
                    let age = if Self::adult(f) { "grown".to_string() } else { format!("growing {:.0}%", f.grown_h * 100.0 / 48.0) };
                    row(f.name.clone(), format!("{:.0}%", f.happy), format!("{} {sex}, {age} - {}", Self::fish_title(f), if f.why.is_empty() { "Happy" } else { &f.why }))
                }).collect();
                if v.is_empty() { v.push(row("No fish yet", "", "Buy some in the Shop")); }
                v.push(back());
                v
            }
            Menu::Store => {
                let mut v: Vec<Row> = s.customers.iter().map(|c| {
                    let have = self.matches(c).len();
                    let left = ((c.until - now()) / H).max(0.0);
                    row(Self::wanted(c), format!("{}c", c.pay), format!("{} - you have {have} grown - leaves in {left:.0} h", c.who))
                }).collect();
                if v.is_empty() { v.push(row("No customers", "", "Nobody in the shop yet - press or Calc to go back")); }
                v
            }
            Menu::Shop => {
                let mut v = vec![row("Supplies", ">", "Food, medicine, filters, bigger tanks, eggs")];
                for (name, kind) in self.categories() {
                    let n = match kind { None => self.species().len(), Some(k) => self.shop_items(k).len() };
                    let mut c = name.to_lowercase(); c[..1].make_ascii_uppercase();
                    v.push(row(c, ">", format!("{n} kinds")));
                }
                v.push(back());
                v
            }
            Menu::Supplies => {
                let mut v: Vec<Row> = FOODS.iter().enumerate().map(|(k, (name, who, price))| {
                    let n = [s.food, s.pellets, s.frozen, s.wafers][k];
                    row(format!("{name} x10"), format!("{price}c"), format!("For {who} - you have {n}"))
                }).collect();
                v.push(row("Medicine", format!("{MEDICINE_PRICE}c"), format!("Cures every sick fish in a tank - you have {}", s.meds)));
                v.push(if s.filter < 3 { row(format!("Filter level {}", s.filter + 1), format!("{}c", FILTER_PRICE[s.filter as usize + 1]), "The water stays clean longer") }
                       else { row("Filter", "MAX", "The best filter there is") });
                v.push(if s.size < 3 { row(format!("Bigger tank ({})", CAPACITY[s.size as usize + 1]), format!("{}c", SIZE_PRICE[s.size as usize + 1]), format!("Room for more fish: space {} now", CAPACITY[s.size as usize])) }
                       else { row("Tank size", "MAX", "The biggest tank there is") });
                v.push(row("Egg pack", format!("{EGGS_PRICE}c"), "2 baby fish of a surprise species - maybe a rare colour"));
                v.push(back());
                v
            }
            Menu::ShopList(c) => {
                let mut v: Vec<Row> = match self.categories().get(c as usize).and_then(|x| x.1) {
                    None => self.species().iter().map(|sp| {
                        let nd = needs(sp.key);
                        let temp = if nd.cold { "cold" } else if nd.both { "any temp" } else { "warm" };
                        let food = ["flakes", "pellets", "frozen", "algae"][nd.diet as usize];
                        let school = if nd.school > 1 { format!(", groups of {}", nd.school) } else { String::new() };
                        let temper = match nd.temper { Temper::Peaceful => "", Temper::Semi => ", feisty", Temper::Aggressive => ", aggressive" };
                        row(nice(sp.key, sp.name), format!("{}c", sp.price), format!("{temp}, {food}{school}, size {}{temper} - swims {}", nd.size, depth(sp.depth)))
                    }).collect(),
                    Some(kind) => self.shop_items(kind).iter().map(|i| {
                        let owned = s.decor.iter().any(|d| d == i.key);
                        row(nice(i.key, i.name), if owned { "OWNED".to_string() } else { format!("{}c", i.price) },
                            if owned { "Already in your tank".to_string() } else { format!("{} coins - you have {}", i.price, s.coins) })
                    }).collect(),
                };
                v.push(back());
                v
            }
            Menu::Sell => {
                let mut v: Vec<Row> = s.fish.iter().map(|f| row(f.name.clone(), format!("{}c", self.sell_price(f)),
                    format!("{} - {}", Self::fish_title(f), if Self::adult(f) { "grown" } else { "still young: half price" }))).collect();
                v.extend(s.decor.iter().filter_map(|d| item(d)).map(|i| row(nice(i.key, i.name), format!("{}c", i.price / 2), "Sell it back for half what it cost")));
                v.push(back());
                v
            }
            Menu::Care => {
                let finds = s.finds.len();
                let sick = s.fish.iter().filter(|f| f.sick).count();
                let cap = CAPACITY[s.size as usize];
                vec![row("Clean the water", format!("{:.0}%", s.clean), "Scrub the glass and change the water"),
                     row("Medicine", format!("{} left", s.meds), if sick > 0 { format!("{sick} sick fish here - cures them all") } else { "Nobody is sick".into() }),
                     row("Heater", if s.heater { "ON" } else { "OFF" }, format!("{}C now - goldfish like it cool, most like it warm", Self::temperature(s))),
                     row("Collect finds", if finds > 0 { finds.to_string() } else { String::new() }, if finds > 0 { "Pick up the coins and pearls on the gravel".to_string() } else { "Nothing on the gravel yet".into() }),
                     row("Space", format!("{}/{cap}", Self::space_used(s)), "Big fish take more room - Shop > Supplies for a bigger tank"),
                     back()]
            }
            Menu::Book => {
                let legends = LEGENDS.iter().filter(|k| s.book.get(**k).is_some_and(|b| b & (1 << 7) != 0)).count();
                let mut v = vec![row("Legends", format!("{legends}/7"), "Rainbow betta, discus, angel, goldfish, blue tang, seahorse, mandarin")];
                for sp in FRESH.iter().chain(SALT.iter()) {
                    if let Some(b) = s.book.get(sp.key) {
                        let colours: Vec<&str> = (0..8).filter(|m| b & (1 << m) != 0).map(|m| if m == 0 { "normal" } else { MORPHS[m] }).collect();
                        row(nice(sp.key, sp.name), format!("{}/8", colours.len()), colours.join(", ")).pipe(|r| v.push(r));
                    }
                }
                v.push(back());
                v
            }
        }
    }

    /// Where you are in the menu.
    fn title(&self) -> String {
        let tank = if self.salt() { "SALT" } else { "FRESH" };
        match self.menu {
            Menu::Main => format!("{tank} TANK"),
            Menu::Feed => "FEED".into(), Menu::MyFish => "MY FISH".into(), Menu::Store => format!("STORE {}", "*".repeat((self.s.rep / 25) as usize + 1)),
            Menu::Shop => "SHOP".into(), Menu::Supplies => "SUPPLIES".into(),
            Menu::ShopList(c) => format!("SHOP > {}", self.categories().get(c as usize).map(|x| x.0).unwrap_or("")),
            Menu::Sell => "SELL".into(), Menu::Care => "TANK CARE".into(), Menu::Book => "BOOK".into(), Menu::Closed => String::new(),
        }
    }

    pub fn sell_price(&self, f: &Fish) -> u32 {
        let Some(sp) = self.sp(&f.species) else { return 1 };
        let base = if Self::adult(f) { sp.price as f64 * MORPH_VALUE[f.morph as usize % 8] } else { sp.price as f64 / 2.0 };
        base.round().max(1.0) as u32
    }

    pub fn turn(&mut self, d: i32) {
        if self.menu == Menu::Closed { return self.switch_tank(); }   // menu closed: the knob swaps tanks
        self.menu_at = now();
        let n = self.rows().len() as i32;
        self.sel = (self.sel as i32 + d).rem_euclid(n.max(1)) as usize;
    }

    fn open(&mut self, m: Menu, sel: usize) { self.menu = m; self.sel = sel; }

    /// One step back (the Calc key, or Back in a list).
    pub fn back(&mut self) {
        self.menu_at = now();
        let (m, sel) = match self.menu {
            Menu::Closed | Menu::Main => (Menu::Closed, 0),
            Menu::ShopList(c) => (Menu::Shop, c as usize + 1),
            Menu::Supplies => (Menu::Shop, 0),
            Menu::Feed => (Menu::Main, 0), Menu::MyFish => (Menu::Main, 1), Menu::Store => (Menu::Main, 2), Menu::Shop => (Menu::Main, 3),
            Menu::Care => (Menu::Main, 4), Menu::Sell => (Menu::Main, 5), Menu::Book => (Menu::Main, 6),
        };
        self.open(m, sel);
    }

    pub fn press(&mut self) {
        self.menu_at = now();
        if self.menu == Menu::Closed { return self.open(Menu::Main, 0); }
        let rows = self.rows();
        let Some(label) = rows.get(self.sel).map(|r| r.name.clone()) else { return };
        if label == "Back" { self.back(); return self.save(); }
        match self.menu {
            Menu::Main => match self.sel {
                0 => self.open(Menu::Feed, 0),
                1 => self.open(Menu::MyFish, 0),
                2 => self.open(Menu::Store, 0),
                3 => self.open(Menu::Shop, 0),
                4 => self.open(Menu::Care, 0),
                5 => { if self.s.fish.is_empty() && self.s.decor.is_empty() { self.say("Nothing to sell"); } else { self.open(Menu::Sell, 0); } }
                6 => self.open(Menu::Book, 0),
                7 => {                                            // Auto -> Day -> Dusk -> Night -> Auto
                    if self.s.light_auto { self.s.light_auto = false; self.s.light = 100; }
                    else if self.s.light == 30 { self.s.light_auto = true; self.s.light = Self::clock_light(); }
                    else { self.s.light = if self.s.light == 100 { 60 } else { 30 }; }
                }
                8 => { self.menu = Menu::Closed; self.switch_tank(); }
                _ => self.menu = Menu::Closed,
            },
            Menu::Feed => self.feed(self.sel),
            Menu::MyFish => { if let Some(f) = self.s.fish.get(self.sel) { let m = format!("{}: {}", f.name, if f.why.is_empty() { "happy" } else { &f.why }); self.say(m); } }
            Menu::Store => { if self.s.customers.is_empty() { self.back(); } else { self.serve(self.sel); } }
            Menu::Shop => { if self.sel == 0 { self.open(Menu::Supplies, 0); } else { self.open(Menu::ShopList(self.sel as u8 - 1), 0); } }
            Menu::Supplies => self.buy_supply(self.sel),
            Menu::ShopList(c) => match self.categories().get(c as usize).and_then(|x| x.1) {
                None => self.buy_fish(self.sel),
                Some(kind) => { if let Some(i) = self.shop_items(kind).get(self.sel).copied() { self.buy_item(i); } }
            },
            Menu::Sell => {
                self.sell(self.sel);
                let n = self.rows().len();
                if n <= 1 { self.open(Menu::Main, 5); } else { self.sel = self.sel.min(n - 1); }
            }
            Menu::Care => match self.sel {
                0 => { self.s.clean = 100.0; self.say("Sparkling clean!"); }
                1 => self.medicine(),
                2 => { self.s.heater = !self.s.heater; let m = format!("Heater {} - {}C", if self.s.heater { "on" } else { "off" }, Self::temperature(&self.s)); self.say(m); }
                3 => self.collect(),
                _ => { let m = format!("Space {}/{}", Self::space_used(&self.s), CAPACITY[self.s.size as usize]); self.say(m); }
            },
            Menu::Book => { if let Some(r) = rows.get(self.sel) { let m = r.about.clone(); self.say(m); } }
            Menu::Closed => {}
        }
        self.save();
    }

    fn feed(&mut self, k: usize) {
        if self.s.fish.is_empty() { return self.say("No fish yet - visit the Shop"); }
        let stock = [&mut self.s.food, &mut self.s.pellets, &mut self.s.frozen, &mut self.s.wafers];
        let n = stock.into_iter().nth(k).unwrap();
        if *n == 0 { return self.say(format!("Out of {} - Shop > Supplies", FOODS[k].0.to_lowercase())); }
        let eaters = self.s.fish.iter().filter(|f| eats(needs(&f.species).diet, k)).count();
        if eaters == 0 { return self.say(format!("Nobody here eats {}", FOODS[k].0.to_lowercase())); }
        *n -= 1;
        for f in self.s.fish.iter_mut().filter(|f| eats(needs(&f.species).diet, k)) { f.full = (f.full + 60.0).min(100.0); }
        self.food_drop = 6.min(2 + eaters as u32);
        self.say(format!("{eaters} fish ate"));
    }

    fn medicine(&mut self) {
        let sick = self.s.fish.iter().filter(|f| f.sick).count();
        if sick == 0 { return self.say("Nobody is sick"); }
        if self.s.meds == 0 { return self.say("No medicine - Shop > Supplies"); }
        self.s.meds -= 1;
        for f in &mut self.s.fish { f.sick = false; }
        self.say(format!("{sick} fish feel better"));
    }

    fn collect(&mut self) {
        if self.s.finds.is_empty() { return self.say("Nothing on the gravel yet"); }
        let total: u32 = self.s.finds.iter().map(|f| f.value).sum();
        let pearls = self.s.finds.iter().filter(|f| f.kind == "pearl").count();
        self.s.coins += total;
        self.s.finds.clear();
        self.say(if pearls > 0 { format!("+{total} coins ({pearls} pearl{})!", if pearls > 1 { "s" } else { "" }) } else { format!("+{total} coins!") });
    }

    fn pay(&mut self, price: u32) -> bool {
        if self.s.coins < price { self.say(format!("Need {} more coins", price - self.s.coins)); return false; }
        self.s.coins -= price; true
    }

    fn buy_supply(&mut self, i: usize) {
        if i < 4 {
            if !self.pay(FOODS[i].2) { return; }
            let n = match i { 0 => &mut self.s.food, 1 => &mut self.s.pellets, 2 => &mut self.s.frozen, _ => &mut self.s.wafers };
            *n += 10;
            let m = format!("{}: {} now", FOODS[i].0, n);
            return self.say(m);
        }
        match i {
            4 => { if self.pay(MEDICINE_PRICE) { self.s.meds += 1; let m = format!("Medicine: {}", self.s.meds); self.say(m); } }
            5 => { if self.s.filter >= 3 { return self.say("Already the best filter"); }
                   if self.pay(FILTER_PRICE[self.s.filter as usize + 1]) { self.s.filter += 1; let m = format!("Filter level {} installed", self.s.filter); self.say(m); } }
            6 => { if self.s.size >= 3 { return self.say("Already the biggest tank"); }
                   if self.pay(SIZE_PRICE[self.s.size as usize + 1]) { self.s.size += 1; let m = format!("Bigger tank: space {}", CAPACITY[self.s.size as usize]); self.say(m); } }
            _ => {
                if self.s.fish.len() + 2 > MAX_FISH { return self.say("No room for babies"); }
                if !self.pay(EGGS_PRICE) { return; }
                let mut rng = rand::thread_rng();
                let cheap: Vec<&Species> = self.species().iter().filter(|s| s.price <= 25).collect();
                let sp = cheap[rng.gen_range(0..cheap.len())];
                for k in 0..2 {
                    let morph = if rng.gen::<f64>() < 0.1 { rng.gen_range(1..=6) } else { 0 };
                    let name = NAMES[(self.s.born_count as usize * 7 + k) % NAMES.len()];
                    self.s.born_count += 1;
                    let f = new_fish(sp.key, name, morph, &mut rng);
                    *self.s.book.entry(sp.key.to_string()).or_insert(0) |= 1 << morph;
                    self.s.fish.push(f);
                }
                self.changed_fish = true;
                let m = format!("2 baby {} hatched!", nice(sp.key, sp.name).to_lowercase());
                self.say(m);
            }
        }
    }

    fn buy_fish(&mut self, i: usize) {
        let Some(sp) = self.species().get(i) else { return };
        if self.s.fish.len() >= MAX_FISH { return self.say(format!("The tank is full ({MAX_FISH} fish)")); }
        if !self.pay(sp.price) { return; }
        let mut rng = rand::thread_rng();
        let name = NAMES[(self.s.born_count as usize * 7 + self.s.fish.len()) % NAMES.len()].to_string();
        self.s.born_count += 1;
        let mut f = new_fish(sp.key, &name, 0, &mut rng);
        f.grown_h = 24.0;                                   // shop fish are half grown
        *self.s.book.entry(sp.key.to_string()).or_insert(0) |= 1;
        self.s.fish.push(f);
        self.changed_fish = true;
        let nd = needs(sp.key);
        let tip = if nd.school > 1 { format!(" - it wants {} friends", nd.school - 1) } else { String::new() };
        self.say(format!("Welcome, {name}!{tip}"));
    }

    fn buy_item(&mut self, i: &'static Item) {
        if self.s.decor.iter().any(|d| d == i.key) { return self.say("Already in your tank"); }
        if self.s.decor.len() >= MAX_DECOR { return self.say("No room - Sell something first"); }
        if !self.pay(i.price) { return; }
        self.s.decor.push(i.key.into());
        self.changed_decor = true;
        let m = format!("{} added - the fish love it", nice(i.key, i.name));
        self.say(m);
    }

    /// Serve customer `i` with a matching grown fish (from this tank first).
    fn serve(&mut self, i: usize) {
        let Some(c) = self.s.customers.get(i).cloned() else { return };
        let Some((here, k)) = self.matches(&c).into_iter().next() else { return self.say(format!("You have no grown {} yet", Self::wanted(&c).to_lowercase())) };
        let f = if here { self.s.fish.remove(k) } else { self.s.other.as_mut().unwrap().fish.remove(k) };
        self.s.customers.remove(i);
        self.s.coins += c.pay; self.s.sales += 1; self.s.rep = (self.s.rep + 4).min(100);
        self.changed_fish = true;
        self.say(format!("{} paid {}c for {}!", c.who, c.pay, f.name));
        self.sel = self.sel.min(self.s.customers.len().saturating_sub(1));   // stays in the shop
    }

    fn sell(&mut self, i: usize) {
        if i < self.s.fish.len() {
            let price = self.sell_price(&self.s.fish[i]);
            let f = self.s.fish.remove(i);
            self.s.coins += price;
            self.changed_fish = true;
            return self.say(format!("Sold {} for {price}c", f.name));
        }
        let d = i - self.s.fish.len();
        if d < self.s.decor.len() {
            let key = self.s.decor.remove(d);
            let back = item(&key).map(|x| x.price / 2).unwrap_or(0);
            self.s.coins += back;
            self.changed_decor = true;
            self.say(format!("Sold for {back}c"));
        }
    }

    /// Where each decoration stands (half-pixels), back to front: plants, then wood and rocks, then decorations.
    pub fn layout(&self) -> Vec<(String, u8)> {
        let mut layers: [Vec<&str>; 3] = Default::default();
        for d in &self.s.decor {
            let l = match item(d).map(|i| i.kind) { Some(Kind::Plant) => 0, Some(Kind::Wood) | Some(Kind::Rock) => 1, _ => 2 };
            layers[l].push(d);
        }
        let mut out = Vec::new();
        for (l, list) in layers.iter().enumerate() {
            let n = list.len() as f32;
            for (k, d) in list.iter().enumerate() {
                let slot = (k as f32 + 0.5 + [0.0, 0.33, 0.66][l]) / (n + 0.66);
                out.push((d.to_string(), (14.0 + slot * 134.0) as u8));
            }
        }
        out
    }

    /// Text page 7: f0 coins, f1 message, f2-f5 rows 1-4, f6 tank name, f7 food, f8 row 5, f9 menu title, f10 "3/20";
    /// n0 water, n1 clean, n2 light, n3 menu open, n4 highlighted row (0-4), n5 rows shown.
    pub fn view(&mut self) -> (Vec<String>, Vec<u8>) {
        let t = now();
        let s = &self.s;
        let mut f = vec![format!("{}c", s.coins)];
        let msg = match &self.note {
            Some((m, until)) if *until > t => m.clone(),
            _ => {
                let sick = s.fish.iter().filter(|f| f.health < 40.0 || f.sick).min_by(|a, b| a.health.total_cmp(&b.health));
                let sad = s.fish.iter().filter(|f| f.happy < 40.0).min_by(|a, b| a.happy.total_cmp(&b.happy));
                let hungry = s.fish.iter().any(|f| f.full <= 15.0);
                if let Some(f) = sick { format!("{} looks sick!", f.name) }
                else if s.clean < 25.0 { "The water is filthy!".into() }
                else if hungry { "Hungry fish!".into() }
                else if let Some(f) = sad { format!("{}: {}", f.name, f.why) }
                else if s.fish.is_empty() { "Press the knob: Shop for fish".into() }
                else if !s.customers.is_empty() && self.menu == Menu::Closed { format!("{} customer{} waiting in the store", s.customers.len(), if s.customers.len() > 1 { "s" } else { "" }) }
                else if !s.finds.is_empty() && self.menu == Menu::Closed { format!("{} find{} on the gravel", s.finds.len(), if s.finds.len() > 1 { "s" } else { "" }) }
                else { String::new() }
            }
        };
        f.push(msg);
        let rows = self.rows();
        let open = self.menu != Menu::Closed;
        let top = if rows.len() <= 5 { 0 } else { self.sel.saturating_sub(2).min(rows.len() - 5) };
        let shown: Vec<String> = (0..5).map(|k| rows.get(top + k).map(|r| format!("{}|{}", r.name, r.right)).unwrap_or_default()).collect();
        if open && self.note.as_ref().is_none_or(|n| n.1 <= t) { f[1] = rows.get(self.sel).map(|r| r.about.clone()).unwrap_or_default(); }
        f.extend(shown[..4].iter().cloned());
        f.push(s.name.clone());
        f.push(format!("food {}", s.food));
        f.push(shown[4].clone());
        f.push(if open { self.title() } else { String::new() });
        f.push(if open { format!("{}/{}", self.sel + 1, rows.len()) } else { String::new() });
        f.resize(13, String::new());
        let mut n = vec![self.salt() as u8, s.clean.round() as u8, s.light, open as u8, (self.sel - top) as u8, rows.len().min(5) as u8, 0, 0];
        if self.menu == Menu::Store {
            // the shop (n6): f2-f4 the customers "who|wanted|pay|patience %", f9 the sign; no list panel
            for (k, c) in s.customers.iter().take(3).enumerate() {
                let pat = (((c.until - t) / (6.0 * H)) * 100.0).clamp(0.0, 100.0) as u32;
                f[2 + k] = format!("{}|{}|{}c|{pat}", c.who, Self::wanted(c), c.pay);
            }
            for k in s.customers.len().min(3)..3 { f[2 + k].clear(); }
            f[5].clear(); f[8].clear(); f[10].clear();
            let base = s.name.trim_end_matches(" Tank").trim_end_matches(" tank").trim();
            f[9] = format!("{} Fish Shop  {}", if base.is_empty() { "My" } else { base }, "*".repeat((s.rep / 25) as usize + 1));
            n[3] = 0; n[4] = self.sel.min(2) as u8; n[5] = s.customers.len().min(3) as u8; n[6] = 1;
        }
        (f, n)
    }
}

trait Pipe: Sized { fn pipe<R>(self, f: impl FnOnce(Self) -> R) -> R { f(self) } }
impl<T> Pipe for T {}

/// The full name for the menu (the screen scrolls long ones), by key.
pub fn display_name(key: &str) -> &'static str {
    match key {
        "neon" => "Neon tetra",
        "guppy" => "Guppy",
        "zebra" => "Zebra danio",
        "cherry" => "Cherry barb",
        "rasbora" => "Harlequin rasbora",
        "molly" => "Molly",
        "cardinal" => "Cardinal tetra",
        "swordtail" => "Swordtail",
        "cory" => "Corydoras",
        "goldfish" => "Goldfish",
        "killi" => "Killifish",
        "glasscat" => "Glass catfish",
        "moor" => "Black moor",
        "gourami" => "Dwarf gourami",
        "betta" => "Betta",
        "pleco" => "Bristlenose pleco",
        "ram" => "German blue ram",
        "angel" => "Angelfish",
        "oscar" => "Oscar",
        "discus" => "Discus",
        "chromis" => "Green chromis",
        "clown" => "Clownfish",
        "banggai" => "Banggai cardinal",
        "pajama" => "Pajama cardinal",
        "goby" => "Watchman goby",
        "firefish" => "Firefish goby",
        "gramma" => "Royal gramma",
        "hawk" => "Flame hawkfish",
        "ytang" => "Yellow tang",
        "btang" => "Blue tang",
        "rabbit" => "Foxface rabbitfish",
        "beauty" => "Coral beauty",
        "powder" => "Powder blue tang",
        "puffer" => "Dogface puffer",
        "flame" => "Flame angelfish",
        "seahorse" => "Seahorse",
        "mandarin" => "Mandarin dragonet",
        "trigger" => "Picasso triggerfish",
        "idol" => "Moorish idol",
        "lion" => "Lionfish",
        "vallis" => "Tape grass",
        "hornwort" => "Hornwort",
        "duckweed" => "Duckweed",
        "javamoss" => "Java moss",
        "mossball" => "Moss ball",
        "wisteria" => "Water wisteria",
        "javafern" => "Java fern",
        "crypt" => "Cryptocoryne",
        "amazon" => "Amazon sword",
        "anubias" => "Anubias",
        "cholla" => "Cholla wood",
        "malaysian" => "Malaysian driftwood",
        "bogwood" => "Bogwood",
        "spider" => "Spider wood",
        "mopani" => "Mopani wood",
        "ribbon" => "Ribbon wood",
        "manzanita" => "Manzanita branch",
        "horn" => "Horn wood",
        "azalea" => "Azalea root",
        "bonsai" => "Bonsai driftwood",
        "pebbles" => "River pebbles",
        "slate" => "Slate",
        "dragon" => "Dragon stone",
        "seiryu" => "Seiryu stone",
        "elephant" => "Elephant skin stone",
        "basalt" => "Basalt",
        "lava" => "Lava rock",
        "holey" => "Live rock",
        "quartz" => "Quartz",
        "pagoda_stone" => "Pagoda stone",
        "nofishing" => "No fishing sign",
        "snail" => "Snail shell",
        "barrel" => "Barrel",
        "skull" => "Skull",
        "anchor" => "Anchor",
        "amphora" => "Amphora",
        "wheel" => "Ship's wheel",
        "skelwheel" => "Skeleton at the wheel",
        "arch" => "Stone arch",
        "tower" => "Tower",
        "tiki" => "Tiki head",
        "bridge" => "Bridge",
        "diver" => "Diver",
        "helmet" => "Diving helmet",
        "columns" => "Columns",
        "well" => "Wishing well",
        "castle" => "Castle",
        "buddha" => "Buddha",
        "moai" => "Moai head",
        "shellbubbler" => "Bubbling clam",
        "coralarch_f" => "Coral arch",
        "submarine" => "Submarine",
        "pagoda" => "Pagoda",
        "gate" => "Gate",
        "chest" => "Treasure chest",
        "volcano" => "Volcano",
        "shipwreck" => "Shipwreck",
        "crystal" => "Crystal cave",
        "treasure" => "Treasure pile",
        "seastar" => "Sea star",
        "urchin" => "Sea urchin",
        "barnacle" => "Barnacle rock",
        "deepanchor" => "Deep-sea anchor",
        "trident" => "Trident",
        "barrelnet" => "Barrel and net",
        "seafan" => "Sea fan",
        "nautilus" => "Nautilus shell",
        "skullrock" => "Skull rock",
        "sponge" => "Sponge",
        "jelly" => "Jellyfish",
        "bell" => "Ship's bell",
        "anemone" => "Anemone",
        "diver_s" => "Diver",
        "reefpillar" => "Reef pillar",
        "lighthouse" => "Lighthouse",
        "braincoral" => "Brain coral",
        "clam" => "Giant clam",
        "coraltower" => "Coral tower",
        "sharkjaw" => "Shark jaws",
        "sub" => "Submarine",
        "mermaid" => "Mermaid",
        "octo" => "Octopus",
        "coralarch" => "Coral arch",
        "piratechest" => "Pirate chest",
        "coralcastle" => "Coral castle",
        "plane" => "Sunken plane",
        "grotto" => "Grotto",
        "galleon" => "Galleon",
        "treasure_s" => "Treasure pile",
        _ => "",
    }
}

/// One menu row: the name, what's on the right (price, "OWNED", ">"), and a line about it for the message bar.
pub struct Row { pub name: String, pub right: String, pub about: String }
fn row(name: impl Into<String>, right: impl Into<String>, about: impl Into<String>) -> Row { Row { name: name.into(), right: right.into(), about: about.into() } }

/// The full name if there is one, else the short label in normal case.
fn nice(key: &str, short: &str) -> String {
    let d = display_name(key);
    if !d.is_empty() { return d.to_string(); }
    let w = short.to_lowercase(); let mut c = w.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}



#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn menu_rows_match_what_press_acts_on() {
        for water in ["fresh", "salt"] {
            let mut t = Tank { s: new_tank("Test", water), menu: Menu::Closed, sel: 0, note: None, food_drop: 0, changed_fish: false, changed_decor: false, menu_at: 0.0, saved_at: None };
            t.s.fish.clear();
            let mut menus = vec![Menu::Main, Menu::Feed, Menu::MyFish, Menu::Store, Menu::Shop, Menu::Supplies, Menu::Sell, Menu::Care, Menu::Book];
            menus.extend((0..t.categories().len() as u8).map(Menu::ShopList));
            for m in menus {
                t.menu = m;
                let (items, rows) = (t.items(), t.rows());
                assert_eq!(items.len(), rows.len(), "{water} {m:?}");
                for r in &rows { assert!(!r.name.is_empty() && r.name.len() + r.right.len() < 39, "{water} {m:?} {}", r.name); }
                for sel in 0..rows.len() { t.sel = sel; let (f, n) = t.view(); assert!(n[4] < 5 && f[9].len() > 0); }
            }
        }
        for sp in FRESH.iter().chain(SALT.iter()) { assert!(!display_name(sp.key).is_empty(), "{} has a full name", sp.key); }
    }

    fn test_tank(water: &str) -> Tank {
        let mut t = Tank { s: new_tank("Test", water), menu: Menu::Closed, sel: 0, note: None, food_drop: 0, changed_fish: false, changed_decor: false, menu_at: 0.0, saved_at: None };
        t.tidy();
        t
    }
    fn test_dir() {
        let d = std::env::temp_dir().join(format!("nd104-tank-test-{}", std::process::id()));
        std::env::set_var("ND104_CONFIG_DIR", &d);
        std::env::set_var("XDG_CONFIG_HOME", &d);
        let _ = std::fs::create_dir_all(paths::config_dir());
    }

    #[test]
    fn neglect_kills_and_care_pays() {
        test_dir();
        let mut t = test_tank("fresh");
        t.s.coins = 100;
        t.buy_fish(1); t.buy_fish(9);                          // a guppy and a goldfish (plus the 5 starter neons)
        assert_eq!(t.s.fish.len(), 7);
        t.s.heater = false;                                    // goldfish like it cool...
        assert!(Tank::mood(&t.s, 0).1.contains("Too cold"), "...but neons don't: {}", Tank::mood(&t.s, 0).1);
        t.s.heater = true;
        assert!(Tank::mood(&t.s, 6).1.contains("Too warm"));
        for _ in 0..24 { t.s.last -= H; t.feed(0); t.s.clean = 100.0; t.update(0); }
        assert_eq!(t.s.fish.len(), 7, "well-kept fish must live");
        assert!(!t.s.finds.is_empty(), "happy fish leave finds");
        for _ in 0..80 { t.s.last -= H; t.update(0); }
        assert!(t.s.fish.is_empty(), "neglected fish die");
        assert_eq!(t.s.graveyard, 7);
    }

    #[test]
    fn needs_breeding_store_and_two_tanks() {
        test_dir();
        let mut rng = rand::thread_rng();
        let mut t = test_tank("fresh");
        // a school: 2 neons are lonely, 5 are fine
        t.s.fish.truncate(2);
        assert!(Tank::mood(&t.s, 0).1.contains("Lonely"));
        // food: neons eat flakes, a pleco doesn't
        t.s.fish.clear();
        t.s.fish.push(new_fish("pleco", "P", 0, &mut rng));
        t.s.frozen = 3;
        t.feed(2); assert_eq!(t.s.frozen, 3, "nobody here eats frozen food");
        t.s.wafers = 1; t.feed(3); assert_eq!(t.s.wafers, 0);
        // breeding: a happy grown pair of guppies has babies (sooner or later)
        t.s.fish.clear();
        for sex in [1, 2] { let mut f = new_fish("guppy", "G", 2, &mut rng); f.sex = sex; f.grown_h = 60.0; f.happy = 95.0; f.full = 100.0; t.s.fish.push(f); }
        let mut born = 0;
        for _ in 0..400 { for f in &mut t.s.fish { f.full = 100.0; f.happy = 95.0; } t.s.clean = 100.0; born += Tank::simulate(&mut t.s, 1.0, &mut rng).born.len(); if born > 0 { break; } }
        assert!(born > 0 && t.s.fish.len() > 2, "a happy pair breeds");
        assert!(t.s.fish[2..].iter().all(|b| b.grown_h < 2.0));
        // the store: a customer wants a grown guppy; serving pays and raises the reputation
        t.s.customers = vec![Customer { who: "Ana".into(), species: "guppy".into(), morph: 0, pay: 20, until: now() + H }];
        let (coins, rep, n) = (t.s.coins, t.s.rep, t.s.fish.len());
        t.open(Menu::Store, 0); t.press();
        assert_eq!(t.s.coins, coins + 20); assert!(t.s.rep > rep); assert_eq!(t.s.fish.len(), n - 1);
        t.s.customers = vec![Customer { who: "Ben".into(), species: "oscar".into(), morph: 0, pay: 99, until: now() + H }];
        t.open(Menu::Store, 0); t.press();
        assert_eq!(t.s.customers.len(), 1, "no oscar: the customer keeps waiting");
        // two tanks: switching swaps the fish, keeps the purse
        let (coins, here) = (t.s.coins, t.s.fish.len());
        t.menu = Menu::Closed; t.turn(1);
        assert!(t.salt() && t.s.coins == coins && t.s.fish.iter().all(|f| is_salt_species(&f.species)));
        t.turn(-1);
        assert!(!t.salt() && t.s.fish.len() == here);
        // Calc = back one step
        t.open(Menu::ShopList(0), 3); t.back(); assert_eq!((t.menu, t.sel), (Menu::Shop, 1));
        t.back(); assert_eq!(t.menu, Menu::Main); t.back(); assert_eq!(t.menu, Menu::Closed);
        // every row fits the screen, every menu
        for m in [Menu::Main, Menu::Feed, Menu::MyFish, Menu::Store, Menu::Shop, Menu::Supplies, Menu::Sell, Menu::Care, Menu::Book, Menu::ShopList(0), Menu::ShopList(4)] {
            t.open(m, 0);
            for r in t.rows() { assert!(r.name.len() + r.right.len() + 1 <= 39, "{m:?} {}|{}", r.name, r.right); }
            let (f, _) = t.view(); assert!(!f[9].is_empty());
        }
    }

    #[test]
    fn every_picture_exists() {
        for s in FRESH.iter().chain(SALT.iter()) { assert!(crate::tank_art::has(s.key), "missing fish picture {}", s.key); }
        for i in ITEMS.iter() { assert!(crate::tank_art::has(i.key), "missing picture {}", i.key); }
        for (_, p) in FIND_PICTURES { assert!(crate::tank_art::has(p), "missing find picture {p}"); }
        assert!(crate::tank_art::has("flakes"));
    }
}

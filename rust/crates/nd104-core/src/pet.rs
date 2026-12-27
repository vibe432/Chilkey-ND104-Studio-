//! The ND104 pet: 5 species in any colour. Meals and snacks (snacks add weight), toys that keep it busy,
//! sickness and medicine, misbehaving that you scold (discipline) and good moments you praise (bond).
//! Stats drift with real time; it grows over days. Left starving (or sick and filthy) for 48 hours it dies,
//! after warnings at 12, 24 and 36 hours; then a new egg moves into the same house (see pet_home).
use crate::{paths, pet_home::{self, Home}, sprites, store};
use rand::Rng;
use serde::{Deserialize, Serialize};

fn now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() }
fn d_sprout() -> String { "sprout".into() }
fn d_weight() -> f64 { 10.0 }
fn d_half() -> f64 { 50.0 }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PetState {
    pub name: String, pub born: f64, pub last: f64,
    pub food: f64, pub fun: f64, pub energy: f64, pub clean: f64,
    pub mess: u32, pub asleep: bool, #[serde(default)] pub mess_clock: f64,
    #[serde(default = "d_sprout")] pub species: String,
    #[serde(default)] pub color: String,
    #[serde(default = "d_weight")] pub weight: f64,
    #[serde(default)] pub discipline: f64,
    #[serde(default = "d_half")] pub bond: f64,
    #[serde(default)] pub sick: bool,
    #[serde(default)] pub doses: u8,
    #[serde(default)] pub naughty_until: f64,
    #[serde(default)] pub next_naughty: f64,
    #[serde(default)] pub toy: String,
    #[serde(default)] pub toy_until: f64,
    #[serde(default)] pub snacks_today: u32,
    #[serde(default)] pub day: String,
    #[serde(default)] pub good_until: f64,
    #[serde(default)] pub coins: u32,
    #[serde(default)] pub pantry: std::collections::BTreeMap<String, u32>,   // bought food: icon -> how many
    #[serde(default)] pub toys: Vec<String>,                                 // bought toys (icons), kept forever
    #[serde(default)] pub traveler_until: f64,                               // the traveling merchant is here until
    #[serde(default)] pub traveler_items: Vec<String>,
    #[serde(default)] pub next_traveler: f64,
    #[serde(default)] pub danger_since: f64,                                 // starving / sick and filthy since (0 = fine)
    #[serde(default)] pub warned: u8,                                        // warnings given (12, 24, 36 h)
    #[serde(default)] pub dead_at: f64,                                      // 0 = alive
}

/// Hours in danger before the pet dies, and when it warns.
pub const DIE_AFTER_H: f64 = 48.0;
const WARN_AT_H: [f64; 3] = [12.0, 24.0, 36.0];
const NAMES: [&str; 12] = ["Sprout", "Mochi", "Pip", "Bean", "Nori", "Peanut", "Tofu", "Biscuit", "Pebble", "Clover", "Dumpling", "Maple"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu { Main, Feed, Toys, Games, Shop, Traveler, Home, Decor(u8) }

pub const MAIN: [&str; 11] = ["FEED", "PLAY", "TOYS", "SHOP", "HOME", "CLEAN", "MEDICINE", "SLEEP", "PRAISE", "SCOLD", "STATS"];
/// label, icon, food, fun, weight, snack, price (0 = always free)
pub const FOODS: [(&str, &str, f64, f64, f64, bool, u32); 12] = [
    ("RICE BALL", "riceball", 30.0, 0.0, 1.0, false, 0), ("BERRY", "berry", 10.0, 10.0, 0.0, true, 0),
    ("APPLE", "apple", 15.0, 5.0, 0.0, true, 3), ("SALAD", "salad", 20.0, 0.0, -1.0, false, 5),
    ("COOKIE", "cookie", 5.0, 15.0, 1.0, true, 5), ("CANDY", "candy", 0.0, 15.0, 1.0, true, 4),
    ("SMOOTHIE", "smoothie", 15.0, 10.0, 0.0, true, 7), ("FISH", "fish", 35.0, 0.0, 1.5, false, 8),
    ("ICE CREAM", "icecream", 5.0, 25.0, 2.0, true, 9), ("CAKE", "cake", 5.0, 25.0, 2.5, true, 10),
    ("PIZZA", "pizza", 40.0, 10.0, 3.0, false, 12), ("SUSHI", "sushi", 35.0, 10.0, 0.5, false, 15)];
/// The traveling merchant's rare foods and toys (same layouts as FOODS / TOYS).
pub const RARE_FOODS: [(&str, &str, f64, f64, f64, bool, u32); 3] = [
    ("GOLD APPLE", "goldapple", 100.0, 100.0, 0.0, false, 30), ("STAR CANDY", "starcandy", 0.0, 50.0, 0.0, true, 25),
    ("POTION", "potion", 10.0, 10.0, 0.0, false, 35)];
pub const RARE_TOYS: [(&str, &str, u32, f64, f64, f64, f64); 2] = [
    ("RAINBOWKITE", "rainbowkite", 60, 35.0, 4.0, 6.0, 90.0), ("ROBO PAL", "robopal", 70, 25.0, 0.0, 15.0, 120.0)];
/// label, icon, price (0 = always yours), fun, energy cost, bond, minutes busy
pub const TOYS: [(&str, &str, u32, f64, f64, f64, f64); 9] = [
    ("BALL", "ball", 0, 15.0, 5.0, 0.0, 30.0), ("YARN", "yarn", 10, 15.0, 2.0, 2.0, 30.0), ("BUBBLES", "bubbles", 12, 18.0, 2.0, 2.0, 20.0),
    ("BLOCKS", "blocks", 15, 15.0, 1.0, 3.0, 40.0), ("BOOK", "book", 18, 10.0, 0.0, 5.0, 45.0), ("KITE", "kite", 20, 25.0, 8.0, 3.0, 30.0),
    ("PLUSH", "plush", 25, 12.0, 0.0, 8.0, 60.0), ("DRUM", "drum", 30, 25.0, 4.0, 2.0, 30.0), ("ROBOT", "robot", 40, 30.0, 2.0, 5.0, 60.0)];
pub const GAMES: [&str; 6] = ["QUICK KEYS", "ECHO", "BLOCKS", "ROCK-PAPER", "ARROWS", "SAFE CRACK"];
/// Kept for older callers.
pub const ACTIONS: [&str; 4] = ["FEED", "PLAY", "SLEEP", "CLEAN"];

/// What the engine should do after a knob press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press { Redraw, Game(usize) }

pub struct Pet {
    pub s: PetState,
    pub menu: Menu,
    pub sel: usize,
    pub menu_games: bool,                       // kept for the engine's page-leave reset
    pub mood: Option<(usize, f64)>,             // sprite mood + until
    pub note: Option<(String, f64)>,
    pub flash_item: Option<(String, f64)>,
    pub stats_until: f64,
    pub home: Home,
    /// A warning for the engine to make noise about (flash the keyboard): taken once.
    pub alert: Option<String>,
    mtime: Option<std::time::SystemTime>,
}

/// What the room shows: the thing in every spot (pet_home::SPOTS order, the one being browsed swapped in), and
/// whether the pet has died.
#[derive(Clone, Debug, Default)]
pub struct RoomView { pub spots: Vec<String>, pub dead: bool, pub danger_h: Option<f64> }

pub fn new_state(name: &str, species: &str, color: &str) -> PetState {
    let t = now();
    PetState { name: name.into(), born: t, last: t, food: 80.0, fun: 80.0, energy: 90.0, clean: 100.0, mess: 0, asleep: false,
               mess_clock: 0.0, species: species.into(), color: color.into(), weight: 10.0, discipline: 0.0, bond: 50.0,
               sick: false, doses: 0, naughty_until: 0.0, next_naughty: t + 3.0 * 3600.0, toy: String::new(), toy_until: 0.0,
               snacks_today: 0, day: String::new(), good_until: 0.0, coins: 10, pantry: Default::default(), toys: Vec::new(),
               traveler_until: 0.0, traveler_items: Vec::new(), next_traveler: t + 6.0 * 3600.0, danger_since: 0.0, warned: 0, dead_at: 0.0 }
}

impl Pet {
    pub fn load() -> Pet {
        let file = paths::pet_file();
        let s: Option<PetState> = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok());
        let fresh = s.is_none();
        let mut p = Pet { s: s.unwrap_or_else(|| new_state("Sprout", "sprout", "mint")), menu: Menu::Main, sel: 0, menu_games: false,
                          mood: None, note: None, flash_item: None, stats_until: 0.0, home: Home::load(), alert: None, mtime: store::mtime(&file) };
        if p.s.color.is_empty() { p.s.color = sprites::default_color(&p.s.species).into(); }
        if fresh { p.save(); }
        p
    }

    pub fn save(&mut self) {
        let _ = paths::write_atomic(&paths::pet_file(), serde_json::to_string(&self.s).unwrap().as_bytes());
        self.mtime = store::mtime(&paths::pet_file());
    }

    fn reload_if_changed(&mut self) {
        let m = store::mtime(&paths::pet_file());
        if m != self.mtime {
            if let Some(s) = std::fs::read_to_string(paths::pet_file()).ok().and_then(|t| serde_json::from_str::<PetState>(&t).ok()) {
                self.s = s;
                if self.s.color.is_empty() { self.s.color = sprites::default_color(&self.s.species).into(); }
            }
            self.mtime = m;
        }
    }

    pub fn stage(&self) -> &'static str { stage_for(now() - self.s.born) }
    fn ideal_weight(&self) -> f64 { match self.stage() { "sprout" => 10.0, "sapling" => 20.0, "bloom" => 30.0, _ => 5.0 } }
    pub fn naughty(&self) -> bool { self.s.naughty_until > now() }
    pub fn traveler_here(&self) -> bool { self.s.traveler_until > now() && !self.s.traveler_items.is_empty() }
    pub fn toy_active(&self) -> bool { self.s.toy_until > now() && !self.s.toy.is_empty() }
    pub fn dead(&self) -> bool { self.s.dead_at > 0.0 }
    /// Hours it has been starving (or sick and filthy), if it is.
    pub fn danger_hours(&self) -> Option<f64> { (self.s.danger_since > 0.0 && !self.dead()).then(|| (now() - self.s.danger_since) / 3600.0) }

    pub fn update(&mut self) {
        self.reload_if_changed();
        let t = now();
        let h = ((t - self.s.last).clamp(0.0, 7.0 * 86400.0)) / 3600.0;
        self.s.last = t;
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        if self.s.day != today { self.s.day = today; self.s.snacks_today = 0; }
        if self.dead() || self.stage() == "seed" { return; }
        let toy = self.toy_active();
        let c = |v: f64| v.clamp(0.0, 100.0);
        let sick = self.s.sick;
        let s = &mut self.s;
        if s.asleep {
            s.energy = c(s.energy + 20.0 * h); s.food = c(s.food - 3.0 * h); s.fun = c(s.fun - h);
            if s.energy >= 100.0 { s.asleep = false; }
        } else {
            let k = if sick { 1.6 } else { 1.0 };
            s.food = c(s.food - 6.0 * k * h);
            s.fun = if toy { c(s.fun + 4.0 * h) } else { c(s.fun - 5.0 * k * h) };     // a toy keeps it busy
            s.energy = c(s.energy - 4.0 * k * h);
            if s.energy <= 0.0 { s.asleep = true; }
        }
        s.mess_clock += h;
        if s.mess_clock >= 3.0 && s.mess < 3 { s.mess_clock = 0.0; s.mess += 1; }
        s.clean = c(s.clean - (2.0 + 6.0 * s.mess as f64) * h);
        s.discipline = c(s.discipline - 0.5 * h);
        s.weight = (s.weight - 0.2 * h).max(1.0);
        let mut rng = rand::thread_rng();
        // getting sick: dirty, or too many snacks today
        let risk = h * ((if s.mess >= 2 || s.clean < 30.0 { 0.15 } else { 0.0 }) + (if s.snacks_today > 4 { 0.2 } else { 0.0 }));
        if !s.sick && risk > 0.0 && rng.gen::<f64>() < risk {
            s.sick = true;
            s.doses = rng.gen_range(1..=2);
        }
        // the traveling merchant: every 12-30 hours, stays 45 minutes, brings 3 rare items
        if s.next_traveler == 0.0 { s.next_traveler = t + rng.gen_range(2.0..8.0) * 3600.0; }
        if t > s.next_traveler && s.traveler_until < t {
            s.traveler_until = t + 45.0 * 60.0;
            s.next_traveler = t + rng.gen_range(12.0..30.0) * 3600.0;
            let mut pool: Vec<&str> = RARE_FOODS.iter().map(|f| f.1).chain(RARE_TOYS.iter().map(|x| x.1))
                .chain(pet_home::rares().into_iter().filter(|d| !self.home.owns(d.id)).map(|d| d.id)).collect();
            s.traveler_items.clear();
            while s.traveler_items.len() < 3 && !pool.is_empty() { let i = rng.gen_range(0..pool.len()); s.traveler_items.push(pool.remove(i).to_string()); }
            self.note = Some(("A traveling merchant is here!".into(), t + 30.0));
        }
        let s = &mut self.s;
        // misbehaving now and then (less often with more discipline)
        if !s.asleep && !s.sick && t > s.next_naughty {
            s.naughty_until = t + 20.0 * 60.0;
            s.next_naughty = t + rng.gen_range(2.0..5.0) * 3600.0 * (1.0 + s.discipline / 50.0);
        }
        self.check_danger(t);
    }

    /// Starving, or sick and filthy: the clock runs (warnings at 12 / 24 / 36 h, gone at 48 h). Fed and well: it stops.
    fn check_danger(&mut self, t: f64) {
        let s = &mut self.s;
        let danger = s.food <= 0.0 || (s.sick && s.clean <= 0.0);
        if !danger { s.danger_since = 0.0; s.warned = 0; return; }
        if s.danger_since == 0.0 { s.danger_since = t; }
        let h = (t - s.danger_since) / 3600.0;
        if h >= DIE_AFTER_H { return self.die(t); }
        let level = WARN_AT_H.iter().filter(|w| h >= **w).count() as u8;
        if level > s.warned {
            s.warned = level;
            let left = (DIE_AFTER_H - h).ceil();
            let m = format!("{} is fading - {left:.0} h left!", s.name);
            self.alert = Some(m);
            self.note = Some((format!("Please help me... {left:.0}h"), t + 30.0));
        }
    }

    fn die(&mut self, t: f64) {
        self.s.dead_at = t;
        self.s.asleep = false; self.s.toy_until = 0.0;
        self.home.graves.push(pet_home::Grave { name: self.s.name.clone(), species: self.s.species.clone(), color: self.s.color.clone(), born: self.s.born, died: t });
        self.home.save();
        self.alert = Some(format!("{} died", self.s.name));
        self.open(Menu::Main);
    }

    /// A new egg in the same house: coins, food, toys and the house stay.
    fn new_pet(&mut self) {
        let mut rng = rand::thread_rng();
        let old = self.s.name.clone();
        let names: Vec<&str> = NAMES.iter().copied().filter(|n| *n != old && !self.home.graves.iter().any(|g| g.name == *n)).collect();
        let name = names.get(rng.gen_range(0..names.len().max(1))).copied().unwrap_or("Sprout");
        let species = sprites::SPECIES[rng.gen_range(0..sprites::SPECIES.len())];
        let mut fresh = new_state(name, species, sprites::default_color(species));
        fresh.coins = self.s.coins.max(10);
        fresh.pantry = std::mem::take(&mut self.s.pantry);
        fresh.toys = std::mem::take(&mut self.s.toys);
        fresh.next_traveler = self.s.next_traveler;
        self.s = fresh;
        self.open(Menu::Main);
        self.say("A new egg!");
    }

    /// The room as it should look now (the thing being browsed in the HOME menu shows in its spot).
    pub fn room(&self) -> RoomView {
        let mut spots = self.home.all();
        if let Some(id) = self.preview() { if let Some(k) = pet_home::SPOTS.iter().position(|s| s.0 == pet_home::spot_of(id)) { spots[k] = id.to_string(); } }
        RoomView { spots, dead: self.dead(), danger_h: self.danger_hours() }
    }

    /// The HOME item highlighted right now, if any.
    fn preview(&self) -> Option<&'static str> {
        let Menu::Decor(k) = self.menu else { return None };
        self.decor_list(k).get(self.sel).map(|i| i.id)
    }

    /// What a spot's shop row offers: everything buyable plus the rare things you own.
    fn decor_list(&self, k: u8) -> Vec<&'static pet_home::Item> {
        let spot = pet_home::SPOTS.get(k as usize).map(|s| s.0).unwrap_or("wall");
        pet_home::for_spot(spot).into_iter().filter(|i| !i.rare || self.home.owns(i.id)).collect()
    }

    fn say(&mut self, t: &str) { self.note = Some((t.into(), now() + 4.0)); }
    fn show_item(&mut self, i: &str) { self.flash_item = Some((i.into(), now() + 3.0)); }
    fn happy(&mut self, secs: f64) { self.mood = Some((sprites::HAPPY, now() + secs)); }

    pub fn can_play(&mut self) -> bool {
        self.update();
        let msg = if self.stage() == "seed" { Some("Hatching soon...") } else if self.s.asleep { Some("Shh... sleeping") }
                  else if self.s.sick { Some("Too sick to play") } else if self.s.energy < 15.0 { Some("Too tired...") } else { None };
        if let Some(m) = msg { self.say(m); }
        msg.is_none()
    }

    pub fn items(&self) -> Vec<String> {
        if self.dead() && matches!(self.menu, Menu::Main) { return vec!["NEW PET".into(), "HOME".into()]; }
        match self.menu {
            Menu::Home => pet_home::SPOTS.iter().map(|s| s.1.to_string()).chain(["BACK".to_string()]).collect(),
            Menu::Decor(k) => {
                let spot = pet_home::SPOTS.get(k as usize).map(|s| s.0).unwrap_or("wall");
                let here = self.home.get(spot);
                self.decor_list(k).iter().map(|i| if i.id == here { format!("*{}", i.label) } else if self.home.owns(i.id) { i.label.to_string() } else { format!("{} {}", i.label, i.price) })   // the bubble says "45c (have 15)"
                    .chain(["BACK".to_string()]).collect()
            }
            Menu::Main => (if self.traveler_here() { vec!["TRAVELER".to_string()] } else { vec![] }).into_iter()
                .chain(MAIN.iter().map(|m| if *m == "SLEEP" && self.s.asleep { "WAKE".into() } else { m.to_string() })).collect(),
            Menu::Traveler => self.traveler_stock().iter().map(|(l, _, p, _)| format!("{} {p}c", shorten(l))).chain(["BACK".to_string()]).collect(),
            Menu::Feed => self.foods_owned().iter().map(|f| {
                let n = self.s.pantry.get(f.1).copied().unwrap_or(0);
                if f.6 == 0 { f.0.to_string() } else { format!("{} x{n}", f.0) }
            }).chain(["BACK".to_string()]).collect(),
            Menu::Toys => self.toys_owned().iter().map(|t| t.0.to_string()).chain(["BACK".to_string()]).collect(),
            Menu::Shop => FOODS.iter().filter(|f| f.6 > 0).map(|f| (f.0, f.6))
                .chain(TOYS.iter().filter(|t| t.2 > 0 && !self.s.toys.iter().any(|o| o == t.1)).map(|t| (t.0, t.2)))
                .map(|(l, p)| format!("{} {p}c", shorten(l))).chain(["BACK".to_string()]).collect(),
            Menu::Games => GAMES.iter().map(|g| g.to_string()).chain(["BACK".to_string()]).collect(),
        }
    }

    fn foods_owned(&self) -> Vec<(&'static str, &'static str, f64, f64, f64, bool, u32)> {
        FOODS.iter().chain(RARE_FOODS.iter()).filter(|f| f.6 == 0 || self.s.pantry.get(f.1).copied().unwrap_or(0) > 0).cloned().collect()
    }
    fn toys_owned(&self) -> Vec<(&'static str, &'static str, u32, f64, f64, f64, f64)> {
        TOYS.iter().chain(RARE_TOYS.iter()).filter(|t| t.2 == 0 || self.s.toys.iter().any(|o| o == t.1)).cloned().collect()
    }
    /// What the merchant has left: (label, icon, price, is_toy)
    /// (label, icon or house item id, price, is_toy); house items are the ones whose id has a dot.
    fn traveler_stock(&self) -> Vec<(&'static str, &'static str, u32, bool)> {
        self.s.traveler_items.iter().filter_map(|i| {
            RARE_FOODS.iter().find(|f| f.1 == i).map(|f| (f.0, f.1, f.6, false))
                .or_else(|| RARE_TOYS.iter().find(|t| t.1 == i && !self.s.toys.iter().any(|o| o == t.1)).map(|t| (t.0, t.1, t.2, true)))
                .or_else(|| pet_home::item(i).filter(|d| !self.home.owns(d.id)).map(|d| (d.label, d.id, d.price, false)))
        }).collect()
    }
    /// What the shop row `i` sells: (icon, price, is_toy)
    fn shop_item(&self, i: usize) -> Option<(&'static str, &'static str, u32, bool)> {
        FOODS.iter().filter(|f| f.6 > 0).map(|f| (f.0, f.1, f.6, false))
            .chain(TOYS.iter().filter(|t| t.2 > 0 && !self.s.toys.iter().any(|o| o == t.1)).map(|t| (t.0, t.1, t.2, true)))
            .nth(i)
    }

    /// Coins for a finished game.
    pub fn earn(&mut self, score: u32) -> u32 {
        let c = (1 + score / 2).min(25);
        self.s.coins += c;
        self.save();
        c
    }

    pub fn turn(&mut self, d: i32) {
        let n = self.items().len() as i32;
        self.sel = (self.sel as i32 + d).rem_euclid(n) as usize;
    }

    fn open(&mut self, m: Menu) { self.menu = m; self.sel = 0; self.menu_games = m == Menu::Games; }

    /// Knob press on the highlighted tile.
    pub fn press(&mut self) -> Press {
        self.update();
        let items = self.items();
        let label = items[self.sel].clone();
        if label == "BACK" {
            if let Menu::Decor(k) = self.menu { self.open(Menu::Home); self.sel = k as usize; } else { self.open(Menu::Main); }
            return Press::Redraw;
        }
        if self.dead() && self.menu == Menu::Main {
            if label == "NEW PET" { self.new_pet(); } else { self.open(Menu::Home); }
            self.save();
            return Press::Redraw;
        }
        if self.stage() == "seed" && !matches!(self.menu, Menu::Home | Menu::Decor(_)) && label != "HOME" { self.say("Hatching soon..."); return Press::Redraw; }
        match self.menu {
            Menu::Home => { let k = self.sel as u8; self.open(Menu::Decor(k)); let here = self.home.get(pet_home::SPOTS[k as usize].0);
                            self.sel = self.decor_list(k).iter().position(|i| i.id == here).unwrap_or(0); }
            Menu::Decor(k) => { if let Some(i) = self.decor_list(k).get(self.sel).copied() { self.place(i); } }
            Menu::Games => { let i = self.sel; self.open(Menu::Main); return Press::Game(i); }
            Menu::Feed => { if let Some(f) = self.foods_owned().get(self.sel).cloned() { self.feed(f); } }
            Menu::Toys => { if let Some(t) = self.toys_owned().get(self.sel).cloned() { self.give_toy(t); } }
            Menu::Shop => { if let Some(item) = self.shop_item(self.sel) { self.buy(item); } }
            Menu::Traveler => {
                if let Some(item) = self.traveler_stock().get(self.sel).cloned() {
                    let before = self.s.coins;
                    if let Some(d) = pet_home::item(item.1) { self.place(d); } else { self.buy(item); }
                    if self.s.coins < before { self.s.traveler_items.retain(|i| i != item.1); }   // one of each
                    if self.traveler_stock().is_empty() { self.open(Menu::Main); self.say("Sold out! See you next time"); }
                }
            }
            Menu::Main => match label.as_str() {
                "FEED" => if self.awake_ok() { self.open(Menu::Feed) },
                "PLAY" => if self.can_play() { self.open(Menu::Games) },
                "TOYS" => if self.awake_ok() { self.open(Menu::Toys) },
                "SHOP" => self.open(Menu::Shop),
                "HOME" => self.open(Menu::Home),
                "TRAVELER" => { self.open(Menu::Traveler); self.say("Rare goods, just for today!"); }
                "CLEAN" => self.clean(),
                "MEDICINE" => self.medicine(),
                "SLEEP" | "WAKE" => { self.s.asleep = !self.s.asleep; let m = if self.s.asleep { "Good night" } else { "Good morning!" }; self.say(m); }
                "PRAISE" => self.praise(),
                "SCOLD" => self.scold(),
                _ => self.stats_until = now() + 6.0,
            },
        }
        self.save();
        Press::Redraw
    }

    /// Put a house item in its spot, buying it first if it isn't yours yet.
    fn place(&mut self, i: &'static pet_home::Item) {
        let spot = pet_home::spot_of(i.id).to_string();
        if !self.home.owns(i.id) {
            if self.s.coins < i.price { let m = format!("Need {} more coins", i.price - self.s.coins); return self.say(&m); }
            self.s.coins -= i.price;
            self.home.owned.push(i.id.to_string());
            self.happy(2.0);
            let m = format!("New {}! {}c left", i.label.to_lowercase(), self.s.coins);
            self.say(&m);
        } else if self.home.get(&spot) == i.id {
            return self.say("Already there");
        } else {
            self.say(if i.id.ends_with(".none") { "Cleared!" } else { "So cozy!" });
            self.happy(2.0);
        }
        self.home.placed.insert(spot, i.id.to_string());
        self.home.save();
    }

    fn awake_ok(&mut self) -> bool {
        if self.s.asleep { self.say("Shh... sleeping"); return false; }
        true
    }

    fn buy(&mut self, (label, icon, price, toy): (&str, &str, u32, bool)) {
        if self.s.coins < price { let m = format!("Need {} more coins", price - self.s.coins); return self.say(&m); }
        self.s.coins -= price;
        if toy { self.s.toys.push(icon.into()); } else { *self.s.pantry.entry(icon.into()).or_insert(0) += 1; }
        self.show_item(icon);
        self.happy(2.0);
        let m = format!("Bought {}! {}c left", label.to_lowercase(), self.s.coins);
        self.say(&m);
        if toy && self.sel >= self.items().len().saturating_sub(1) { self.sel = 0; }   // the toy left the list
    }

    fn feed(&mut self, (label, icon, food, fun, weight, snack, price): (&str, &str, f64, f64, f64, bool, u32)) {
        if price > 0 {
            let n = self.s.pantry.get(icon).copied().unwrap_or(0);
            if n == 0 { return self.say("None left - visit the shop"); }
        }
        if self.naughty() && !snack && rand::random::<bool>() { self.say("No! Won't eat!"); self.mood = Some((sprites::NAUGHTY, now() + 3.0)); return; }
        if !snack && self.s.food >= 95.0 { self.say("I'm full!"); return; }
        if snack && self.s.snacks_today >= 6 { self.say("Tummy ache..."); return; }
        self.s.food = (self.s.food + food).min(100.0);
        self.s.fun = (self.s.fun + fun).min(100.0);
        self.s.weight = (self.s.weight + weight).max(1.0);
        if icon == "potion" { self.s.sick = false; self.s.doses = 0; self.s.energy = 100.0; }
        if price > 0 {
            if let Some(n) = self.s.pantry.get_mut(icon) { *n -= 1; }
            self.s.pantry.retain(|_, n| *n > 0);
            if self.sel >= self.items().len().saturating_sub(1) { self.sel = 0; }
        }
        if snack { self.s.snacks_today += 1; } else { self.s.good_until = now() + 120.0; }   // a meal is worth praising
        self.mood = Some((sprites::EAT, now() + 3.0));
        self.show_item(icon);
        let msg = if snack { format!("Yum, {}!", label.to_lowercase()) } else { "Yum!".into() };
        self.say(&msg);
    }

    fn give_toy(&mut self, (label, icon, _price, fun, energy, bond, minutes): (&str, &str, u32, f64, f64, f64, f64)) {
        self.s.toy = icon.into();
        self.s.toy_until = now() + minutes * 60.0;
        self.s.fun = (self.s.fun + fun).min(100.0);
        self.s.energy = (self.s.energy - energy).max(0.0);
        self.s.weight = (self.s.weight - energy / 10.0).max(1.0);
        self.s.bond = (self.s.bond + bond).min(100.0);
        self.happy(3.0);
        let m = format!("Playing with {}", label.to_lowercase());
        self.say(&m);
    }

    fn clean(&mut self) {
        if self.s.mess == 0 && self.s.clean > 90.0 { return self.say("Already clean"); }
        self.s.mess = 0; self.s.clean = 100.0; self.s.good_until = now() + 120.0;
        self.happy(3.0);
        self.say("Sparkly!");
    }

    fn medicine(&mut self) {
        self.show_item("pill");
        if !self.s.sick { self.s.fun = (self.s.fun - 10.0).max(0.0); self.mood = Some((sprites::SAD, now() + 3.0)); return self.say("Yuck! Not sick"); }
        self.s.doses = self.s.doses.saturating_sub(1);
        if self.s.doses == 0 { self.s.sick = false; self.s.good_until = now() + 120.0; self.happy(3.0); self.say("All better!"); }
        else { self.say("One more dose..."); }
    }

    fn praise(&mut self) {
        self.show_item("heart");
        if self.naughty() { self.s.discipline = (self.s.discipline - 10.0).max(0.0); return self.say("Hehe, more mischief"); }
        let good = self.s.good_until > now();
        self.s.bond = (self.s.bond + if good { 10.0 } else { 4.0 }).min(100.0);
        self.happy(3.0);
        self.say(if good { "Proud of me?!" } else { "Aww, thanks!" });
    }

    fn scold(&mut self) {
        self.show_item("anger");
        if self.naughty() {
            self.s.discipline = (self.s.discipline + 20.0).min(100.0);
            self.s.naughty_until = 0.0;
            self.mood = Some((sprites::SAD, now() + 3.0));
            self.say("Sorry...");
        } else {
            self.s.bond = (self.s.bond - 10.0).max(0.0);
            self.mood = Some((sprites::SAD, now() + 3.0));
            self.say("But I was good!");
        }
    }

    /// Reward after a game.
    pub fn played(&mut self, score: u32) {
        self.update();
        self.s.fun = (self.s.fun + (5 + score * 3).min(45) as f64).min(100.0);
        self.s.energy = (self.s.energy - 6.0).max(0.0);
        self.s.weight = (self.s.weight - 1.0).max(1.0);
        self.s.good_until = now() + 120.0;
        self.happy(4.0);
        self.save();
    }

    /// Which mood picture goes in the "sad" slot right now (sick and naughty borrow that slot).
    pub fn slot6_mood(&self) -> usize { if self.s.sick { sprites::SICK } else if self.naughty() { sprites::NAUGHTY } else { sprites::SAD } }

    /// Which icon sits beside the pet: a just-used item, else the toy, else the mess.
    pub fn item_shown(&self) -> Option<String> {
        let t = now();
        if let Some((i, until)) = &self.flash_item { if *until > t { return Some(i.clone()); } }
        if self.toy_active() { return Some(self.s.toy.clone()); }
        (self.s.mess > 0).then(|| "mess".to_string())
    }

    /// Fields + numbers for the screen's Pet page (text page 3).
    pub fn view(&mut self) -> (Vec<String>, Vec<u8>) {
        self.update();
        let t = now();
        let st = self.stage();
        let s = &self.s;
        let age_h = (t - s.born) / 3600.0;
        let age = if age_h < 1.0 { format!("{:.0} min", age_h * 60.0) } else if age_h < 48.0 { format!("{age_h:.0} h") } else { format!("{:.0} days", age_h / 24.0) };
        let stats = [("food", s.food), ("fun", s.fun), ("energy", s.energy), ("clean", s.clean)];
        let low = stats.iter().cloned().fold(("food", f64::MAX), |a, b| if b.1 < a.1 { b } else { a });
        let mood = self.mood.filter(|m| m.1 > t).map(|m| m.0);
        // frame A / B: B = 0xFF means no animation. Slot 6 holds sad / sick / naughty (see slot6_mood).
        let frames: (u8, u8) = if let Some(m) = mood {
            match m { sprites::EAT => (4, 0), sprites::HAPPY => (2, 3), _ => (6, 0xFF) }
        } else if st == "seed" { if t - s.born < 120.0 { (0, 1) } else { (2, 3) } }
          else if s.asleep { (5, 0xFF) } else if s.sick || self.naughty() { (6, 0) } else if self.toy_active() { (2, 3) }
          else if low.1 < 25.0 { (6, 0) } else { (0, 1) };
        let mut msg = if let Some(n) = self.note.as_ref().filter(|n| n.1 > t) { n.0.clone() }
            else if st == "seed" { "Hatching soon...".into() } else if s.asleep { "Zzz...".into() }
            else if s.sick { "I feel sick...".into() } else if self.naughty() { "Being naughty!".into() }
            else if low.1 < 40.0 { match low.0 { "food" => "Hungry!", "fun" => "Bored...", "energy" => "Sleepy...", _ => "Needs a bath" }.into() }
            else if self.toy_active() { "Busy playing".into() } else { "Happy :)".into() };
        let stage_name = match st { "seed" => "Egg", "sprout" => "Baby", "sapling" => "Kid", _ => "Grown-up" };
        let (mut name, mut line) = (s.name.clone(), format!("{stage_name} - {age} - {}c", s.coins));
        if self.stats_until > t {
            let chubby = if s.weight > self.ideal_weight() + 10.0 { " (chubby)" } else { "" };
            name = format!("{:.0} g{chubby}", s.weight);
            line = format!("Discipline {:.0}% - Bond {:.0}%", s.discipline, s.bond);
            msg = format!("Age {age}");
        }
        if self.menu == Menu::Feed { msg = "What to eat?".into(); }
        if self.menu == Menu::Toys { msg = "Pick a toy".into(); }
        if self.menu == Menu::Shop { msg = format!("Shop - {} coins", s.coins); }
        if self.menu == Menu::Traveler {
            let mins = ((s.traveler_until - t) / 60.0).max(0.0) as u32;
            msg = format!("Merchant - {mins} min left");
        }
        if self.menu == Menu::Games { msg = "Pick a game!".into(); }
        if self.menu == Menu::Home { msg = format!("Decorate! {} coins", s.coins); }
        if let Menu::Decor(_) = self.menu {
            if let Some(i) = self.preview().and_then(pet_home::item) {
                msg = if self.home.owns(i.id) { format!("{} - yours", cap(i.label)) } else { format!("{} - {}c (have {})", cap(i.label), i.price, s.coins) };
            }
        }
        if let Some(h) = self.danger_hours().filter(|h| *h >= WARN_AT_H[0]) {
            line = format!("DANGER - {:.0} h left", (DIE_AFTER_H - h).ceil());
            if self.note.as_ref().is_none_or(|n| n.1 <= t) && matches!(self.menu, Menu::Main) { msg = "Please help me...".into(); }
        }
        if self.dead() {
            let lived = (s.dead_at - s.born) / 86400.0;
            line = if lived < 1.0 { format!("Lived {:.0} h", lived * 24.0) } else { format!("Lived {lived:.0} days") };
            if matches!(self.menu, Menu::Main) { msg = format!("{} passed away...", s.name); }
        }
        // 4 tiles at a time: the page of the highlighted item
        let items = self.items();
        let page = self.sel / 4;
        let mut tiles: Vec<String> = items.iter().skip(page * 4).take(4).cloned().collect();
        if page * 4 + 4 < items.len() { if let Some(l) = tiles.last_mut() { if l.len() < 9 { l.push_str(" >"); } } }
        tiles.resize(4, String::new());
        let mut f = vec![name, line, msg];
        f.extend(tiles);
        f.resize(13, String::new());
        let n = vec![s.food as u8, s.fun as u8, s.energy as u8, s.clean as u8, (self.sel % 4) as u8, frames.0, frames.1,
                     if self.item_shown().is_some() { 7 } else { 0xFF }];
        (f, n)
    }
}

fn cap(l: &str) -> String { let w = l.to_lowercase(); let mut c = w.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }

/// Shop labels must fit a 73 px tile with the price.
fn shorten(l: &str) -> String {
    match l { "ICE CREAM" => "ICECRM".into(), "SMOOTHIE" => "SMOOTHY".into(), "BUBBLES" => "BUBBLE".into(),
              "GOLD APPLE" => "GOLDAPL".into(), "STAR CANDY" => "STARCDY".into(), "RAINBOWKITE" => "RAINBOW".into(), "ROBO PAL" => "ROBOPAL".into(),
              _ => l.to_string() }
}

pub fn stage_for(age_s: f64) -> &'static str {
    if age_s < 180.0 { "seed" } else if age_s < 86400.0 { "sprout" } else if age_s < 3.0 * 86400.0 { "sapling" } else { "bloom" }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// All in one test: it points the config folder at a temporary one (never the real pet).
    #[test]
    fn death_new_pet_and_decorating() {
        // the same folder the tank test uses (tests run side by side; each only touches its own files)
        let dir = std::env::temp_dir().join(format!("nd104-tank-test-{}", std::process::id()));
        #[allow(unused_unsafe)] unsafe { std::env::set_var("ND104_CONFIG_DIR", &dir); std::env::set_var("XDG_CONFIG_HOME", &dir); }
        std::fs::create_dir_all(paths::config_dir()).unwrap();
        for f in ["pet.json", "pet_home.json"] { let _ = std::fs::remove_file(paths::config_dir().join(f)); }
        assert!(paths::pet_file().starts_with(&dir), "never the real pet");
        let mut p = Pet::load();
        p.s.born = now() - 5.0 * 86400.0;
        // starving: the clock starts, warns at 12 h (once), dies at 48 h
        p.s.food = 0.0; p.update();
        assert!(p.s.danger_since > 0.0 && p.alert.is_none());
        p.s.danger_since = now() - 13.0 * 3600.0; p.update();
        assert!(p.alert.take().is_some_and(|a| a.contains("35 h left")), "warns at 12 h");
        p.update(); assert!(p.alert.is_none(), "only once per step");
        assert!(p.view().0[1].starts_with("DANGER"));
        // fed: the clock stops
        p.s.food = 50.0; p.update(); assert_eq!(p.s.danger_since, 0.0);
        // decorating: browse (the room previews it), buy, place
        p.s.coins = 30;
        p.open(Menu::Home); p.sel = 3;                       // LIGHTS
        p.press(); assert_eq!(p.menu, Menu::Decor(3));
        let fairy = p.decor_list(3).iter().position(|i| i.id == "lights.fairy").unwrap();
        p.sel = fairy;
        assert_eq!(p.room().spots[3], "lights.fairy", "browsing shows it in the room");
        assert_eq!(p.home.get("lights"), "lights.none");
        p.press();
        assert_eq!(p.s.coins, 10); assert_eq!(p.home.get("lights"), "lights.fairy");
        assert!(Home::load().owns("lights.fairy"), "saved in pet_home.json");
        p.sel = p.decor_list(3).iter().position(|i| i.id == "lights.lantern").unwrap();
        p.press(); assert_eq!(p.home.get("lights"), "lights.fairy", "too expensive: not placed");
        assert!(!p.items().iter().any(|l| l.starts_with("DISCO")), "rare things aren't in the normal shop");
        // the merchant sells rare house things
        p.s.traveler_until = now() + 600.0; p.s.traveler_items = vec!["lights.disco".into()]; p.s.coins = 100;
        p.open(Menu::Traveler); p.sel = 0; p.press();
        assert!(p.home.owns("lights.disco") && p.home.get("lights") == "lights.disco" && p.s.coins == 35);
        // dies after 48 h: grave, NEW PET keeps coins, food and the house
        p.open(Menu::Main);
        p.s.food = 0.0; p.s.danger_since = now() - 49.0 * 3600.0; p.update();
        assert!(p.dead() && p.room().dead && p.alert.take().is_some_and(|a| a.contains("died")));
        assert_eq!(p.items(), vec!["NEW PET".to_string(), "HOME".to_string()]);
        let before = p.s.update_marker();
        p.update(); assert_eq!(p.s.update_marker(), before, "a dead pet's stats don't change");
        assert_eq!(Home::load().graves.len(), 1);
        let old = p.s.name.clone();
        p.sel = 0; p.press();
        assert!(!p.dead() && p.s.name != old && p.s.coins == 35 && p.home.get("lights") == "lights.disco");
        for f in ["pet.json", "pet_home.json"] { let _ = std::fs::remove_file(paths::config_dir().join(f)); }
    }
}

#[cfg(test)]
impl PetState { fn update_marker(&self) -> (u64, u64) { (self.food.to_bits(), self.fun.to_bits()) } }

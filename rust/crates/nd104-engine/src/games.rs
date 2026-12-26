//! Pet games. Each has its own screen (the firmware's game screen: title/score/lives, a countdown bar the screen
//! animates itself, three pictures with the pet reacting in the middle, a big line, choice tiles and a lock-pick bar).
//! Blocks keeps its own drawn playfield.
use crate::platform::*;
use image::{Rgb, RgbImage};
use nd104_core::{device::Device, paths, pet::Pet, protocol as p, say, sprites};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameKind { QuickKeys, Echo, Blocks, Rps, Arrows, SafeCrack }

impl GameKind {
    pub fn needs_keyboard(self) -> bool { matches!(self, GameKind::QuickKeys | GameKind::Echo | GameKind::Arrows) }
    fn id(self) -> &'static str {
        match self { GameKind::QuickKeys => "quick", GameKind::Echo => "echo", GameKind::Blocks => "blocks",
                     GameKind::Rps => "rps", GameKind::Arrows => "arrows", GameKind::SafeCrack => "safe" }
    }
    fn name(self) -> &'static str {
        match self { GameKind::QuickKeys => "Quick Keys", GameKind::Echo => "Echo", GameKind::Blocks => "Blocks",
                     GameKind::Rps => "Rock Paper Scissors", GameKind::Arrows => "Arrow Match", GameKind::SafeCrack => "Safe Crack" }
    }
}

pub struct Game {
    pub kind: GameKind,
    keys: crossbeam_channel::Sender<u16>,
    rx: crossbeam_channel::Receiver<u16>,
    done: AtomicBool,
    score: AtomicU32,
    pet: Arc<Mutex<Pet>>,
}

const ESC: u16 = KEY_ESC;
// pet mood pictures (already on the screen) and game pictures (uploaded at the start of a game, slots 10-15)
const PET_IDLE: u8 = 0; const PET_HAPPY: u8 = 2; const PET_EAT: u8 = 4; const PET_SAD: u8 = 6;
const NONE: u8 = 0xFF;

/// What the game screen shows. Sent as text page 6.
#[derive(Clone)]
struct Hud { title: String, score: String, lives: String, big: String, tiles: [String; 4], msg: String,
             pics: [u8; 3], hl: u8, marker: u8, zone: (u8, u8), echo: bool }

impl Hud {
    fn new(title: &str) -> Hud {
        Hud { title: title.into(), score: String::new(), lives: String::new(), big: String::new(), tiles: Default::default(),
              msg: String::new(), pics: [NONE, PET_IDLE, NONE], hl: NONE, marker: NONE, zone: (0, 0), echo: false }
    }
}

fn hearts(n: usize) -> String { if n == 0 { String::new() } else { format!("LIVES {}", "* ".repeat(n).trim_end()) } }

impl Game {
    pub fn start(kind: GameKind, pet: Arc<Mutex<Pet>>) -> Arc<Game> {
        let (keys, rx) = crossbeam_channel::unbounded();
        let g = Arc::new(Game { kind, keys, rx, done: AtomicBool::new(false), score: AtomicU32::new(0), pet });
        let g2 = g.clone();
        std::thread::spawn(move || g2.run());
        g
    }
    pub fn over(&self) -> bool { self.done.load(Ordering::Relaxed) }
    pub fn quit(&self) { let _ = self.keys.send(ESC); }
    /// Typing keys (keyboard captured during the game).
    pub fn key(&self, code: u16, value: i32) { if value == 1 { let _ = self.keys.send(code); } }
    /// The knob. Blocks: paddle. Rock Paper Scissors / Lock Pick: turn = left/right, press = go. Others: press quits.
    pub fn knob(&self, code: u16, value: i32) {
        match self.kind {
            GameKind::Blocks => {
                let Ok(kb) = Device::keyboard() else { return };
                if code == KEY_VOLUMEUP || code == KEY_VOLUMEDOWN { let _ = p::blocks(&kb, 1, Some(if code == KEY_VOLUMEUP { 1 } else { -1 })); }
                else if KNOB_PRESS.contains(&code) && value == 1 { let _ = p::blocks(&kb, 3, None); }
            }
            GameKind::Rps | GameKind::SafeCrack => {
                if code == KEY_VOLUMEUP { let _ = self.keys.send(KEY_RIGHT); }
                else if code == KEY_VOLUMEDOWN { let _ = self.keys.send(KEY_LEFT); }
                else if KNOB_PRESS.contains(&code) && value == 1 { let _ = self.keys.send(KEY_ENTER); }
            }
            _ => if KNOB_PRESS.contains(&code) && value == 1 { self.quit(); },
        }
    }

    fn wait(&self, t: Duration) -> Option<u16> { self.rx.recv_timeout(t).ok() }
    fn add(&self, n: u32) { self.score.fetch_add(n, Ordering::Relaxed); }
    fn pts(&self) -> String { format!("SCORE {}", self.score.load(Ordering::Relaxed)) }

    fn draw(&self, h: &Hud, cache: &mut HashMap<(u8, usize), Vec<u8>>) {
        hud_log(h);
        let mut f = vec![h.title.clone(), h.score.clone(), h.lives.clone(), h.big.clone()];
        f.extend(h.tiles.iter().cloned());
        f.push(h.msg.clone());
        f.resize(13, String::new());
        let n = [h.pics[0], h.pics[1], h.pics[2], h.hl, h.marker, h.zone.0, h.zone.1, h.echo as u8];
        if let Ok(kb) = Device::keyboard() { let _ = p::text_page(&kb, 6, &f, &n, cache, false); }
    }

    fn countdown(&self, ms: u32) {
        if let Ok(kb) = Device::keyboard() { let ms = ms.min(65535) as u16; let _ = kb.np(&[24, 2, (ms >> 8) as u8, ms as u8]); }
    }
    fn countdown_off(&self) { if let Ok(kb) = Device::keyboard() { let _ = kb.np(&[24, 3]); } }

    fn run(&self) {
        // keyboard glow for the keyboard games (restored exactly afterwards)
        let mut glow: Option<(Device, p::Lighting)> = None;
        if matches!(self.kind, GameKind::QuickKeys | GameKind::Echo | GameKind::Arrows) {
            if let Ok(kb) = Device::keyboard() {
                if let Ok(Some(l)) = p::lighting_get(&kb) {
                    let _ = p::rgb_set(&kb, p::EFFECT, &[1]);
                    let _ = p::rgb_set(&kb, p::BRIGHT, &[255]);
                    glow = Some((kb, l));
                }
            }
        }
        let set = |hue: u8, bright: u8| if let Some((kb, _)) = &glow { let _ = p::rgb_set(kb, p::COLOR, &[hue, if bright > 0 { 255 } else { 0 }]); let _ = p::rgb_set(kb, p::BRIGHT, &[bright]); };
        let mut cache = HashMap::new();
        if self.kind != GameKind::Blocks {
            self.upload_pictures();
            if let Ok(kb) = Device::keyboard() { let _ = kb.np(&[24, 0]); }      // open the game screen
            std::thread::sleep(Duration::from_millis(150));
        }
        match self.kind {
            GameKind::QuickKeys => self.quick_keys(&mut cache, &set),
            GameKind::Echo => self.echo(&mut cache, &set),
            GameKind::Blocks => self.blocks(),
            GameKind::Rps => self.rps(&mut cache),
            GameKind::Arrows => self.arrows(&mut cache, &set),
            GameKind::SafeCrack => self.safe_crack(&mut cache),
        }
        if let Some((kb, l)) = &glow { let _ = p::lighting_restore(kb, l); }
        if self.kind != GameKind::Blocks {
            self.countdown_off();
            if let Ok(kb) = Device::keyboard() { let _ = kb.np(&[24, 1]); }      // back to the pet
        }
        let score = self.score.load(Ordering::Relaxed);
        let mut best: serde_json::Map<String, serde_json::Value> = std::fs::read_to_string(paths::games_file()).ok()
            .and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let prev = best.get(self.kind.id()).and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        if score > prev { best.insert(self.kind.id().into(), score.into()); let _ = paths::write_atomic(&paths::games_file(), serde_json::to_string(&best).unwrap().as_bytes()); }
        {
            let mut pet = self.pet.lock();
            pet.played(score.min(15));
            let coins = pet.earn(if self.kind == GameKind::SafeCrack { score / 5 } else { score });
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
            pet.note = Some((if score > prev { format!("New best! +{coins}c") } else { format!("Score {score} +{coins}c") }, t + 6.0));
        }
        say!("pet game {}: score {score}", self.kind.name());
        self.done.store(true, Ordering::Relaxed);
    }

    /// Game pictures into slots 10-15 (40x40, drawn here, ~0.4 s each).
    fn upload_pictures(&self) {
        let names: &[&str] = match self.kind {
            GameKind::QuickKeys => &["keycap"],
            GameKind::Arrows => &["up", "down", "left", "right"],
            GameKind::Rps => &["rock", "paper", "scissors"],
            GameKind::SafeCrack => &[],
            _ => &[],
        };
        let Ok(scr) = Device::screen_or_keyboard() else { return };
        for (i, n) in names.iter().enumerate() {
            let _ = p::pet_sprite(&scr, 10 + i as u8, &sprites::themed(picture(n)));
        }
    }

    // ------------------------------------------------------------ Quick Keys
    fn quick_keys(&self, cache: &mut HashMap<(u8, usize), Vec<u8>>, set: &dyn Fn(u8, u8)) {
        let mut h = Hud::new("QUICK KEYS");
        h.pics = [10, PET_IDLE, NONE];
        for (t, hue) in [("3", 0u8), ("2", 43), ("1", 85)] {
            h.big = format!("Get ready... {t}"); h.msg = "Press the letter before the bar runs out".into();
            self.draw(&h, cache); set(hue, 255);
            std::thread::sleep(Duration::from_millis(700));
        }
        let (mut limit, mut lives, mut last) = (3.0f32, 3usize, ' ');
        let letters: Vec<char> = "ASDFGHJKLQWERTYUIOPZXCVBNM".chars().collect();
        while lives > 0 {
            let mut letter = last;
            while letter == last { letter = letters[rand::random::<usize>() % letters.len()]; }
            last = letter;
            let mut start = Instant::now();
            h.score = self.pts(); h.lives = hearts(lives); h.big = format!("Press   {letter}"); h.msg = String::new(); h.pics[1] = PET_IDLE;
            self.draw(&h, cache);
            self.countdown((limit * 1000.0) as u32);
            loop {
                let left = limit - start.elapsed().as_secs_f32();
                if left <= 0.0 { set(0, 0); h.big = "Too slow!".into(); h.pics[1] = PET_SAD; self.draw(&h, cache); std::thread::sleep(Duration::from_millis(1200)); return; }
                let frac = left / limit;
                set(if frac > 0.66 { 85 } else if frac > 0.33 { 43 } else { 0 }, 255);
                let Some(code) = self.wait(Duration::from_secs_f32(left.min(0.05))) else { continue };
                if code == ESC { return; }
                match crate::platform::letter(code) {
                    Some(c) if c == letter => { self.add(1); limit = (limit * 0.93).max(0.6); h.pics[1] = PET_HAPPY; break; }
                    Some(c) => {
                        lives -= 1; set(0, 0);
                        h.big = format!("Not {c}!"); h.lives = hearts(lives); h.pics[1] = PET_SAD;
                        self.draw(&h, cache);
                        std::thread::sleep(Duration::from_millis(500));
                        if lives == 0 { break; }
                        start = Instant::now();
                        h.big = format!("Press   {letter}"); h.pics[1] = PET_IDLE; self.draw(&h, cache);
                        self.countdown((limit * 1000.0) as u32);
                    }
                    None => {}
                }
            }
            set(170, 255);
            std::thread::sleep(Duration::from_millis(80));
        }
        self.countdown_off();
        h.big = "Game over".into(); h.lives.clear(); h.pics[1] = PET_SAD; self.draw(&h, cache);
        std::thread::sleep(Duration::from_millis(1400));
    }

    // ------------------------------------------------------------ Echo: four coloured pads
    fn echo(&self, cache: &mut HashMap<(u8, usize), Vec<u8>>, set: &dyn Fn(u8, u8)) {
        let pads = [('A', 0u8), ('S', 43), ('D', 85), ('F', 170)];
        let idx = |c: char| pads.iter().position(|p| p.0 == c).unwrap_or(0);
        let mut h = Hud::new("ECHO");
        h.echo = true;
        h.tiles = ["A".into(), "S".into(), "D".into(), "F".into()];
        h.big = "Watch the pads...".into();
        self.draw(&h, cache);
        std::thread::sleep(Duration::from_millis(1200));
        let mut seq: Vec<char> = Vec::new();
        loop {
            seq.push(pads[rand::random::<usize>() % 4].0);
            h.score = format!("ROUND {}", seq.len()); h.big = "Watch...".into(); h.pics[1] = PET_IDLE;
            for c in &seq {
                h.hl = idx(*c) as u8; self.draw(&h, cache); set(pads[idx(*c)].1, 255);
                std::thread::sleep(Duration::from_millis((600 - seq.len() as u64 * 20).max(300)));
                h.hl = NONE; self.draw(&h, cache); set(pads[idx(*c)].1, 0);
                std::thread::sleep(Duration::from_millis(150));
            }
            while self.rx.try_recv().is_ok() {}
            h.big = "Your turn!".into(); self.draw(&h, cache);
            for (i, c) in seq.iter().enumerate() {
                let code = self.wait(Duration::from_secs(6));
                if code == Some(ESC) { return; }
                let got = code.and_then(letter);
                if let Some(g) = got.filter(|g| pads.iter().any(|p| p.0 == *g)) { h.hl = idx(g) as u8; self.draw(&h, cache); set(pads[idx(g)].1, 255); }
                if got != Some(*c) {
                    set(0, 0);
                    h.hl = idx(*c) as u8; h.big = format!("{}  It was {c}", if code.is_some() { "Wrong!" } else { "Too slow!" }); h.pics[1] = PET_SAD;
                    self.draw(&h, cache);
                    std::thread::sleep(Duration::from_millis(1600));
                    return;
                }
                h.big = format!("{} / {}", i + 1, seq.len());
                std::thread::sleep(Duration::from_millis(120));
                h.hl = NONE; self.draw(&h, cache); set(pads[idx(*c)].1, 0);
            }
            self.score.store(seq.len() as u32, Ordering::Relaxed);
            h.big = "Nice!".into(); h.pics[1] = PET_HAPPY; self.draw(&h, cache);
            std::thread::sleep(Duration::from_millis(800));
        }
    }

    // ------------------------------------------------------------ Rock Paper Scissors: you (left) vs the pet (right)
    fn rps(&self, cache: &mut HashMap<(u8, usize), Vec<u8>>) {
        const HANDS: [&str; 3] = ["ROCK", "PAPER", "SCISSORS"];
        let mut h = Hud::new("ROCK PAPER SCISSORS");
        h.tiles = ["ROCK".into(), "PAPER".into(), "SCISSORS".into(), String::new()];
        let (mut you, mut pet, mut pick) = (0u32, 0u32, 0usize);
        while you < 3 && pet < 3 {
            h.score = format!("YOU {you} - {pet} PET"); h.lives = "FIRST TO 3".into();
            h.hl = pick as u8; h.pics = [10 + pick as u8, PET_IDLE, NONE]; h.big = "Turn to pick, press!".into();
            self.draw(&h, cache);
            match self.wait(Duration::from_secs(60)) {
                None | Some(ESC) => return,
                Some(KEY_RIGHT) => pick = (pick + 1) % 3,
                Some(KEY_LEFT) => pick = (pick + 2) % 3,
                Some(KEY_ENTER) => {
                    for c in ["Rock...", "Paper...", "Scissors...", "SHOOT!"] {
                        h.big = c.into(); self.draw(&h, cache);
                        std::thread::sleep(Duration::from_millis(330));
                    }
                    let theirs = rand::random::<usize>() % 3;
                    h.pics = [10 + pick as u8, PET_IDLE, 10 + theirs as u8];
                    if theirs == pick { h.big = format!("{} vs {} - tie!", HANDS[pick], HANDS[theirs]); }
                    else if (pick + 3 - theirs) % 3 == 1 { you += 1; h.big = "You win the round!".into(); h.pics[1] = PET_SAD; }
                    else { pet += 1; h.big = "Pet wins the round!".into(); h.pics[1] = PET_HAPPY; }
                    h.score = format!("YOU {you} - {pet} PET");
                    self.draw(&h, cache);
                    std::thread::sleep(Duration::from_millis(1700));
                }
                _ => {}
            }
        }
        self.score.store(you * 3, Ordering::Relaxed);
        let won = you > pet;
        h.big = if won { "You win the match!".into() } else { "Pet wins the match!".into() };
        h.pics[1] = if won { PET_SAD } else { PET_HAPPY }; h.hl = NONE;
        self.draw(&h, cache);
        std::thread::sleep(Duration::from_millis(1800));
    }

    // ------------------------------------------------------------ Arrow Match: copy the pet's arrow with the arrow keys
    fn arrows(&self, cache: &mut HashMap<(u8, usize), Vec<u8>>, set: &dyn Fn(u8, u8)) {
        const DIRS: [(u16, &str); 4] = [(KEY_UP, "UP"), (KEY_DOWN, "DOWN"), (KEY_LEFT, "LEFT"), (KEY_RIGHT, "RIGHT")];
        let mut h = Hud::new("ARROW MATCH");
        for t in ["3", "2", "1"] {
            h.big = format!("Get ready... {t}"); h.msg = "Press the arrow key the pet shows".into();
            self.draw(&h, cache);
            std::thread::sleep(Duration::from_millis(700));
        }
        h.msg.clear();
        let (mut limit, mut lives, mut last) = (2.2f32, 3usize, 9usize);
        while lives > 0 {
            let mut d = last;
            while d == last { d = rand::random::<usize>() % 4; }
            last = d;
            let (code, word) = DIRS[d];
            h.score = self.pts(); h.lives = hearts(lives); h.big = word.into();
            h.pics = [10 + d as u8, PET_HAPPY, 10 + d as u8];
            self.draw(&h, cache);
            self.countdown((limit * 1000.0) as u32);
            let start = Instant::now();
            loop {
                let left = limit - start.elapsed().as_secs_f32();
                if left <= 0.0 { lives -= 1; set(0, 255); h.big = "Too slow!".into(); h.pics[1] = PET_SAD; h.lives = hearts(lives); self.draw(&h, cache); std::thread::sleep(Duration::from_millis(600)); break; }
                set(if left / limit > 0.5 { 85 } else { 43 }, 255);
                let Some(k) = self.wait(Duration::from_secs_f32(left.min(0.05))) else { continue };
                if k == ESC { return; }
                if k == code { self.add(1); limit = (limit * 0.92).max(0.5); set(170, 255); break; }
                if DIRS.iter().any(|x| x.0 == k) {
                    lives -= 1; set(0, 255);
                    h.big = "Wrong way!".into(); h.pics[1] = PET_SAD; h.lives = hearts(lives); self.draw(&h, cache);
                    std::thread::sleep(Duration::from_millis(600));
                    break;
                }
            }
        }
        self.countdown_off();
        h.big = "Game over".into(); h.pics = [NONE, PET_SAD, NONE]; self.draw(&h, cache);
        std::thread::sleep(Duration::from_millis(1400));
    }

    // ------------------------------------------------------------ Safe Crack: a combination dial turned by the knob
    /// Dial in each number of the combination, alternating direction like a real safe (RIGHT, then LEFT, ...).
    /// A click tells you you're on the number; press to lock it in. A wrong number is a strike (3 = game over).
    /// Each safe is worth more; later safes have longer combinations, exact numbers, fewer hints and less time.
    fn safe_crack(&self, cache: &mut HashMap<(u8, usize), Vec<u8>>) {
        let mut h = Hud::new("SAFE CRACK");
        h.echo = false;
        let (mut strikes, mut level, mut dial) = (0usize, 1u32, 0i32);
        let lives = |s: usize| format!("STRIKES {}", "X ".repeat(s).trim_end()).replace("STRIKES ", if s == 0 { "STRIKES -" } else { "STRIKES " });
        h.pics = [PET_IDLE, NONE, NONE];
        h.marker = 0;
        let mode = |h: &mut Hud| { h.zone = (0, 0); };
        mode(&mut h);
        h.big = "Turn the knob to spin the dial".into(); h.msg = "Press on the click".into();
        self.draw_safe(&h, cache);
        std::thread::sleep(Duration::from_millis(1600));
        h.msg.clear();
        'safes: loop {
            let len = (2 + level / 2).min(4) as usize;
            let tol: i32 = if level < 3 { 2 } else if level < 6 { 1 } else { 0 };
            let hints = level < 4;
            let secs = 45u32.saturating_sub(level * 3).max(15);
            let combo: Vec<i32> = (0..len).map(|_| (rand::random::<u32>() % 100) as i32).collect();
            h.tiles = Default::default();
            for i in 0..len { h.tiles[i] = "--".into(); }
            h.score = format!("SAFE {level} - {}", self.pts()); h.lives = lives(strikes);
            h.pics = [PET_IDLE, NONE, NONE];
            self.countdown(secs * 1000);
            let deadline = Instant::now() + Duration::from_secs(secs as u64);
            let mut i = 0;
            let mut moved_right = false; let mut moved_left = false;
            while i < len {
                let want_right = i % 2 == 0;
                let target = combo[i];
                let diff = ((dial - target).rem_euclid(100)).min((target - dial).rem_euclid(100));
                h.marker = dial as u8; h.hl = i as u8;
                let dir = if want_right { "RIGHT" } else { "LEFT" };
                h.big = if diff <= tol { format!("{dial:02}  *click*") } else if hints && diff <= 8 { format!("{dial:02}  close...") } else { format!("{dial:02}  turn {dir}") };
                self.draw_safe(&h, cache);
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    strikes += 1; h.lives = lives(strikes);
                    h.big = "Time's up - alarm!".into(); h.pics[0] = PET_SAD; self.draw_safe(&h, cache);
                    std::thread::sleep(Duration::from_millis(1400));
                    if strikes >= 3 { break 'safes; }
                    continue 'safes;
                }
                match self.wait(left.min(Duration::from_millis(300))) {
                    Some(ESC) => return,
                    Some(KEY_RIGHT) => { dial = (dial + 1).rem_euclid(100); moved_right = true; }
                    Some(KEY_LEFT) => { dial = (dial - 1).rem_euclid(100); moved_left = true; }
                    Some(KEY_ENTER) => {
                        let turned_right_way = if want_right { moved_right } else { moved_left };
                        if diff <= tol && turned_right_way {
                            h.tiles[i] = format!("{target:02}");
                            h.pics[0] = PET_HAPPY;
                            i += 1;
                            moved_right = false; moved_left = false;
                        } else {
                            strikes += 1; h.lives = lives(strikes);
                            h.big = if diff <= tol { format!("Wrong way - turn {dir}!") } else { "Wrong number - strike!".into() };
                            h.pics[0] = PET_SAD; self.draw_safe(&h, cache);
                            std::thread::sleep(Duration::from_millis(1100));
                            h.pics[0] = PET_IDLE;
                            if strikes >= 3 { break 'safes; }
                        }
                    }
                    _ => {}
                }
            }
            let points = 10 * level + deadline.saturating_duration_since(Instant::now()).as_secs() as u32;
            self.add(points);
            self.countdown_off();
            h.pics = [PET_EAT, NONE, NONE]; h.hl = NONE;
            h.big = format!("Safe open! +{points}"); h.score = format!("SAFE {level} - {}", self.pts());
            self.draw_safe(&h, cache);
            std::thread::sleep(Duration::from_millis(1600));
            level += 1;
        }
        self.countdown_off();
        h.big = format!("Caught! {} safes cracked", level - 1); h.pics = [PET_SAD, NONE, NONE];
        h.tiles = Default::default(); h.hl = NONE;
        self.draw_safe(&h, cache);
        std::thread::sleep(Duration::from_millis(1800));
    }

    /// The safe screen: same as draw() but with the dial mode (tile colours byte = 2).
    fn draw_safe(&self, h: &Hud, cache: &mut HashMap<(u8, usize), Vec<u8>>) {
        hud_log(h);
        let mut f = vec![h.title.clone(), h.score.clone(), h.lives.clone(), h.big.clone()];
        f.extend(h.tiles.iter().cloned());
        f.push(h.msg.clone());
        f.resize(13, String::new());
        let n = [h.pics[0], h.pics[1], h.pics[2], h.hl, h.marker.min(99), 0, 0, 2];
        if let Ok(kb) = Device::keyboard() { let _ = p::text_page(&kb, 6, &f, &n, cache, false); }
    }

    // ------------------------------------------------------------ Blocks: block breaker that runs on the screen
    fn blocks(&self) {
        let Ok(kb) = Device::keyboard() else { return };
        let _ = p::blocks(&kb, 0, None);
        let end = Instant::now() + Duration::from_secs(3);
        let active = |kb: &Device| p::blocks(kb, 4, None).ok().flatten().filter(|s| *s < 0x20);
        while Instant::now() < end && active(&kb).is_none_or(|s| s & 0x10 == 0) { std::thread::sleep(Duration::from_millis(100)); }
        let mut over_at: Option<Instant> = None;
        loop {
            if self.wait(Duration::from_millis(200)) == Some(ESC) { let _ = p::blocks(&kb, 2, None); break; }
            let Some(st) = active(&kb) else { continue };
            if st & 0x10 == 0 { break; }
            if st & 3 == 2 {
                if let Ok(Some(sc)) = p::blocks(&kb, 5, None) { if sc < 0x80 { self.score.store(sc as u32, Ordering::Relaxed); } }
                let t = *over_at.get_or_insert_with(Instant::now);
                if t.elapsed() > Duration::from_secs(10) { let _ = p::blocks(&kb, 2, None); }
            }
        }
        if let Ok(Some(sc)) = p::blocks(&kb, 5, None) { if sc < 0x80 { self.score.fetch_max(sc as u32, Ordering::Relaxed); } }
    }
}

// ---------------------------------------------------------------- game pictures (40x40 pixel art on the page colour)
pub fn picture(name: &str) -> RgbImage {
    let bg = Rgb([18, 18, 18]);
    let mut im = RgbImage::from_pixel(40, 40, bg);
    let mut put = |x: i32, y: i32, c: [u8; 3]| if (0..40).contains(&x) && (0..40).contains(&y) { im.put_pixel(x as u32, y as u32, Rgb(c)); };
    let rect = |put: &mut dyn FnMut(i32, i32, [u8; 3]), x0: i32, y0: i32, x1: i32, y1: i32, c: [u8; 3]| {
        for y in y0..=y1 { for x in x0..=x1 { put(x, y, c); } }
    };
    let disc = |put: &mut dyn FnMut(i32, i32, [u8; 3]), cx: i32, cy: i32, r: i32, c: [u8; 3]| {
        for y in -r..=r { for x in -r..=r { if x * x + y * y <= r * r { put(cx + x, cy + y, c); } } }
    };
    match name {
        "keycap" => {
            rect(&mut put, 4, 6, 35, 36, [90, 90, 96]);
            rect(&mut put, 6, 5, 33, 31, [214, 214, 220]);
            rect(&mut put, 9, 7, 30, 27, [236, 236, 242]);
        }
        "up" | "down" | "left" | "right" => {
            let g = [30, 215, 96];
            let (dx, dy): (i32, i32) = match name { "up" => (0, -1), "down" => (0, 1), "left" => (-1, 0), _ => (1, 0) };
            for t in -12i32..=12 {                                         // shaft
                for w in -3i32..=3 {
                    let (x, y) = if dx != 0 { (20 + t, 20 + w) } else { (20 + w, 20 + t) };
                    if t * (dx + dy) < 6 { put(x, y, g); }
                }
            }
            for k in 0..=12i32 {                                           // head
                for w in -k..=k {
                    let along = 6 + (12 - k);
                    let (x, y) = if dx != 0 { (20 + along * dx, 20 + w) } else { (20 + w, 20 + along * dy) };
                    put(x, y, g);
                }
            }
        }
        "rock" => { disc(&mut put, 20, 22, 14, [120, 120, 128]); disc(&mut put, 16, 18, 6, [150, 150, 158]); disc(&mut put, 26, 27, 3, [95, 95, 102]); }
        "paper" => {
            rect(&mut put, 9, 4, 31, 36, [240, 240, 240]);
            for y in [11, 17, 23, 29] { rect(&mut put, 13, y, 27, y, [170, 180, 200]); }
        }
        "scissors" => {
            for t in 0..22 { put(10 + t, 6 + t, [200, 205, 215]); put(11 + t, 6 + t, [200, 205, 215]); put(30 - t, 6 + t, [200, 205, 215]); put(29 - t, 6 + t, [200, 205, 215]); }
            disc(&mut put, 11, 31, 5, [230, 70, 80]); disc(&mut put, 29, 31, 5, [230, 70, 80]);
            disc(&mut put, 11, 31, 2, [18, 18, 18]); disc(&mut put, 29, 31, 2, [18, 18, 18]);
        }
        "lock" | "unlocked" => {
            let gold = [235, 190, 70];
            let lift = if name == "unlocked" { 7 } else { 0 };
            for a in 0..=180 {                                             // shackle
                let r = (a as f32).to_radians();
                for w in 0..3 { put(20 + ((9 - w) as f32 * r.cos()) as i32 + if lift > 0 { 6 } else { 0 }, 17 - lift - ((9 - w) as f32 * r.sin()) as i32, [180, 186, 196]); }
            }
            rect(&mut put, 11, 17 - lift, 13, 19, [180, 186, 196]);
            if lift == 0 { rect(&mut put, 27, 17, 29, 19, [180, 186, 196]); }
            rect(&mut put, 7, 19, 33, 36, gold);
            disc(&mut put, 20, 26, 3, [60, 45, 15]); rect(&mut put, 19, 27, 21, 32, [60, 45, 15]);
        }
        "pick" => {
            for t in 0..26 { put(6 + t, 33 - t / 2, [190, 196, 206]); put(6 + t, 34 - t / 2, [190, 196, 206]); }
            rect(&mut put, 30, 18, 33, 21, [190, 196, 206]);
            rect(&mut put, 2, 31, 9, 37, [150, 90, 60]);
        }
        _ => {}
    }
    im
}

/// Recordings/tests only ($ND104_GAME_HUD = a file): each drawn HUD as one line "big|hl|marker", so a bot can play.
fn hud_log(h: &Hud) {
    if let Some(p) = std::env::var_os("ND104_GAME_HUD") {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) { let _ = writeln!(f, "{}|{}|{}", h.big, h.hl, h.marker); }
    }
}

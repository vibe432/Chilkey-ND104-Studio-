//! custom-fx: your own lighting effects on the keyboard chip, for the keys and the underglow (light bar + bottom strips).
//!
//! The keyboard side is a small effect player (src/patches/custom-fx.S, 644 bytes) added after the screen-keys-knob
//! firmware; every effect is data appended after it (palette, brightness curve, where each LED sits in the pattern,
//! speeds). They come after the official effects: keys 51, 52, ... and underglow 44, 45, ..., so Fn + ], VIA and the
//! screen step through them like the stock ones, and the keyboard's own brightness / speed / colour settings apply.
//!
//! This module: the design model (what Studio edits), compiling a design to player data, the exact reference renderer
//! (same integer maths as the player: Studio's preview == the keyboard), and building the firmware image.
use crate::nd104::LED_POS;
use crate::patch::{fix_dfu_crc, has_dfu_suffix, IMAGE_BASE};
use serde::{Deserialize, Serialize};

/// The player, linked at CODE_AT (right after screen-keys-knob's code).
pub const CODE: &[u8] = include_bytes!("patches/custom-fx.bin");
pub const CODE_AT: u32 = 0x53db4; // after screen-keys-knob-bt (was 0x53ccc after screen-keys-knob)
const KEYS_ENTRY: u32 = CODE_AT; // cfx_keys
const FLUSH_ENTRY: u32 = CODE_AT + 0x80; // cfx_flush
pub const DATA_AT: u32 = CODE_AT + CODE.len() as u32; // cfx_data
const MAGIC: &[u8; 4] = b"CFX1";
/// The official firmware's last key effect / last underglow effect; ours follow.
pub const KEYS_FIRST: u8 = 51;
pub const BAR_FIRST: u8 = 44;
pub const MAX_EACH: usize = 40;
/// Program space ends where the saved settings start.
pub const FLASH_END: u32 = 0x70000;
/// LEDs: keys 0-114, underglow 115-129 (115-119 light bar, 120-124 left strip back->front, 125-129 right strip).
pub const N_KEYS: usize = 115;
pub const N_BAR: usize = 15;

/// One effect as the player reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct FxData {
    pub cspeed: i16,
    pub bspeed: i16,
    pub hue_follow: bool,
    pub palette: Vec<[u8; 3]>, // 256
    pub curve: Vec<u8>,        // 256
    pub cplace: Vec<u8>,       // n LEDs
    pub bplace: Vec<u8>,
}

impl FxData {
    fn bytes(&self) -> Vec<u8> {
        let n = self.cplace.len();
        let mut b = Vec::with_capacity(1032 + 2 * n + 4);
        b.extend_from_slice(&self.cspeed.to_le_bytes());
        b.extend_from_slice(&self.bspeed.to_le_bytes());
        b.push(self.hue_follow as u8);
        b.push(n as u8);
        b.extend_from_slice(&[0, 0]);
        for c in &self.palette { b.extend_from_slice(c); }
        b.extend_from_slice(&self.curve);
        b.extend_from_slice(&self.cplace);
        b.extend_from_slice(&self.bplace);
        while b.len() % 4 != 0 { b.push(0); }
        b
    }
}

/// The player's time base: ms -> T (speed setting 128 ~ real time).
fn tbase(ms: u32, speed: u8) -> u32 {
    let f = ((speed as u64 + 32) * 205) >> 7;
    ((ms as u64 * f) >> 8) as u32
}

/// Colours exactly as the player hands them to the official set_color (before its USB /3 or battery /8 dimming).
/// `v` = the keyboard's brightness setting, `speed` its speed setting, `hue` its colour setting.
pub fn render(fx: &FxData, ms: u32, v: u8, speed: u8, hue: u8) -> Vec<[u8; 3]> {
    let t = tbase(ms, speed) as i32;
    let mut coff = (fx.cspeed as i32).wrapping_mul(t) >> 8;
    let boff = (fx.bspeed as i32).wrapping_mul(t) >> 8;
    if fx.hue_follow { coff = coff.wrapping_add(hue as i32); }
    (0..fx.cplace.len()).map(|j| {
        let ci = ((fx.cplace[j] as i32).wrapping_add(coff) & 255) as usize;
        let bi = ((fx.bplace[j] as i32).wrapping_add(boff) & 255) as usize;
        let m = fx.curve[bi] as u32 * v as u32;
        let c = fx.palette[ci];
        [((c[0] as u32 * m) >> 16) as u8, ((c[1] as u32 * m) >> 16) as u8, ((c[2] as u32 * m) >> 16) as u8]
    }).collect()
}

/// What the official set_color does with a colour on USB power (what the LEDs get).
pub fn on_usb(c: [u8; 3]) -> [u8; 3] { [c[0] / 3, c[1] / 3, c[2] / 3] }

fn rel(from: u32, to: u32) -> i32 { to.wrapping_sub(from) as i32 }

/// `auipc ra, hi; jalr ra, lo(ra)` at `pc` calling `to`.
fn call_pair(pc: u32, to: u32) -> [u8; 8] {
    let off = rel(pc, to);
    let hi = (off.wrapping_add(0x800)) >> 12;
    let lo = off.wrapping_sub(hi << 12);
    let auipc = ((hi as u32) << 12) | (1 << 7) | 0x17;
    let jalr = (((lo as u32) & 0xfff) << 20) | (1 << 15) | (1 << 7) | 0x67;
    let mut b = [0u8; 8];
    b[..4].copy_from_slice(&auipc.to_le_bytes());
    b[4..].copy_from_slice(&jalr.to_le_bytes());
    b
}

/// `jal ra, to` at `pc`.
fn jal(pc: u32, to: u32) -> [u8; 4] {
    let o = rel(pc, to) as u32;
    let w = (((o >> 20) & 1) << 31) | (((o >> 1) & 0x3ff) << 21) | (((o >> 11) & 1) << 20) | (((o >> 12) & 0xff) << 12) | (1 << 7) | 0x6f;
    w.to_le_bytes()
}

/// `li rd, imm` (addi rd, x0, imm) with a new immediate, keeping the register.
fn li_with(old: [u8; 4], imm: u32) -> [u8; 4] {
    let w = u32::from_le_bytes(old);
    ((w & 0xfffff) | (imm << 20)).to_le_bytes()
}

/// Where the player hooks in and the limits it raises: (flash address, original bytes).
const HOOK_KEYS: (u32, [u8; 8]) = (0x91e4, [0x97, 0xc0, 0x00, 0xe0, 0xe7, 0x80, 0x80, 0xf4]); // RAM copy 0x2000E7F8: call 0x1A740
const HOOK_KEYS_RAM: u32 = 0x2000e7f8;
const HOOK_FLUSH: (u32, [u8; 4]) = (0x1c14e, [0xef, 0xe0, 0xcf, 0xf3]); // jal 0x1A88A
const KEY_LIMITS: [(u32, [u8; 4]); 3] = [(0x1c28e, [0x13, 0x07, 0x20, 0x03]), (0x1c32a, [0x93, 0x07, 0x20, 0x03]), (0x1c34c, [0x13, 0x05, 0x20, 0x03])];
const BAR_LIMITS: [(u32, [u8; 4]); 4] = [(0x19866, [0x93, 0x05, 0xb0, 0x02]), (0x19904, [0x93, 0x07, 0xb0, 0x02]), (0x19928, [0x13, 0x05, 0xb0, 0x02]), (0x18b90, [0x13, 0x06, 0xb0, 0x02])];

/// The data block the player reads (at DATA_AT).
pub fn data_block(keys: &[FxData], bar: &[FxData]) -> Vec<u8> {
    let n = keys.len() + bar.len();
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    out.push(keys.len() as u8);
    out.push(bar.len() as u8);
    out.extend_from_slice(&[0, 0]);
    let table = out.len();
    out.resize(table + 4 * n, 0);
    for (k, fx) in keys.iter().chain(bar.iter()).enumerate() {
        let off = out.len() as u32;
        out[table + 4 * k..table + 4 * k + 4].copy_from_slice(&off.to_le_bytes());
        out.extend_from_slice(&fx.bytes());
    }
    out
}

/// Bytes the effects take on the keyboard chip (player + data).
pub fn space(keys: &[FxData], bar: &[FxData]) -> usize { CODE.len() + data_block(keys, bar).len() }

/// Build a keyboard firmware: `base` must be the screen-keys-knob firmware (Studio's screen-link file) or an earlier
/// custom-fx build of it (its effects are replaced). Every original byte is checked before it's changed.
pub fn build(base: &[u8], keys: &[FxData], bar: &[FxData]) -> Result<Vec<u8>, String> {
    if keys.len() > MAX_EACH || bar.len() > MAX_EACH { return Err(format!("at most {MAX_EACH} key effects and {MAX_EACH} underglow effects")); }
    for fx in keys { if fx.cplace.len() != N_KEYS || fx.bplace.len() != N_KEYS { return Err("a key effect needs 115 LEDs".into()); } }
    for fx in bar { if fx.cplace.len() != N_BAR || fx.bplace.len() != N_BAR { return Err("an underglow effect needs 15 LEDs".into()); } }
    for fx in keys.iter().chain(bar) { if fx.palette.len() != 256 || fx.curve.len() != 256 { return Err("palette / curve must have 256 entries".into()); } }
    if !has_dfu_suffix(base) { return Err("the base file has no DFU suffix: not a keyboard firmware".into()); }
    let body_end = base.len() - 16;
    let code_o = (CODE_AT - IMAGE_BASE) as usize;
    // start from the screen-keys-knob file: drop an earlier player + effects
    let mut out = base[..body_end.min(code_o)].to_vec();
    if out.len() != code_o { return Err(format!("the base firmware ends at {:#x}, not {CODE_AT:#x}: it isn't the screen-link (screen-keys-knob) firmware", IMAGE_BASE + out.len() as u32)); }
    let suffix = base[body_end..].to_vec();
    let mut put = |addr: u32, old: &[u8], new: &[u8]| -> Result<(), String> {
        let o = (addr - IMAGE_BASE) as usize;
        let cur = out.get(o..o + old.len()).ok_or(format!("{addr:#x} outside the image"))?.to_vec();
        // already ours (a rebuild), or the exact original; for the limits any `li` to the same register is ours
        let same_li = old.len() == 4 && (u32::from_le_bytes(cur[..4].try_into().unwrap()) & 0xfffff) == (u32::from_le_bytes(old.try_into().unwrap()) & 0xfffff);
        if cur != old && cur != new && !same_li {
            return Err(format!("at {addr:#x} expected {}, found {}: not the firmware this was made for", crate::usb::hex(old), crate::usb::hex(&cur)));
        }
        out[o..o + new.len()].copy_from_slice(new);
        Ok(())
    };
    put(HOOK_KEYS.0, &HOOK_KEYS.1, &call_pair(HOOK_KEYS_RAM, KEYS_ENTRY))?;
    put(HOOK_FLUSH.0, &HOOK_FLUSH.1, &jal(HOOK_FLUSH.0, FLUSH_ENTRY))?;
    for (a, old) in KEY_LIMITS { put(a, &old, &li_with(old, KEYS_FIRST as u32 - 1 + keys.len() as u32))?; }
    for (a, old) in BAR_LIMITS { put(a, &old, &li_with(old, BAR_FIRST as u32 - 1 + bar.len() as u32))?; }
    out.extend_from_slice(CODE);
    if out.len() != (DATA_AT - IMAGE_BASE) as usize { return Err("internal: player size mismatch".into()); }
    out.extend_from_slice(&data_block(keys, bar));
    if IMAGE_BASE + out.len() as u32 > FLASH_END { return Err(format!("too big: the effects need {} KB more than the keyboard chip has", (IMAGE_BASE as usize + out.len() - FLASH_END as usize).div_ceil(1024))); }
    out.extend_from_slice(&suffix);
    fix_dfu_crc(&mut out);
    Ok(out)
}

/// How many custom (key, underglow) effects a firmware file carries; None = no custom-fx in it.
pub fn count(img: &[u8]) -> Option<(usize, usize)> {
    let o = (DATA_AT - IMAGE_BASE) as usize;
    let c = (CODE_AT - IMAGE_BASE) as usize;
    if img.get(c..c + CODE.len())? != CODE || img.get(o..o + 4)? != MAGIC { return None; }
    Some((img[o + 4] as usize, img[o + 5] as usize))
}

// ---------------------------------------------------------------------------------------------------------------------
// Designs: what Studio edits. Compiled to FxData with the real LED positions.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Target { Keys, Underglow }

/// Where the colours go.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pattern { Wave, Swirl, Ripple, Spiral, Rain, Confetti, Whole, Paint }

impl Pattern {
    pub const ALL: [Pattern; 8] = [Pattern::Wave, Pattern::Swirl, Pattern::Ripple, Pattern::Spiral, Pattern::Rain, Pattern::Confetti, Pattern::Whole, Pattern::Paint];
    pub fn name(self) -> &'static str {
        match self { Pattern::Wave => "Wave", Pattern::Swirl => "Swirl", Pattern::Ripple => "Ripple", Pattern::Spiral => "Spiral",
                     Pattern::Rain => "Rain", Pattern::Confetti => "Confetti", Pattern::Whole => "All together", Pattern::Paint => "Paint keys" }
    }
    pub fn help(self) -> &'static str {
        match self {
            Pattern::Wave => "Colour bands across the board, in any direction",
            Pattern::Swirl => "Colours turn around the middle like a clock hand",
            Pattern::Ripple => "Rings spreading out from (or into) the middle",
            Pattern::Spiral => "A swirl that also spreads out: a galaxy",
            Pattern::Rain => "Columns falling at their own pace",
            Pattern::Confetti => "Every key its own spot in the colours",
            Pattern::Whole => "Every light the same colour, changing together",
            Pattern::Paint => "Pick a colour for each key yourself",
        }
    }
}

/// What the brightness does on top of the colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Light { Steady, Breathe, Heartbeat, Twinkle, Bands, Comet, Pulse }

impl Light {
    pub const ALL: [Light; 7] = [Light::Steady, Light::Breathe, Light::Heartbeat, Light::Twinkle, Light::Bands, Light::Comet, Light::Pulse];
    pub fn name(self) -> &'static str {
        match self { Light::Steady => "Steady", Light::Breathe => "Breathe", Light::Heartbeat => "Heartbeat", Light::Twinkle => "Twinkle",
                     Light::Bands => "Bright bands", Light::Comet => "Comet trail", Light::Pulse => "Pulse rings" }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Design {
    pub name: String,
    pub target: Target,
    pub pattern: Pattern,
    /// 1-8 colours.
    pub colors: Vec<[u8; 3]>,
    /// Hard stripes instead of smooth blends.
    pub stripes: bool,
    /// Wave direction in degrees (0 = left to right, 90 = bottom to top).
    pub angle: i32,
    /// How many times the colours repeat across the board (1-6).
    pub repeat: u8,
    /// Colour motion -100..100 (negative = the other way).
    pub speed: i32,
    pub light: Light,
    /// Brightness motion 0..100.
    pub light_speed: i32,
    /// Darkest point of the brightness effect, 0..100 %.
    pub floor: i32,
    /// The keyboard's colour setting turns the colours.
    pub hue_follow: bool,
    /// Paint: a colour per LED (keys 0-114 or underglow 0-14).
    pub paint: Vec<[u8; 3]>,
}

impl Default for Design {
    fn default() -> Self {
        Design { name: "My effect".into(), target: Target::Keys, pattern: Pattern::Wave, colors: vec![[140, 40, 255], [255, 120, 20]], stripes: false,
                 angle: 0, repeat: 1, speed: 30, light: Light::Steady, light_speed: 30, floor: 20, hue_follow: false, paint: vec![] }
    }
}

/// LED positions in the keys' coordinate space (x 0..226, y 12..76), underglow placed where it sits on the case.
pub fn positions(t: Target) -> Vec<(f32, f32)> {
    match t {
        Target::Keys => LED_POS.iter().map(|&(x, y)| (x as f32, y as f32)).collect(),
        Target::Underglow => {
            let mut v: Vec<(f32, f32)> = (0..5).map(|k| (192.0 + 6.0 * k as f32, 44.0)).collect(); // light bar under Del/End/PgDn
            v.extend((0..5).map(|k| (-8.0, 10.0 + 16.0 * k as f32)));                              // left strip, back -> front
            v.extend((0..5).map(|k| (234.0, 10.0 + 16.0 * k as f32)));                             // right strip
            v
        }
    }
}

fn hash(i: u32, salt: u32) -> u32 {
    let mut x = i.wrapping_mul(0x9E37_79B9) ^ salt.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 15; x = x.wrapping_mul(0x2C1B_3C6D); x ^= x >> 12; x = x.wrapping_mul(0x297A_2D39); x ^= x >> 15;
    x
}

fn lerp(a: [u8; 3], b: [u8; 3], f: f32) -> [u8; 3] {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * f).round().clamp(0.0, 255.0) as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

/// Speed -100..100 -> player steps (palette steps per 256 ms).
fn motion(s: i32) -> i16 {
    let f = (s.clamp(-100, 100) as f32 / 100.0).abs().powf(1.6);
    let v = (f * 12000.0).round() as i32;
    (if s < 0 { -v } else { v }) as i16
}

impl Design {
    pub fn leds(&self) -> usize { if self.target == Target::Keys { N_KEYS } else { N_BAR } }

    pub fn compile(&self) -> FxData {
        let n = self.leds();
        let pos = positions(self.target);
        let mut colors = if self.colors.is_empty() { vec![[255, 255, 255]] } else { self.colors.clone() };
        colors.truncate(8);
        let (minx, maxx) = pos.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.0), a.1.max(p.0)));
        let (miny, maxy) = pos.iter().fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.1), a.1.max(p.1)));
        let (cx, cy) = ((minx + maxx) / 2.0, (miny + maxy) / 2.0);
        let maxd = pos.iter().map(|p| ((p.0 - cx).powi(2) + (p.1 - cy).powi(2)).sqrt()).fold(1.0f32, f32::max);
        let rep = self.repeat.clamp(1, 6) as f32;
        let a = (self.angle as f32).to_radians();
        let (ca, sa) = (a.cos(), -a.sin()); // screen y grows downwards: 90 degrees = upwards
        let proj: Vec<f32> = pos.iter().map(|p| p.0 * ca + p.1 * sa).collect();
        let (pmin, pmax) = proj.iter().fold((f32::MAX, f32::MIN), |a, &p| (a.0.min(p), a.1.max(p)));
        // 0..1 place of each LED in the pattern
        let place: Vec<f32> = (0..n).map(|i| {
            let (x, y) = pos[i];
            let ang = ((y - cy).atan2(x - cx) / std::f32::consts::TAU + 1.0) % 1.0;
            let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() / maxd;
            match self.pattern {
                Pattern::Wave => (proj[i] - pmin) / (pmax - pmin).max(1.0) * 0.999,
                Pattern::Swirl => ang,
                Pattern::Ripple => d * 0.999,
                Pattern::Spiral => (ang + d * 0.75) % 1.0,
                Pattern::Rain => ((y - miny) / (maxy - miny).max(1.0) * 0.6 + (hash((x / 9.0) as u32, 7) % 1000) as f32 / 1000.0) % 1.0,
                Pattern::Confetti => (hash(i as u32, 3) % 1000) as f32 / 1000.0,
                Pattern::Whole | Pattern::Paint => 0.0,
            }
        }).collect();
        let mut palette = vec![[0u8; 3]; 256];
        let mut cplace = vec![0u8; n];
        if self.pattern == Pattern::Paint {
            // a palette entry per distinct painted colour; places point at them, no colour motion
            let mut uniq: Vec<[u8; 3]> = vec![];
            for i in 0..n {
                let c = self.paint.get(i).copied().unwrap_or(colors[0]);
                let k = uniq.iter().position(|u| *u == c).unwrap_or_else(|| { uniq.push(c); uniq.len() - 1 });
                cplace[i] = k.min(255) as u8;
            }
            for (k, p) in palette.iter_mut().enumerate() { *p = uniq[k.min(uniq.len() - 1)]; }
        } else {
            let m = colors.len();
            for (k, p) in palette.iter_mut().enumerate() {
                let f = k as f32 / 256.0 * m as f32;
                let s = (f.floor() as usize) % m;
                *p = if self.stripes || m == 1 { colors[s] } else { lerp(colors[s], colors[(s + 1) % m], f.fract()) };
            }
            for i in 0..n { cplace[i] = ((place[i] * rep * 256.0) as i32 & 255) as u8; }
        }
        // brightness
        let floor = (self.floor.clamp(0, 100) as f32 / 100.0 * 255.0) as u8;
        let wave = |k: usize| 0.5 - 0.5 * (k as f32 / 256.0 * std::f32::consts::TAU).cos(); // 0 at k=0, 1 at k=128
        let curve_f: Box<dyn Fn(usize) -> f32> = match self.light {
            Light::Steady => Box::new(|_| 1.0),
            Light::Breathe | Light::Bands => Box::new(move |k| wave(k)),
            Light::Heartbeat => Box::new(|k| { let b = |c: f32, w: f32| (-(((k as f32) - c) / w).powi(2)).exp(); (b(30.0, 10.0) + 0.75 * b(75.0, 12.0)).min(1.0) }),
            Light::Twinkle => Box::new(|k| if k < 40 { (1.0 - (k as f32 - 20.0).abs() / 20.0).powf(1.5) } else { 0.0 }),
            Light::Comet => Box::new(|k| (1.0 - k as f32 / 256.0).powf(4.0)),
            Light::Pulse => Box::new(|k| (wave(k)).powf(6.0)),
        };
        let curve: Vec<u8> = (0..256).map(|k| { let f = curve_f(k); (floor as f32 + (255.0 - floor as f32) * f).round().clamp(0.0, 255.0) as u8 }).collect();
        let bplace: Vec<u8> = (0..n).map(|i| match self.light {
            Light::Steady | Light::Breathe | Light::Heartbeat => 0,
            Light::Twinkle => (hash(i as u32, 11) & 255) as u8,
            Light::Bands | Light::Comet => ((place[i] * rep * 256.0) as i32 & 255) as u8,
            Light::Pulse => { let (x, y) = pos[i]; ((((x - cx).powi(2) + (y - cy).powi(2)).sqrt() / maxd * 255.0) as i32 & 255) as u8 }
        }).collect();
        let ls = self.light_speed.clamp(0, 100);
        let bspeed = match self.light {
            Light::Steady => 0,
            // the brightness runs the opposite way to the places so bands / comets / rings travel outwards and forwards
            Light::Bands | Light::Comet | Light::Pulse => -(motion(ls).max(1)),
            _ => motion(ls).max(1),
        };
        FxData { cspeed: if self.pattern == Pattern::Paint { 0 } else { -motion(self.speed) }, bspeed, hue_follow: self.hue_follow, palette, curve, cplace, bplace }
    }
}

/// Ready-made designs to start from.
pub fn presets() -> Vec<Design> {
    let d = Design::default();
    let mk = |name: &str, target: Target, pattern: Pattern, colors: &[[u8; 3]], f: &dyn Fn(&mut Design)| {
        let mut x = Design { name: name.into(), target, pattern, colors: colors.to_vec(), ..d.clone() };
        f(&mut x);
        x
    };
    use Pattern::*;
    use Target::*;
    vec![
        mk("Sunset wave", Keys, Wave, &[[150, 40, 255], [255, 110, 10]], &|_| {}),
        mk("Ice swirl", Keys, Swirl, &[[20, 80, 255], [235, 245, 255]], &|x| { x.speed = 25; x.repeat = 2; }),
        mk("Fire", Keys, Wave, &[[255, 0, 0], [255, 70, 0], [255, 160, 0], [255, 40, 0]], &|x| { x.angle = 90; x.speed = 45; x.light = Light::Twinkle; x.light_speed = 60; x.floor = 55; }),
        mk("Ocean", Keys, Wave, &[[0, 20, 140], [0, 140, 170], [0, 220, 255]], &|x| { x.angle = 20; x.speed = 20; x.light = Light::Bands; x.light_speed = 25; x.floor = 35; }),
        mk("Aurora", Keys, Wave, &[[0, 255, 120], [0, 180, 200], [150, 0, 255]], &|x| { x.speed = 12; x.light = Light::Breathe; x.light_speed = 15; x.floor = 45; }),
        mk("Candy stripes", Keys, Wave, &[[255, 80, 180], [120, 255, 200], [190, 130, 255]], &|x| { x.angle = 45; x.stripes = true; x.repeat = 3; x.speed = 20; }),
        mk("Police", Keys, Wave, &[[255, 0, 0], [0, 0, 255]], &|x| { x.stripes = true; x.speed = 70; }),
        mk("Matrix", Keys, Rain, &[[0, 255, 60]], &|x| { x.light = Light::Comet; x.light_speed = 45; x.floor = 0; }),
        mk("Galaxy", Keys, Spiral, &[[60, 0, 160], [20, 60, 255], [255, 60, 200]], &|x| { x.speed = 18; x.light = Light::Twinkle; x.light_speed = 40; x.floor = 50; }),
        mk("Heartbeat", Keys, Whole, &[[255, 0, 40]], &|x| { x.light = Light::Heartbeat; x.light_speed = 25; x.floor = 5; }),
        mk("Rainbow ripple", Keys, Ripple, &[[255, 0, 0], [255, 255, 0], [0, 255, 0], [0, 255, 255], [0, 0, 255], [255, 0, 255]], &|x| { x.speed = -35; }),
        mk("Starfield", Keys, Confetti, &[[255, 255, 255], [160, 200, 255]], &|x| { x.light = Light::Twinkle; x.light_speed = 35; x.floor = 0; x.speed = 0; }),
        mk("Underglow: sunset", Underglow, Wave, &[[150, 40, 255], [255, 110, 10]], &|_| {}),
        mk("Underglow: ice swirl", Underglow, Swirl, &[[20, 80, 255], [235, 245, 255]], &|x| { x.speed = 25; }),
        mk("Underglow: breathing aurora", Underglow, Whole, &[[0, 255, 120], [0, 180, 200], [150, 0, 255]], &|x| { x.speed = 10; x.light = Light::Breathe; x.light_speed = 20; x.floor = 10; }),
        mk("Underglow: police", Underglow, Wave, &[[255, 0, 0], [0, 0, 255]], &|x| { x.stripes = true; x.speed = 80; }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn encodings() {
        // the original call at 0x2000E7F8 to 0x1A740 re-encodes to the original bytes
        assert_eq!(call_pair(HOOK_KEYS_RAM, 0x1a740), HOOK_KEYS.1);
        assert_eq!(jal(HOOK_FLUSH.0, 0x1a88a), HOOK_FLUSH.1);
        assert_eq!(li_with([0x13, 0x07, 0x20, 0x03], 50), [0x13, 0x07, 0x20, 0x03]);
    }
}

//! ND104 board wiring, found by probing the stock V3.0.14 firmware in the emulator.
//! Matrix: 8 rows (inputs with pull-ups) x 16 columns (driven low one at a time).
//! Rotary encoder: PB12 / PB13 (quadrature, active low), one detent = half a cycle.

use crate::session::{parse_pin, Session};

pub const ROW_PINS: [&str; 8] = ["PA4", "PA5", "PA6", "PA0", "PA1", "PA2", "PA3", "PB8"];
pub const COL_PINS: [&str; 16] =
    ["PA12", "PB7", "PB16", "PB17", "PB6", "PB5", "PB4", "PB3", "PB2", "PB18", "PB19", "PB20", "PB21", "PB22", "PB0", "PB1"];
pub const ENC_A: &str = "PB12";
pub const ENC_B: &str = "PB13";
pub const USB_VBUS: &str = "PA15";

pub fn key_pins(row: usize, col: usize) -> (u8, u8) {
    (parse_pin(COL_PINS[col]).unwrap(), parse_pin(ROW_PINS[row]).unwrap())
}

/// Stock layer-0 keycodes (QMK 16-bit) per matrix position, read from V3.0.14 over VIA.
pub const LAYER0: [[u16; 16]; 8] = [
    [0x0029, 0x003a, 0x003b, 0x003c, 0x003d, 0x003e, 0x003f, 0x0040, 0x0041, 0x0042, 0x0043, 0x0044, 0x0045, 0x0046, 0x0047, 0x0048],
    [0x0035, 0x001e, 0x001f, 0x0020, 0x0021, 0x0022, 0x0023, 0x0024, 0x0025, 0x0026, 0x0027, 0x002d, 0x0049, 0x004a, 0x0054, 0x0055],
    [0x002b, 0x0014, 0x001a, 0x0008, 0x0015, 0x0017, 0x001c, 0x0018, 0x000c, 0x0012, 0x0013, 0x002f, 0x004c, 0x004d, 0x0060, 0x0061],
    [0x0039, 0x0004, 0x0016, 0x0007, 0x0009, 0x000a, 0x000b, 0x000d, 0x000e, 0x000f, 0x0033, 0x0034, 0x0028, 0x005c, 0x005d, 0x005e],
    [0x00e1, 0x001d, 0x001b, 0x0006, 0x0019, 0x0005, 0x0011, 0x0010, 0x0036, 0x0037, 0x0038, 0x00e5, 0x0052, 0x0059, 0x005a, 0x005b],
    [0x00e0, 0x00e3, 0x00e2, 0x002c, 0x002c, 0x002c, 0x002c, 0x0000, 0x00e6, 0x0065, 0x5221, 0x00e4, 0x0051, 0x004f, 0x0062, 0x0063],
    [0x0064, 0x0000, 0x0000, 0x0000, 0x004b, 0x0053, 0x004e, 0x005f, 0x002e, 0x00a8, 0x0030, 0x0031, 0x0050, 0x0056, 0x0057, 0x0058],
    [0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x00e5, 0x7e35, 0x002a, 0x002a, 0x00b2, 0x00aa, 0x00a9, 0x00a8]
];

/// Stock Fn layer (layer 1) and Fn+Right-Shift layer (layer 2).
pub const LAYER1: [[u16; 16]; 8] = [
    [0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001],
    [0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001],
    [0x0001, 0x7e04, 0x7e05, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x7823, 0x7825, 0x7e0e, 0x0001, 0x0001, 0x0001],
    [0x7e07, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x7824, 0x7826, 0x7e17, 0x0001, 0x0001, 0x0001],
    [0x0001, 0x7e09, 0x7e0a, 0x7e0b, 0x7e0d, 0x0001, 0x7013, 0x7e14, 0x0001, 0x0001, 0x7e06, 0x5222, 0x7827, 0x0001, 0x0001, 0x0001],
    [0x0001, 0x7e0c, 0x0001, 0x7e08, 0x7e08, 0x7e08, 0x7e08, 0x0000, 0x0001, 0x0001, 0x0001, 0x0001, 0x7828, 0x7829, 0x0001, 0x0001],
    [0x0001, 0x0000, 0x0000, 0x0000, 0x7e0f, 0x0001, 0x7e10, 0x0001, 0x0001, 0x7e0e, 0x7821, 0x7820, 0x782a, 0x0001, 0x0001, 0x0001],
    [0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x5222, 0x7e22, 0x0000, 0x0000, 0x7e21, 0x0001, 0x0001, 0x0001]
];
pub const LAYER2: [[u16; 16]; 8] = [
    [0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001],
    [0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001],
    [0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x7823, 0x7825, 0x7e18, 0x0001, 0x0001, 0x0001],
    [0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x7e15, 0x0001, 0x0001, 0x7e23, 0x7824, 0x7826, 0x7e16, 0x0001, 0x0001, 0x0001],
    [0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x5222, 0x7827, 0x0001, 0x0001, 0x0001],
    [0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0000, 0x0001, 0x0001, 0x0001, 0x0001, 0x7828, 0x7829, 0x0001, 0x0001],
    [0x0001, 0x0000, 0x0000, 0x0000, 0x7e0f, 0x0001, 0x7e10, 0x0001, 0x0001, 0x7e18, 0x7821, 0x7820, 0x782a, 0x0001, 0x0001, 0x0001],
    [0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x5222, 0x7e22, 0x0000, 0x0000, 0x0001, 0x0001, 0x0001, 0x0001]
];

/// Firmware state read from RAM (stock V3.0.14 layout).
#[derive(Debug, Clone, PartialEq)]
pub struct KbState {
    pub mode: &'static str,
    pub bt_slot: u8,
    pub mac: bool,
    pub nkro: bool,
    pub win_lock: bool,
}

pub fn kb_state(ram: &[u8]) -> KbState {
    let m = ram[0x1110];
    let f = ram[0x1114];
    KbState {
        mode: match m { 3 => "Bluetooth", 4 => "2.4G", 2 => "USB", _ => "USB (default)" },
        bt_slot: ram[0x1111],
        mac: f & 0x0c != 0,
        nkro: f & 0x80 != 0,
        win_lock: f & 0x10 != 0,
    }
}

/// Default (layer 0) legend for each matrix position.
pub fn legend(row: usize, col: usize) -> String {
    crate::keycodes::name(LAYER0[row][col])
}

/// Find a matrix position by legend (case-insensitive).
pub fn find_key(name: &str) -> Option<(usize, usize)> {
    let name = match name.to_ascii_lowercase().as_str() {
        "fn" => "MO(1)",
        "knob" | "knobpress" => return Some((6, 9)),
        _ => name,
    };
    for r in 0..8 {
        for c in 0..16 {
            if LAYER0[r][c] != 0 && legend(r, c).eq_ignore_ascii_case(name) {
                return Some((r, c));
            }
        }
    }
    None
}

impl Session {
    pub fn key(&mut self, row: usize, col: usize, down: bool) {
        let (a, b) = key_pins(row, col);
        self.m.board.set_switch(a, b, down);
    }

    pub fn tap(&mut self, row: usize, col: usize, hold_ms: f64) {
        self.key(row, col, true);
        self.run_ms(hold_ms);
        self.key(row, col, false);
        self.run_ms(hold_ms);
    }

    /// Turn the knob by `detents` (positive = clockwise). One detent = half a quadrature cycle.
    pub fn knob(&mut self, detents: i32, step_ms: f64) {
        let a = parse_pin(ENC_A).unwrap();
        let b = parse_pin(ENC_B).unwrap();
        // Gray sequence (A,B) for clockwise rotation; counter-clockwise walks it backwards
        const G: [(bool, bool); 4] = [(true, true), (false, true), (false, false), (true, false)];
        for _ in 0..detents.unsigned_abs() * 2 {
            self.knob_phase = if detents > 0 { (self.knob_phase + 1) % 4 } else { (self.knob_phase + 3) % 4 };
            let (la, lb) = G[self.knob_phase];
            self.m.board.drive_pin((a / 32) as u32, (a % 32) as u32, la);
            self.m.board.drive_pin((b / 32) as u32, (b % 32) as u32, lb);
            self.run_ms(step_ms);
        }
    }

    /// The knob's push switch is matrix r6c9 (official VIA layout: option 5,1 with encoder e0).
    pub fn knob_press(&mut self, down: bool) {
        self.key(6, 9, down);
    }
}

/// LED index for each matrix position (0xFF = none), from the firmware's g_led_config (0x4D558).
pub const LED_INDEX: [[u8; 16]; 8] = [
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 14, 15, 16],
    [21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 36, 37, 40, 41],
    [43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 57, 58, 61, 62],
    [64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79],
    [80, 82, 83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 94, 95, 96, 98],
    [99, 100, 101, 102, 103, 104, 105, 255, 106, 107, 108, 109, 111, 112, 113, 114],
    [81, 255, 255, 255, 38, 39, 59, 60, 33, 255, 55, 56, 110, 42, 63, 97],
    [255, 255, 255, 255, 255, 255, 255, 255, 93, 13, 34, 35, 17, 18, 19, 20],
];

/// Physical (x, y) of each key LED in QMK units (x 0..224), from g_led_config.point.
pub const LED_POS: [(u8, u8); 115] = [
    (0, 12), (13, 12), (23, 12), (34, 12), (44, 12), (57, 12), (68, 12), (79, 12), (89, 12), (105, 12),
    (115, 12), (126, 12), (137, 12), (147, 12), (160, 12), (171, 12), (181, 12), (195, 12), (205, 12), (216, 12),
    (226, 12), (0, 25), (10, 25), (21, 25), (31, 25), (42, 25), (52, 25), (63, 25), (73, 25), (84, 25),
    (94, 25), (105, 25), (115, 25), (126, 25), (137, 25), (147, 25), (160, 25), (171, 25), (181, 25), (195, 25),
    (205, 25), (216, 25), (226, 25), (5, 38), (15, 38), (26, 38), (36, 38), (47, 38), (57, 38), (68, 38),
    (79, 38), (89, 38), (100, 38), (110, 38), (121, 38), (131, 38), (142, 38), (160, 38), (171, 38), (181, 38),
    (195, 38), (205, 38), (216, 38), (226, 38), (7, 51), (18, 51), (28, 51), (39, 51), (50, 51), (60, 51),
    (71, 51), (81, 51), (92, 51), (102, 51), (113, 51), (123, 51), (144, 51), (195, 51), (205, 51), (216, 51),
    (5, 64), (15, 64), (26, 64), (36, 64), (47, 64), (57, 64), (68, 64), (79, 64), (89, 64), (100, 64),
    (110, 64), (121, 64), (131, 64), (142, 64), (171, 64), (195, 64), (205, 64), (216, 64), (226, 64), (2, 76),
    (13, 76), (26, 76), (50, 76), (68, 76), (79, 76), (86, 76), (108, 76), (121, 76), (134, 76), (144, 76),
    (160, 76), (171, 76), (181, 76), (195, 76), (205, 76),
];

/// LEDs after the key LEDs: 115..119 light bar, 120..129 edge glow (per MrUrdam's notes).
pub const LIGHT_BAR: std::ops::Range<usize> = 115..120;
pub const EDGE_GLOW: std::ops::Range<usize> = 120..130;

/// Battery % -> ADC reading, measured from the stock firmware with `kbadc` (on battery).
const BATT_TABLE: [(u8, u16); 17] = [(0, 3480), (4, 3560), (6, 3595), (9, 3630), (13, 3665), (17, 3700), (23, 3735), (31, 3770), (45, 3805), (53, 3840), (59, 3875), (65, 3910), (80, 3945), (92, 3980), (98, 4015), (99, 4050), (100, 4085)];

pub fn battery_adc(pct: u8) -> u16 {
    let p = pct.min(100);
    for w in BATT_TABLE.windows(2) {
        let ((p0, a0), (p1, a1)) = (w[0], w[1]);
        if p <= p1 {
            let f = if p1 == p0 { 0.0 } else { (p - p0.min(p)) as f32 / (p1 - p0) as f32 };
            return (a0 as f32 + f * (a1 - a0) as f32) as u16;
        }
    }
    4085
}

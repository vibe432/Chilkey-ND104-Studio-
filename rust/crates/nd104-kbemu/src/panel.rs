//! ST7789-style LCD panel model fed through the screen MCU's LCD interface.
//! Keeps a 320x320 RGB565 frame memory in the panel's own address space.

pub const PW: usize = 320;
pub const PH: usize = 320;

pub struct Panel {
    pub ram: Vec<u16>,
    cmd: u8,
    params: Vec<u8>,
    xs: usize,
    xe: usize,
    ys: usize,
    ye: usize,
    x: usize,
    y: usize,
    half: Option<u8>,
    pub madctl: u8,
    pub pixels_written: u64,
    pub frames: u64,
    pub display_on: bool,
    /// Bounding box of everything written (to find the visible window offset).
    pub seen: (usize, usize, usize, usize),
    pub cmd_stats: std::collections::BTreeMap<u8, (u64, u64)>,
}

impl Default for Panel {
    fn default() -> Self {
        Panel { ram: vec![0; PW * PH], cmd: 0, params: vec![], xs: 0, xe: PW - 1, ys: 0, ye: PH - 1, x: 0, y: 0, half: None, madctl: 0, pixels_written: 0, frames: 0, display_on: false, seen: (usize::MAX, usize::MAX, 0, 0), cmd_stats: Default::default() }
    }
}

impl Panel {
    pub fn byte(&mut self, b: u8, data: bool) {
        if data { self.cmd_stats.entry(self.cmd).or_default().1 += 1; } else { self.cmd_stats.entry(b).or_default().0 += 1; }
        if !data {
            self.cmd = b;
            self.params.clear();
            self.half = None;
            match b {
                0x2c => {
                    self.x = self.xs;
                    self.y = self.ys;
                }
                0x29 => self.display_on = true,
                0x28 => self.display_on = false,
                _ => {}
            }
            return;
        }
        match self.cmd {
            0x2a | 0x2b => {
                self.params.push(b);
                if self.params.len() == 4 {
                    let s = ((self.params[0] as usize) << 8 | self.params[1] as usize).min(PW - 1);
                    let e = ((self.params[2] as usize) << 8 | self.params[3] as usize).min(PW - 1);
                    if self.cmd == 0x2a { self.xs = s; self.xe = e.max(s); } else { self.ys = s; self.ye = e.max(s); }
                }
            }
            0x36 => self.madctl = b,
            0x2c | 0x3c => match self.half.take() {
                None => self.half = Some(b),
                Some(hi) => self.pixel(((hi as u16) << 8) | b as u16),
            },
            _ => {}
        }
    }

    pub fn pixel(&mut self, c: u16) {
        if self.x < PW && self.y < PH {
            self.ram[self.y * PW + self.x] = c;
            let s = &mut self.seen;
            s.0 = s.0.min(self.x);
            s.1 = s.1.min(self.y);
            s.2 = s.2.max(self.x);
            s.3 = s.3.max(self.y);
        }
        self.pixels_written += 1;
        self.x += 1;
        if self.x > self.xe {
            self.x = self.xs;
            self.y += 1;
            if self.y > self.ye {
                self.y = self.ys;
                self.frames += 1;
            }
        }
    }

    /// The visible 320x172 picture as RGB888, using the area the firmware actually draws.
    pub fn visible_rgb(&self, w: usize, h: usize) -> Vec<u8> {
        let (x0, y0) = if self.seen.0 == usize::MAX { (0, 0) } else { (self.seen.0, self.seen.1) };
        let mut out = Vec::with_capacity(w * h * 3);
        for y in 0..h {
            for x in 0..w {
                let c = self.ram.get((y0 + y) * PW + x0 + x).copied().unwrap_or(0);
                let r = ((c >> 11) & 0x1f) as u8;
                let g = ((c >> 5) & 0x3f) as u8;
                let b = (c & 0x1f) as u8;
                out.extend_from_slice(&[(r << 3) | (r >> 2), (g << 2) | (g >> 4), (b << 3) | (b >> 2)]);
            }
        }
        out
    }
}

/// Minimal PNG writer (stored deflate blocks), RGB888.
pub fn png(w: usize, h: usize, rgb: &[u8]) -> Vec<u8> {
    fn crc32(d: &[u8]) -> u32 {
        let mut c = 0xffff_ffffu32;
        for &b in d {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    }
    let mut raw = Vec::with_capacity((w * 3 + 1) * h);
    for y in 0..h {
        raw.push(0);
        raw.extend_from_slice(&rgb[y * w * 3..(y + 1) * w * 3]);
    }
    let mut z = vec![0x78, 0x01];
    for (i, chunk) in raw.chunks(65535).enumerate() {
        let last = (i + 1) * 65535 >= raw.len();
        z.push(last as u8);
        z.extend_from_slice(&(chunk.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(chunk.len() as u16)).to_le_bytes());
        z.extend_from_slice(chunk);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 13, 10, 26, 10];
    let mut chunk = |t: &[u8; 4], d: &[u8]| {
        out.extend_from_slice(&(d.len() as u32).to_be_bytes());
        let mut td = t.to_vec();
        td.extend_from_slice(d);
        out.extend_from_slice(&td);
        out.extend_from_slice(&crc32(&td).to_be_bytes());
    };
    let mut ihdr = vec![];
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}

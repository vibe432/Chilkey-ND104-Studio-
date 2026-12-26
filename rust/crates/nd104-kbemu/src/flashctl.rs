//! CH58x flash controller (R8_FLASH_DATA 0x40001804, R8_FLASH_CTRL 0x40001806):
//! an SPI-flash-like command interface used by WCH's ISP library for DataFlash (EEPROM)
//! and code-flash programming. CTRL=5 selects, CTRL=0 deselects; writing DATA shifts a byte
//! out; reading DATA clocks the next byte in and returns it (the firmware's read routine at
//! 0x665a sends cmd + address + dummy, then uses every byte it reads: no dummy read is dropped).

#[derive(Default)]
pub struct FlashCtl {
    selected: bool,
    cmd: Vec<u8>,
    latch: u8,
    rd_addr: Option<u32>,
    write_enabled: bool,
    prog_addr: Option<u32>,
    pub cmd_log: std::collections::BTreeMap<u8, u64>,
    pub dirty: bool,
    /// Program/erase operations: (cmd, address).
    pub ops: Vec<(u8, u32)>,
    /// Last four bytes clocked in (R32_FLASH_DATA reads).
    rx32: u32,
    /// Read commands issued: (cmd, address).
    pub reads: Vec<(u8, u32)>,
}

impl FlashCtl {
    pub fn ctrl_write(&mut self, v: u8, flash: &mut [u8]) {
        let sel = v & 1 != 0;
        if self.selected && !sel {
            self.finish(flash);
        }
        if sel && !self.selected {
            self.cmd.clear();
            self.rd_addr = None;
            self.prog_addr = None;
        }
        self.selected = sel;
    }

    pub fn ctrl_read(&self) -> u8 {
        // bit7 busy never set: transfers complete instantly
        if self.selected { 0x05 } else { 0 }
    }

    /// 24-bit address from the command; bit 19 (0x80000) is set by WCH's ISP library on every
    /// access and is not part of the flash offset.
    fn addr(&self, from: usize) -> u32 {
        (((self.cmd[from] as u32) << 16) | ((self.cmd[from + 1] as u32) << 8) | self.cmd[from + 2] as u32) & 0x7ffff
    }

    fn clock_in(&mut self, b: u8) {
        self.latch = b;
        self.rx32 = (self.rx32 >> 8) | ((b as u32) << 24);
    }

    /// R32_FLASH_DATA read: the last four bytes received.
    pub fn data_read32(&self) -> u32 {
        self.rx32
    }

    /// R32_FLASH_DATA write: send four bytes, low byte first.
    pub fn data_write32(&mut self, v: u32, flash: &mut [u8]) {
        for i in 0..4 {
            self.data_write((v >> (8 * i)) as u8, flash);
        }
    }

    pub fn data_write(&mut self, v: u8, flash: &mut [u8]) {
        if !self.selected {
            return;
        }
        if let Some(a) = self.prog_addr {
            // page program: bits can only go 1 -> 0
            let i = a as usize;
            if i < flash.len() {
                flash[i] &= v;
                self.dirty = true;
            }
            self.prog_addr = Some((a & !0xff) | ((a + 1) & 0xff));
            self.clock_in(0xff);
            return;
        }
        self.cmd.push(v);
        self.clock_in(0xff);
        if self.cmd.len() == 1 {
            *self.cmd_log.entry(v).or_default() += 1;
        }
        match self.cmd[0] {
            0x03 if self.cmd.len() == 4 => { self.rd_addr = Some(self.addr(1)); self.reads.push((0x03, self.addr(1))); }
            0x0b if self.cmd.len() == 5 => { self.rd_addr = Some(self.addr(1)); self.reads.push((0x0b, self.addr(1))); }
            0x02 if self.cmd.len() == 4 && self.write_enabled => self.prog_addr = Some(self.addr(1)),
            _ => {}
        }
    }

    pub fn data_read(&mut self, flash: &[u8]) -> u8 {
        // clock the next byte in and return it
        let next = if let Some(a) = self.rd_addr {
            self.rd_addr = Some(a + 1);
            *flash.get(a as usize).unwrap_or(&0xff)
        } else {
            match self.cmd.first() {
                Some(0x05) => 0x00, // status: not busy, WEL irrelevant
                Some(0x9f) => 0x00,
                _ => 0xff,
            }
        };
        self.clock_in(next);
        next
    }

    fn finish(&mut self, flash: &mut [u8]) {
        let Some(&c) = self.cmd.first() else { return };
        let erase = |s: &mut Self, flash: &mut [u8], size: u32| {
            if s.cmd.len() >= 4 && s.write_enabled {
                let a = s.addr(1) & !(size - 1);
                let end = ((a + size) as usize).min(flash.len());
                if (a as usize) < end {
                    flash[a as usize..end].fill(0xff);
                    s.dirty = true;
                }
            }
        };
        if matches!(c, 0x02 | 0x20 | 0x52 | 0xd8 | 0x81) && self.cmd.len() >= 4 {
            let a = self.addr(1);
            self.ops.push((c, a));
        }
        match c {
            0x06 => self.write_enabled = true,
            0x04 => self.write_enabled = false,
            0x20 => erase(self, flash, 0x1000),
            0x52 => erase(self, flash, 0x8000),
            0xd8 => erase(self, flash, 0x10000),
            0x81 => erase(self, flash, 0x100),
            0x02 => {}
            _ => {}
        }
        if matches!(c, 0x02 | 0x20 | 0x52 | 0xd8 | 0x81) {
            self.write_enabled = false;
        }
        self.cmd.clear();
        self.rd_addr = None;
        self.prog_addr = None;
    }
}

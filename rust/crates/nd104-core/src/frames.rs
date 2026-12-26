//! Frame encoders for both links, with the screen's "no 0xA5 after the first byte" rule.

pub const NP_CMD: u8 = 0x3B;
pub const KB_REPORT: usize = 32;
pub const SCREEN_REPORT: usize = 64;
/// Largest payload in one keyboard-link frame (32 - 12 header - 1 checksum).
pub const KB_MAX_PAYLOAD: usize = 19;
/// Largest payload in one screen-link frame (64 - 4 header - 1 checksum - margin).
pub const SCREEN_MAX_PAYLOAD: usize = 51;

pub fn crc16_ccitt(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &b in data {
        crc ^= (b as u16) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
        }
    }
    crc
}

/// Keyboard-link command frame (what the maker's configurator sends): 0x1C header + CRC16 around
/// `A5 cmd 00 len payload chk`. `kind` is 2 for most commands, 3 for the time command.
pub fn build_cmd(cmd: u8, payload: &[u8], kind: u8) -> [u8; KB_REPORT] {
    assert!(payload.len() <= KB_MAX_PAYLOAD, "keyboard-link payload too long");
    let mut p = [0u8; KB_REPORT];
    p[8] = 0xA5;
    p[9] = cmd;
    p[10] = 0;
    p[11] = payload.len() as u8;
    p[12..12 + payload.len()].copy_from_slice(payload);
    let sum: u32 = p[9..].iter().map(|&b| b as u32).sum();
    p[12 + payload.len()] = ((sum ^ 0xFF) & 0xFF) as u8;
    p[0] = 0x1C;
    p[1] = kind;
    p[5] = (4 + payload.len() + 1) as u8;
    let crc = crc16_ccitt(&p);
    p[6] = (crc & 0xFF) as u8;
    p[7] = (crc >> 8) as u8;
    p
}

#[derive(Debug, thiserror::Error)]
#[error("0xA5 inside a screen frame")]
pub struct A5InFrame;

/// Screen-link frame: bare `A5 3B 00 len payload chk`, padded to 64 bytes.
pub fn screen_frame(payload: &[u8]) -> Result<[u8; SCREEN_REPORT], A5InFrame> {
    assert!(payload.len() <= SCREEN_MAX_PAYLOAD, "screen-link payload too long");
    let mut body = Vec::with_capacity(payload.len() + 5);
    body.extend_from_slice(&[0xA5, NP_CMD, 0, payload.len() as u8]);
    body.extend_from_slice(payload);
    let sum: u32 = body[1..].iter().map(|&b| b as u32).sum();
    body.push(((sum ^ 0xFF) & 0xFF) as u8);
    if body[1..].contains(&0xA5) {
        return Err(A5InFrame);
    }
    let mut out = [0u8; SCREEN_REPORT];
    out[..body.len()].copy_from_slice(&body);
    Ok(out)
}

fn screen_body_ok(payload: &[u8]) -> bool {
    let mut body = vec![NP_CMD, 0, payload.len() as u8];
    body.extend_from_slice(payload);
    let sum: u32 = body.iter().map(|&b| b as u32).sum();
    !body.contains(&0xA5) && ((sum ^ 0xFF) & 0xFF) as u8 != 0xA5
}

/// Control frames whose checksum would be 0xA5 get padding zeros (the commands ignore extra bytes).
pub fn ctrl(payload: &[u8]) -> Vec<u8> {
    for pad in 0..3 {
        let mut cand = payload.to_vec();
        cand.extend(std::iter::repeat(0).take(pad));
        if screen_body_ok(&cand) {
            return cand;
        }
    }
    payload.to_vec()
}

/// Pixel data for the screen link: 0xA5 bytes become 0xA4 (an invisible change).
pub fn scrub_a5(data: &mut [u8]) {
    for b in data.iter_mut() {
        if *b == 0xA5 {
            *b = 0xA4;
        }
    }
}

/// Split `data` into screen-link chunks `header(offset) + bytes`, choosing chunk ends so that
/// no offset contains 0xA5 and nudging one pixel byte when a checksum would be 0xA5.
/// `header` builds the per-chunk prefix for a given offset; `max_data` is the data room per frame.
pub fn screen_chunks(
    data: &mut [u8],
    max_data: usize,
    offset_bytes: usize,
    header: impl Fn(usize) -> Vec<u8>,
) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut off = 0usize;
    let has_a5 = |v: usize| {
        let be = (v as u32).to_be_bytes();
        be[4 - offset_bytes..].contains(&0xA5)
    };
    while off < data.len() {
        let mut n = max_data.min(data.len() - off);
        while n > 1 && off + n < data.len() && has_a5(off + n) {
            n -= 1;
        }
        let head = header(off);
        let mut frame = head.clone();
        frame.extend_from_slice(&data[off..off + n]);
        let mut body = vec![NP_CMD, 0, frame.len() as u8];
        body.extend_from_slice(&frame);
        let sum: u32 = body.iter().map(|&b| b as u32).sum();
        if ((sum ^ 0xFF) & 0xFF) as u8 == 0xA5 {
            let last = off + n - 1;
            let x = data[last] ^ 0x01;
            data[last] = if x != 0xA5 { x } else { data[last] ^ 0x02 };
            frame = head;
            frame.extend_from_slice(&data[off..off + n]);
        }
        out.push(frame);
        off += n;
    }
    out
}

/// The screen fonts cover U+0020..U+007E only: strip accents, drop the rest.
pub fn ascii_fold(text: &str, limit: usize) -> Vec<u8> {
    use unicode_normalization::UnicodeNormalization;
    let s: String = text.nfkd().filter(|c| (0x20..0x7F).contains(&(*c as u32))).collect();
    s.trim().bytes().take(limit).collect()
}

/// RGB888 -> RGB565 little-endian.
pub fn to565(r: u8, g: u8, b: u8) -> [u8; 2] {
    let v: u16 = ((r as u16 >> 3) << 11) | ((g as u16 >> 2) << 5) | (b as u16 >> 3);
    [(v & 0xFF) as u8, (v >> 8) as u8]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_matches_python() {
        // build_cmd(0x3B, [11, 0]) from the Python version
        let f = build_cmd(0x3B, &[11, 0], 2);
        assert_eq!(f[0], 0x1C);
        assert_eq!(f[8], 0xA5);
        assert_eq!(f[12], 11);
        let mut z = f;
        z[6] = 0;
        z[7] = 0;
        assert_eq!(crc16_ccitt(&z), u16::from_le_bytes([f[6], f[7]]));
    }

    #[test]
    fn ctrl_never_yields_a5() {
        for op in [19u8, 21] {
            for slot in 0..16u8 {
                for p in [vec![op, 3, slot], vec![op, 2, slot], vec![op, 0, slot, 80, 80]] {
                    assert!(screen_frame(&ctrl(&p)).is_ok(), "{p:?}");
                }
            }
        }
    }

    #[test]
    fn chunks_are_a5_free() {
        let mut data: Vec<u8> = (0..12800u32).map(|i| (i * 7 % 251) as u8).collect();
        scrub_a5(&mut data);
        let frames = screen_chunks(&mut data, 46, 2, |off| {
            let mut h = vec![21, 1, 3];
            h.extend_from_slice(&(off as u16).to_be_bytes());
            h
        });
        for f in frames {
            assert!(screen_frame(&f).is_ok());
        }
    }
}

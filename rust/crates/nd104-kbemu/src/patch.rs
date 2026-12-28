//! Byte patches for the stock ND104 keyboard firmware (V3.0.14) + DFU suffix CRC fix-up.
//!
//! Every patch names the flash address of a 32-bit instruction, the exact original bytes it
//! expects there and the replacement. A patch is refused if the original does not match, so
//! it can never be applied to a different firmware build by mistake.

pub struct Patch {
    pub name: &'static str,
    pub why: &'static str,
    /// (flash address, original bytes, new bytes)
    pub spans: &'static [(u32, &'static [u8], &'static [u8])],
    /// New code placed right after the original image (before the DFU suffix): (flash address it must start at,
    /// bytes). The address pins it to this exact firmware: it must equal the image's end.
    pub append: Option<(u32, &'static [u8])>,
}

/// Flash address of the first byte of the image file.
pub const IMAGE_BASE: u32 = 0x6000;

pub const PATCHES: &[Patch] = &[
    Patch {
        name: "deep-sleep-5s",
        why: "Fn + Caps Lock deep sleep after a 5 s hold (manual: 5-8 s) instead of 3 s: `li a5,2999` -> `li a5,4999` at the deep-sleep check",
        spans: &[(0x15784, &[0x93, 0x87, 0x77, 0xbb], &[0x93, 0x87, 0x77, 0x38])],
        append: None,
    },
    Patch {
        name: "factory-reset-3s",
        why: "Space + Backspace factory reset after a 3 s hold (manual: 3-5 s) instead of 5 s: `li a5,4999` -> `li a5,2999`",
        spans: &[(0xa998, &[0x93, 0x87, 0x77, 0x38], &[0x93, 0x87, 0x77, 0xbb])],
        append: None,
    },
    Patch {
        name: "lcd-enter-fix",
        why: "BUG FIX: Fn + Enter ('LCD enter', 0x7E17) falls through into 'LCD CALC' (missing break) and also toggles the calculator. End the case like its neighbours: beqz -> return, li a1,3, j send-and-return, 3x nop",
        spans: &[(0x24ff4, &[0x9c, 0x25, 0x91, 0xc7, 0x8d, 0x45, 0x13, 0x05, 0x90, 0x03, 0xef, 0xf0, 0xcf, 0xfa], &[0x9c, 0x25, 0xcd, 0xdf, 0x8d, 0x45, 0x7d, 0xb7, 0x01, 0x00, 0x01, 0x00, 0x01, 0x00])],
        append: None,
    },
    Patch {
        name: "screen-bridge",
        why: "The screen can use the keyboard's configurator (VIA) commands over the internal link, like the official web configurator does over USB: lighting, keymaps, knob, macros, settings from the screen with no computer. Screen frame `A5 3C 00 len <packet>` -> via_command(packet, 32, 0) (0x22BF0, answers in place, sends nothing to the computer) -> `A5 3D 00 20 <reply> chk` back to the screen (0x3D: the screen acks every frame with the same command byte, so a 0x3C answer would loop). Hook: screen-frame handler 0x24200 `li a4,0xb0; bne a5,a4,0x24142` -> `j 0x537b0`; new code at 0x537b0 (src/patches/screen-bridge.S, linked with ld.lld) keeps the 0xB0 and default paths. Refuses VIA 0x0B (jump to update mode).",
        spans: &[(0x24200, &[0x13, 0x07, 0x00, 0x0b], &[0x6f, 0xf0, 0x02, 0x5b])],
        append: Some((0x537b0, include_bytes!("patches/screen-bridge.bin"))),
    },
    Patch {
        name: "screen-keys",
        why: "screen-bridge + virtual key presses: the screen sends `A5 3C` with `F1 n (row,col)*n hold` and the keyboard holds those keys for hold x 100 ms, exactly as if pressed (so every Fn function - Bluetooth 1-3, 2.4G, USB, pairing, Win/Mac, Win lock, NKRO - can be a Settings row). matrix_get_row 0x21C3A -> `j getrow` (0x53978): real row OR the virtual rows at RAM 0x2001F000 (above the RAM code, never addressed by the firmware; magic word + start/end time so power-on garbage or a restart can't hold keys); the first key is held alone for 60 ms (Fn before the key). Use INSTEAD of screen-bridge (both add code at 0x537b0). Source src/patches/screen-keys.S.",
        spans: &[(0x24200, &[0x13, 0x07, 0x00, 0x0b], &[0x6f, 0xf0, 0x02, 0x5b]), (0x21c3a, &[0x97, 0x47, 0xfe, 0x1f], &[0x6f, 0x10, 0xf3, 0x53])],
        append: Some((0x537b0, include_bytes!("patches/screen-keys.bin"))),
    },
    Patch {
        name: "screen-keys-knob",
        why: "screen-keys + a switch for who gets the knob and Calc, flipped by pressing Calc and the knob together. Computer mode: knob turn/press and Calc go to the computer only (volume, mute, Calculator: the original behaviour, incl. its Fn+Enter calculator mode), nothing to the screen. Screen mode (default): they go to the screen only. Knob press and Calc act on release (a tap) so the switch combo sends neither. Mode kept in the keymap at layer 5 row 7 col 0 (not a physical key): 0 = screen, else computer; read/saved with via_command 04/05, so it survives power-off and the screen can read/set it over the bridge. Hook: consumer-key path 0x1f01a `andi s1,s1,0x3ff` -> `j kn_hook` (0x53a38). RAM state at 0x2001F020. Use INSTEAD of screen-keys / screen-bridge. Source src/patches/screen-keys-knob.S.",
        spans: &[(0x24200, &[0x13, 0x07, 0x00, 0x0b], &[0x6f, 0xf0, 0x02, 0x5b]), (0x21c3a, &[0x97, 0x47, 0xfe, 0x1f], &[0x6f, 0x10, 0xf3, 0x53]),
                 (0x1f01a, &[0x93, 0xf4, 0xf4, 0x3f], &[0x6f, 0x40, 0xf3, 0x21])],
        append: Some((0x537b0, include_bytes!("patches/screen-keys-knob.bin"))),
    },
    Patch {
        name: "screen-keys-knob-bt",
        why: "screen-keys-knob + keep searching on Bluetooth: when the radio's advertising time runs out on a Bluetooth slot that has no pairing yet (pairing mode, waiting for a new computer), the official firmware stops until Fn + Z / X / C is pressed again; this presses it virtually (300 ms, at most every 5 s) so the keyboard keeps searching. Paired slots already search again by themselves (unchanged), USB and 2.4G unchanged. Hook: GAP 'end discoverable' path 0x28042 `jal 0x27c28` -> `jal bt_retry` (0x53ccc, does the original call first). RAM state at 0x2001F030. Use INSTEAD of screen-keys-knob. Source src/patches/screen-keys-knob-bt.S.",
        spans: &[(0x24200, &[0x13, 0x07, 0x00, 0x0b], &[0x6f, 0xf0, 0x02, 0x5b]), (0x21c3a, &[0x97, 0x47, 0xfe, 0x1f], &[0x6f, 0x10, 0xf3, 0x53]),
                 (0x1f01a, &[0x93, 0xf4, 0xf4, 0x3f], &[0x6f, 0x40, 0xf3, 0x21]), (0x28042, &[0xef, 0xf0, 0x7f, 0xbe], &[0xef, 0xb0, 0xb2, 0x48])],
        append: Some((0x537b0, include_bytes!("patches/screen-keys-knob-bt.bin"))),
    },
];

pub fn find(name: &str) -> Option<&'static Patch> {
    PATCHES.iter().find(|p| p.name == name)
}

/// Does the file end with a DFU suffix ("UFD", length 16)?
pub fn has_dfu_suffix(d: &[u8]) -> bool {
    d.len() >= 16 && &d[d.len() - 8..d.len() - 5] == b"UFD" && d[d.len() - 5] == 16
}

/// Recompute the DFU suffix CRC (CRC-32 of everything before it, stored inverted, little endian).
pub fn fix_dfu_crc(d: &mut [u8]) {
    if has_dfu_suffix(d) {
        let n = d.len();
        let c = !crc32(&d[..n - 4]);
        d[n - 4..].copy_from_slice(&c.to_le_bytes());
    }
}

pub fn dfu_crc_ok(d: &[u8]) -> bool {
    if !has_dfu_suffix(d) {
        return true;
    }
    let n = d.len();
    u32::from_le_bytes([d[n - 4], d[n - 3], d[n - 2], d[n - 1]]) == !crc32(&d[..n - 4])
}

pub fn crc32(d: &[u8]) -> u32 {
    let mut c = 0xffff_ffffu32;
    for &b in d {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xedb8_8320 } else { c >> 1 };
        }
    }
    !c
}

/// Apply patches; returns an error naming the first mismatch (nothing is changed then).
pub fn apply(img: &[u8], names: &[&str]) -> Result<Vec<u8>, String> {
    let mut out = img.to_vec();
    for n in names {
        let p = find(n).ok_or(format!("unknown patch {n}"))?;
        for &(addr, old, new) in p.spans {
            let o = (addr - IMAGE_BASE) as usize;
            let cur = out.get(o..o + old.len()).ok_or(format!("{n}: address {addr:#x} outside the image"))?.to_vec();
            if cur == new {
                continue; // already applied
            }
            if cur != old {
                return Err(format!("{n}: at {addr:#x} expected {}, found {} - this is not the firmware the patch was made for", crate::usb::hex(old), crate::usb::hex(&cur)));
            }
            out[o..o + new.len()].copy_from_slice(new);
        }
        if let Some((at, code)) = p.append {
            let body = if has_dfu_suffix(&out) { out.len() - 16 } else { out.len() };
            let end = IMAGE_BASE + body as u32;
            let o = (at - IMAGE_BASE) as usize;
            if out.get(o..o + code.len()) == Some(code) { continue; } // already applied
            if end != at {
                return Err(format!("{n}: the new code belongs at {at:#x} but this image ends at {end:#x} - not the firmware the patch was made for (or another patch already added code)"));
            }
            if at as usize + code.len() > 0x70000 {
                return Err(format!("{n}: would reach the saved settings at 0x70000"));
            }
            let suffix: Vec<u8> = out.split_off(body);
            out.extend_from_slice(code);
            out.extend_from_slice(&suffix);
        }
    }
    fix_dfu_crc(&mut out);
    Ok(out)
}

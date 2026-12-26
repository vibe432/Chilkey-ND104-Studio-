# ND104 keyboard firmware (main MCU): how it works and how to change it safely

Covers the **keyboard** chip only (WCH CH585). The screen is a separate chip with its own firmware.
Everything here was checked against Chilkey's original V3.0.14 file
(`official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin`, sha256 `634834e2…`, identical to the copy on
your Desktop) by running it in the emulator (`emu/`).

## 1. What is in the file

| Bytes in the file | Flash address | What |
|---|---|---|
| 0x00000 | 0x06000 | `j reset` (first instruction) |
| 0x00018 / 0x00038 | 0x06018 / 0x06038 | product id `VN001_314A108_1V0` and `MAJOR V3.0.14 MINOR V1.0.1 Jul 10 2026` |
| 0x0019c… | 0x0619c… | names of the start-up "components" (watchdog, board io, hal, lcd task, keyboard task, usb hid, usb task) |
| 0x005ec–0x0c958 | 0x065ec–0x12958 | hot code, **copied to RAM at 0x2000BC00** at start-up and run from there |
| … | … to 0x537b0 | the rest of the code (runs from flash) and constant data (strings, LED map at 0x4D558, USB descriptors) |
| last 16 bytes | (not flashed) | **DFU suffix**: device 5542:0104, "UFD", and a CRC-32 of the whole file |

Not in the file (never written by an update):
- 0x00000–0x05FFF: Chilkey's bootloader (the DFU updater).
- 0x70000–0x77FFF: saved settings ("EEPROM"): lighting, modes, your VIA/Vial keymap, Bluetooth pairings.
- 0x7F000: factory info page (Bluetooth MAC, calibration).

There's no encryption, signature or image checksum apart from the DFU suffix CRC. `dfu-util` and
Chilkey's toolbox check that CRC, so **any changed file needs its CRC recomputed** (`kbpatch` does this).

## 2. How it is built

- **QMK 0.19.2 + VIA/Vial** keyboard core: matrix scan, layers, keymaps in EEPROM, tapping, NKRO, mouse
  keys, and the QMK "Command" feature, which is left switched on (see FIRMWARE_BUGS.md).
- **WCH CH585 BLE library V1.3 + TMOS** task scheduler: Bluetooth, 2.4G, power management.
- **Chilkey's own code**:
  - Modes: USB / BT1-3 / 2.4G.
  - Battery and charger handling.
  - The screen link (UART1).
  - Two RGB systems: `rgb_matrix` for the keys, `rgblight` for the light bars.
  - Custom keycodes 0x7E00–0x7E22.
- **Debug log** on UART0, left enabled. The emulator shows it in the Firmware log tab.

## 3. Map of the important code (flash addresses, V3.0.14)

| Address | What it does | How it was confirmed |
|---|---|---|
| 0x24f0c | Chilkey custom-keycode handler (switch over 0x7E00–0x7E22): screen keys, Win/Mac, BT/2.4G, lamp test… | breakpoints + UART1 watch |
| 0x247aa | `send_to_screen(cmd, arg)`: sends an `A5 cmd 00 len arg sum` frame on UART1 | UART1 watch |
| 0x1555c–0x157b6 | long-press timers: one "held > 2999 ms" check per hold action | breakpoints while holding each combo |
| 0x23e7a | `timer_elapsed(start)` in ms | |
| 0x0a998 (runs in RAM) | factory-reset hold check (`> 4999 ms`) | breakpoint |
| 0x15784 | deep-sleep hold check (`> 2999 ms`) | breakpoint |
| 0x25084 | Fn + F13 hold (screen update mode) | breakpoint |
| 0x15790 / 0x27400 | prints "deep sleep enter" / "factory all default start" | string references |
| 0x4D558 | `g_led_config`: matrix → LED index and LED positions | |

The long-press table:

| Combination | Check at | Hold |
|---|---|---|
| Fn + Z / X / C (Bluetooth pairing) | 0x1555c / 0x15592 / 0x155c8 | 3 s |
| Fn + V (2.4G pairing) | 0x155fe | 3 s |
| Fn + Q / Fn + W (Windows / Mac) | 0x1563c / 0x1566e | 3 s |
| Fn + Caps (deep sleep) | 0x15784 | 3 s |
| Fn + / (lamp test) | 0x157b6 | 3 s |
| Fn + F13 (screen update mode) | 0x25084 | 3 s |
| Space + Backspace (factory reset) | 0x0a998 | 5 s (+0.5 s before the timer starts) |

The hold limits are `lui a5,1` followed by `addi a5,a5,-0x449` (2999) or `addi a5,a5,0x387` (4999). Changing
the 12-bit `addi` immediate changes the hold time.

### Hardware the firmware uses

- **Key matrix**:
  - Rows: PA4 PA5 PA6 PA0 PA1 PA2 PA3 PB8.
  - Columns: PA12 PB7 PB16 PB17 PB6 PB5 PB4 PB3 PB2 PB18 PB19 PB20 PB21 PB22 PB0 PB1.
- **Knob**: encoder on PB12/PB13; its push switch is matrix **r6c9** (Mute).
- **Charger status**: PA11 (low = charging, so Fn breathes green). **USB power sense**: PA15. **Battery voltage**: ADC (about 3560 = 4% … 4085 = 100%).
- **LEDs**: 130 WS2812 driven by TMR1 PWM + DMA. 0–114 keys, 115–119 light bar, 120–129 bottom strips.
- **Screen link**: UART1, A5 frames. 0x39 = menu buttons (01 prev page, 02 next, 03 enter, 04 back, a0 calc, a1/a2 screen brightness), 0x32 = screen power, 0x34 = screen restart/factory/update.

### Saved settings bytes you'll see change (0x70000…)

| Byte | Bits |
|---|---|
| 0x70004 | 0x10 Win lock, 0x80 NKRO, 0x0C Mac mode |
| 0x70006 | 0x40 charging light off |
| 0x70007 | 0x02 full backlight on battery (Fn + RShift + H), 0x04 startup lighting flag (Fn + RShift + L) |
| 0x70051 | typed keys on screen (Fn + RShift + Delete) |
| 0x75002 | last battery % |
| 0x778c4… | Bluetooth pairing data (BLE library) |

## 4. Ways to change the keyboard, safest first

1. **No flashing at all**: remap keys, knob and lighting with Chilkey's web driver
   (https://nd104.chilkey.com/connect) or VIA/Vial. This lives in the saved settings and is undone by the
   factory reset.
2. **Binary patches to Chilkey's own firmware** (what `kbpatch` does). This is the method used for the
   patches in `mods/`. A patch is only applied if the original bytes are exactly as expected, so it can't hit
   the wrong build. The DFU CRC is fixed automatically.
3. **Rebuilding from source**: Chilkey hasn't published theirs. The open CH585 QMK port (NookCraftLab)
   has no RGB, knob, 2.4G or screen support, so you'd lose features. Not recommended.

### Safe workflow (do every step)

```
cd ~/nd104/keyboard-firmware/emu
./target/release/kbpatch --list                                   # what exists
./target/release/kbpatch ../official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin ../mods/my.bin lcd-enter-fix
./target/release/kbcheck ../mods/my.bin                           # must say SAFE TO FLASH
./target/release/kbemu-gui        # or Chilkey ND104 Studio → 💻 Emulator: Firmware ▸ pick it, "Flash it (DFU)", try it
```

On the real keyboard, only after `kbcheck` says SAFE TO FLASH:

```
# 1. keyboard on USB, press Left Shift + Right Shift + B (it stops typing: that's update mode)
dfu-util -a 0 -d 5542:0104 -s 0x6000:leave -D ../mods/my.bin
# going back: same command with ../official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin
```

### Why this can't easily brick it, and the one way it could

- The update never touches the bootloader (below 0x6000), so update mode itself always survives.
- But **getting into** update mode needs the firmware to be running: LShift + RShift + B, or the toolbox's
  "Enter DFU", both handled by the app. A modified firmware that crashes before then, or breaks USB, the
  matrix or the DFU combo, would leave no software way back. Recovery would then mean WCH's ROM
  bootloader through the chip's BOOT pin, which means opening the keyboard; unverified.
- `kbcheck` exists for exactly this. Its **critical** checks are:
  - it boots and connects over USB;
  - it never writes its own code or the bootloader;
  - it keeps running after 3 s of typing;
  - it survives the USB cable being pulled and plugged back in;
  - **LShift + RShift + B still enters update mode**;
  - entering update mode only touches the magic sector.

  Plus non-critical checks for every key, the knob and the Fn functions. Never flash a file that doesn't
  say SAFE TO FLASH.
- Rules for patches:
  - Keep the file below 0x70000 (flash end) so it can't reach the saved settings.
  - Don't touch the USB descriptors, the `VN001_314A108` product strings (the toolbox checks them), the DFU
    combo or QMK Command code, or the settings layout.

## 5. Patches available now (all pass kbcheck, 28 checks)

| Patch | Effect |
|---|---|
| `lcd-enter-fix` | fixes Chilkey's bug where Fn + Enter also toggles the calculator (14 bytes at 0x24ff4) |
| `factory-reset-3s` | Space + Backspace resets after 3.5 s, as the manual says (original: 5.5 s) |
| `deep-sleep-5s` | Fn + Caps deep sleep after 5 s, as the manual says (original: 3 s) |

Ready-made files in `mods/`:
- `VN001_V3.0.14_lcd-enter-fix.bin`
- `VN001_V3.0.14_manual-match.bin` (both timing patches)
- `VN001_V3.0.14_manual-match+lcd-fix.bin` (all three)

The emulator window lists them under "Keyboard firmware"; the "Behaviour" toggle switches Original ⇄
Manual-matching.

## 6. Tools (in ~/nd104/rust/target/release, also reachable as emu/target/release)

| Tool | What it does |
|---|---|
| `kbcheck <file>` | safe-to-flash gate (simulated DFU flash, then 28+ checks) |
| `kbpatch` | apply named patches, verify the original bytes, fix the DFU CRC |
| `kbemu-gui` | the full virtual keyboard + screen |
| `kbfn [file]` | press every Fn / Fn + RShift key and print everything it did |
| `kbholds` | which "held > N ms" check each long-press uses |
| `kbmagic` | test every LShift + RShift (QMK Command) key |
| `kblinked [screen.bin]` | keyboard + screen chips linked: every screen key end-to-end |
| `kbsleep`, `kbpower`, `kbbatt`, `kbreset`, `kbmanual` | deep sleep / auto sleep / battery display / factory reset / manual checks |

## 7. Wireless and the screen link (checked Dec 11 2026, emulator + real dongle)

How PC data reaches the screen: the PC sends 32-byte vendor reports (usage page FF60). The keyboard's
**U-BEST framed protocol** (header byte, kind, CRC-16 in bytes 6-7, A5 frame from byte 8) is table-driven:
handler table at flash 0x4CDC0 (12-byte entries: header 0x11, 0x51, 0x13, 0x53, 0x1C; subtable pointer at +8).
Dispatcher: 0x136FA (CRC check at 0x13706, route store at 0x13738, table walk at 0x13740).

| Piece | Address | What it does |
|---|---|---|
| 0x1C handler | 0x134B2 | kind = byte1 & 0x7F -> gp-0x4AC, then 0x24AF6 |
| 0x24AF6 | | kinds 2/3: reassemble the A5 frame, send to the screen, **open a 1 s reply window** (gp-0x24C = now + 1000) |
| reply forwarder | 0x24096 | screen bytes on UART1 inside the window -> 0x135CA builds a `1C <kind> ...` report -> link in gp-0x49C |
| 0xBA command | 0x2402E | **raw passthrough**: all 32 bytes verbatim to UART1, no reply window, and it **mutes the keyboard's own screen messages for 2 s** (0x23FF2 checks gp-0x254 < 2000 ms). Meant for exclusive sessions (screen update); bad for streaming |
| UART1 write | 0x18844 | ring buffer + TX kick (shared by everything) |
| unknown header | | keyboard answers `<hdr> 02 00 00 00 00 <crc>` (rejected) |

Results:
- **Stock keyboard relays both ways on USB, Bluetooth and 2.4G** (emulator `examples/airrelay.rs`: 40/40 round trips on every link).
- **The 2.4G dongle (6D66:8572, own firmware) parses every packet that is a valid U-BEST frame itself** and
  rejects 0x1C / 0x1D in ~1.4 ms (radio round trip is ~5 ms) - nothing reaches the keyboard. Plain VIA traffic
  (01..15, 08 on any channel, FE Vial) crosses fine both ways, including replies starting FF.
  (`nd104-studio/examples/hdrlatency.rs`, `dongletest.rs`; engine log: "forecast: not accepted".)
  So over the dongle the engine's fire-and-forget time/weather and every 0x3B command are lost.
- **Bluetooth has no dongle in the path.** Its HID report map (0x50789) has the vendor channel as report ID 2,
  input + output - what nd104-core `Device` already uses (rid 2). Expected to work two-way with stock firmware;
  needs one real test (Fn+Z, BT1 is paired with this PC).
- Fix for the dongle needs a keyboard patch: tunnel the screen frames in VIA-looking packets
  (e.g. custom channel 0x3B: `07 3B <A5 frame>` down, `08 3B <A5 frame>` up), never a valid U-BEST frame.
  No code cave inside the image (zero runs at 0x52845.. are referenced tables): code would go after 0x537B0.

## 8. What can be changed on the keyboard with no flashing (emulator `examples/keycaps.rs`)

Stored in the keyboard's settings by VIA (works over USB, the dongle and Bluetooth; then works with no software):
any key -> any key, modifier combos on one key (LCTL(KC_C)), mod-tap (tap A / hold Ctrl), layer-tap, MO/TG/TO/DF
layers (layers 3-5 are empty), mouse keys, media/consumer keys, one-shot mods, Grave-Esc, space cadet, knob per layer
(VIA encoder 14/15), **16 VIA text macros, 932-byte buffer**. Real keyboard over dongle: 6 layers, 16 macros, 932 B.
Not compiled in: QMK dynamic macro recording (record on the keyboard), Caps Word, Leader, magic swaps.
Unknown vendor ids 0x16-0xFF are ignored; 08 on an unused channel answers `FF <ch> ...` (examples/vendorfuzz.rs, viachan.rs).

## 9. On-device configurator plan (Dec 12 2026)

Goal (user): everything Chilkey's web configurator does, from the screen's Settings, PC disconnected.
- Stock keyboard forwards every key, incl. knob (consumer E9/EA/E2) and Calc (0x192), to the screen as UART 0x3A
  frames, PC on or off (emulator `examples/knob3a.rs`; blocked while Chilkey's typed-keys setting byte 0x70051 = 0x0A).
- VIA path (USB task 0x28F70 -> 0x2908C (tries 0xBA) -> 0x136CA (U-BEST parse) -> **0x22BF0 VIA dispatcher**;
  0x22900 protocol, 0x1C3E0 lighting; reply out via **0x23EB2**).
- Screen->keyboard frames: UART task 0x2924C -> 0x2973E -> frame handling ~0x24096..0x242E8.
- Bridge patch (to build): new screen frame `A5 3C len <VIA packet>` -> call 0x22BF0 with it, and while that runs
  redirect 0x23EB2's reply to UART1 as `A5 3C ...`. One patch unlocks lighting, keymaps, macros, knob map, sleep,
  polling from the screen. Must pass kbcheck; never flashed without the user's OK.
- Screen side: stock settings sector 0x7F000; patch code 0x56000-0x7DFFF; sector 0x7E000 free for on-device settings.

### No computer connected = shutdown after ~40 s (Dec 12, emulator `examples/offidle.rs`)
Every mode (USB with cable out, Bluetooth with the PC off, 2.4G with no receiver): "low power deep sleep" and
power-off (screen gets `A5 32 00 02 00 02`) ~30 s after the last connection, **even while typing**.
Code 0x16488..0x164E4: while connection state gp-0x7F2 <= 4 a timer (gp-0x428) runs; > 29999 ms (0x752F) ->
print 0x4DE94 -> j 0x14098 (deep sleep). Only a connection resets it, not keys.
Patch `stay-awake-unplugged` (kbpatch): `bgeu a5,a0,0x164ac` -> `j 0x164ac; nop` at 0x164CA.
(An earlier guess, the 5 s / 10 s branch at 0x28DF2, made no difference: that is not this shutdown.)

Sleep timers (TMOS task, handler around 0x28C98): events 0x100 / 0x200, armed with tmos_start_task 0x2973E.
When they fire, 0x1338C decides "stay awake": it returns PA15 (USB power present) only. 0x28EAE re-arms them
(0x100 after 3 s, 0x200 after the "sleep after" minutes, gp-0x17F) and is called from the 2.4G task (msg 0xB2).
With stay-awake-unplugged and no computer, typing every 5 s still slept at ~10 min (587 s): key presses don't
re-arm the timers when nothing is connected. Being investigated (does typing keep it awake when connected?).

### Screen firmware flash (for on-device settings)
Chilkey's wrappers: erase 0x9744 (4 KB-aligned address, IRQs off, ROM 0x11000471 with sector number + key
0x0B11FFAC, then ROM 0x11000401), program 0x97D0 (16-aligned dst, src, length multiple of 4; ROM 0x110004C1 gets
words). Same bytes in the official MCU file, screen-re/scr.bin and the installed custom build.

### Correction (Dec 12): there is NO "no computer = 40 s shutdown" on a real keyboard
That was the emulator: a brand-new emulated keyboard has never saved a battery level (0x75002), the firmware restores
it as 1 % on a warm start (0x14BB4: reset reason != power-on -> 0x1822A reads the saved byte) and its LOW-BATTERY
protection (0x16490: battery byte 0x200003C9 / gp-0x7F2 <= 4 for 30 s -> deep sleep) powers it off. `Session::used()`
now starts the emulator as a used keyboard (saved battery 80 %). The withdrawn patch would have disabled real low-battery
protection - never use it.
Real behaviour found instead: with nothing connected, key presses do not count as activity, so the keyboard sleeps
after the "sleep after N minutes" setting even while used (Bluetooth connected + typing: still awake after 13 min;
no computer + typing: asleep at ~10 min, emulator `examples/btawake.rs`, `battsaved.rs`). A key press wakes it.

### Screen bridge patch (kbpatch `screen-bridge`) - built and emulator-proven, NOT flashed
Screen -> keyboard `A5 3C 00 len <VIA packet>`; keyboard -> screen `A5 3D 00 20 <32-byte reply> chk`.
Hook 0x24200 -> new code at 0x537B0 (source src/patches/screen-bridge.S, linked with ld.lld; +204 bytes at the end
of the image, DFU CRC fixed). Calls via_command 0x22BF0(buf, 32, 0) (third arg 0 = answer in place, send nothing to the
computer; non-zero = 2 ms delay 0x2000D504 then raw send 0x17DE0). Refuses VIA 0x0B. Keeps the 0xB0/0xFC -> 0xBA
upstream path. Tests: `examples/bridgetest.rs` 12/12 (incl. remap A->B really types B, lighting set/save,
200 commands), kbcheck SAFE TO FLASH (only Chilkey's own Fn+Enter warning).
Screen side (firmware-wip): command 0x3D -> nw_br3d_stub (copies the answer, leaves via the dispatcher's silent exit
0x4103C); sender writes its own frame with stock 0x12F60(device 1 = keyboard link, buf, len, 50) - device number seen
at 0x2000C029 for keyboard frames. The screen's stock frame sender 0x40F80 uses a shared buffer (0x20006A8C), avoided.

### Screen flash writes: unlock first (learned on the real screen, Dec 12)
Stock settings save (0x1A95E..0x1AA12): 0x97AC (write 0x55FA64B4 to 0x4004A018 = unlock) -> 0x9744 erase -> 0x97D0
program -> 0x978C (write 0 = lock). Erasing while locked reset the real screen every ~8 s; the screen emulator now
halts with a clear message instead (it didn't model the lock before). Stock also appends 32-byte records
(magic 0x55AAAA55) and erases only when the sector is full.
Screen emulator fidelity fixes the same day: UART1 receive timeout + TX-empty/complete flags (latency 2.7 s -> 5 ms),
flash program length in words, flash lock. Known gaps: board.log_enabled stops UART reads; breakpoints don't fire.

## 10. Dec 13 2026: lighting, the knob switch, update mode without keys

### Lighting effects (measured in the emulator: examples fxprobe, fxsheet, barprobe, fxlast)
- **Keys** (VIA channel 3): 51 effects, QMK's current RGB-matrix order: 0 Off, 1 Solid, 2 Alphas&mods, 3-4 gradients,
  5 Breathing, 6-11 bands, 12-19 cycles/chevron, 20 Dual beacon, 21 Rainbow beacon, 22 Rainbow pinwheels,
  **23 Flower blooming**, 24 Raindrops, 25 Jellybean, 26-28 hue effects, 29 Pixel fractal, 30 Pixel flow, 31 Pixel rain,
  32 Typing heatmap, 33 Digital rain, 34-41 reactive (simple, plain, wide, multi wide, cross, multi cross, nexus, multi
  nexus), 42-45 splashes, 46 Starlight, **47 Starlight dual sat, 48 Starlight dual hue**, 49 Riverflow,
  **50 = Chilkey's fixed blue** (0,0,85, ignores colour). Fn + ] steps 1..50. **Chilkey's web configurator lists only 44
  and its names are one off from 23 on** (it has no Flower blooming).
- **Light bar + side strips** (VIA channel 2, Fn + RShift + ...): QMK RGB-light 0-42 (Breathing 1-4, Rainbow mood 1-3,
  Swirl 1-6, Snake 1-6, Knight 1-3, Christmas, Gradient 1-10, RGB test, Alternating, Twinkle 1-6) + 43 fixed blue.
- Names in nd104-core protocol.rs RGB_EFFECTS / BAR_EFFECTS and the screen's DS_EFFECT_NAME / DS_BAR_NAME.

### Fn functions and where they save (examples fnwhere, fxsettings)
Fn+M charging light 0x70006 bit 0x40 · Fn+\ lights on/off 0x70020 · Fn+RS+H full light on battery 0x70007 bit 1
(keycode 0x7E15) · Fn+RS+L dynamic lighting 0x70007 bit 2 (0x7E23) · Fn+RS+Del typed keys on screen 0x70051 0x0B/0x0A
(0x7E18) · Fn+Calc calculator mode RAM gp-0x2F7 (opens the screen's calculator).
**Typed keys on screen gates every key to the screen** (gp-0x230 bit 0x100 in 0x24952), the knob too.
Fn + RShift + key can't be pressed virtually all at once (keys are handled row by row, so Del/H/L land before RShift):
the screen puts the keycode on layer 0 row 7 col 1 (not a real key), presses that, and empties it 1 s later.

### screen-keys-knob (flashed Dec 13, mods/VN001_V3.0.14_screen-keys-knob.bin)
screen-keys + who gets the knob and Calc: hook 0x1F01A (consumer keys) -> kn_hook 0x53A38. Screen mode (default): the
knob/Calc go only to the screen, sent by the patch itself (0x24874 value + 0x247AA `A5 3A`), not through the typed-keys
gate. Computer mode: only to the computer (stock behaviour incl. calculator mode). Calc + knob press together flips it;
the mode is keymap layer 5 row 7 col 0 (0 = screen), read/saved with via_command 04/05. Tests: knobmode 36/36,
keystest 16/16, bridgetest 12/12, ondevice 28/28, kbcheck SAFE.

### Update mode without LShift + RShift + B
Chilkey's toolbox "Enter DFU" = U-BEST group 0x13 command 2 (table 0x4CDFC, handler 0x1340C: magic 0xA5A5A5A5 at
0x5F00, restart after 100 ms), 32-byte report, CCITT CRC16 (init FFFF) of the report with bytes 6-7 zero in bytes 6-7.
Works over USB on the original firmware and every mod (example viadfu). nd104-core kbfirmware::request_update_mode;
`nd104 kb-flash bridge|official` installs with no keys pressed.

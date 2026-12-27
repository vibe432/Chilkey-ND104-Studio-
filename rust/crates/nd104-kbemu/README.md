# nd104-kbemu — Chilkey ND104 keyboard emulator

Runs the **real keyboard firmware** (the main CH585 MCU, not the screen) on your PC so you can
try modified firmware without risking the keyboard.

What is emulated:

- **CPU:** WCH QingKe V3C RISC-V. That's RV32IMAC plus Zba/Zbb/Zbs, WCH's compressed byte and
  half-word loads/stores (Xwchc), and WCH's `mcpy` copy instruction. Interrupts use the PFIC with
  hardware register stacking.
  - The decoder was checked against LLVM for all 49,152 compressed encodings, and `tests/isa.rs`
    covers the rest.
- **Chip peripherals:**
  - GPIO, including real switch contacts
  - SysTick and TMR0–3
  - RTC with its trigger
  - ADC, oscillator calibration and the 32 kHz clock
  - the internal flash and EEPROM controller
  - UARTs
  - the USB full-speed device controller
  - a stub for the BLE radio, just enough for WCH's BLE library to initialise
- **ND104 hardware:**
  - **Key matrix:** 8×16. Rows are PA4 PA5 PA6 PA0 PA1 PA2 PA3 PB8; columns are PA12 PB7 PB16
    PB17 PB6 PB5 PB4 PB3 PB2 PB18 PB19 PB20 PB21 PB22 PB0 PB1.
  - **Knob:** PB12/PB13 encoder; pressing it is r7c15.
  - **Calc button:** r7c12.
  - **USB power detect:** PA15.
  - **130 WS2812 LEDs:** TMR1 PWM plus DMA, decoded straight from the DMA stream.
  - **Screen link:** UART1, A5 frames.
- **A virtual USB host:** it enumerates the keyboard the way Linux does, reads its HID reports
  and can talk VIA / raw HID to it.
- **DFU entry:** LShift+RShift+B makes the firmware write the bootloader magic 0xA5A5A5A5 to
  0x5F00 and reset. The emulator reports that as "keyboard is in update mode".

**The screen** is a second emulated chip, the U-BEST UB32F341S (ARM Cortex-M33 at 120 MHz), running
your real screen firmware (default: `~/nd104/firmware/build/ND104_SCREEN_custom.bin` plus the official
UI image):

- **Core and system:** ARMv8-M Thumb-2 core (`src/arm.rs`, tests in `tests/arm_isa.rs`) with NVIC,
  SysTick and RTX context switching.
- **Display path:** the 2D blitter at 0x4000C008, the hardware JPEG decoder at 0x4000B000 (decoded with
  zune-jpeg), the DMA controller at 0x40000840, and the LCD interface at 0x40044800 driving an
  ST7789-style panel model. The 320×172 picture sits at a 34-row offset.
- **UART1 (0x40042800):** connected both ways to the keyboard's UART1. The screen replies to the keyboard
  just like the real one.
- **Its log:** its printf (0xB018) is hooked, so its own log shows in the GUI's Screen tab.
- **Status registers:** unknown registers it polls are auto-satisfied (`auto_status`). Mask-ROM helpers
  (0x11000xxx) return immediately.
- `scremu` is the command-line runner. Useful options: `--mcu`, `--ui`, `--png out.png`, `--feed 1:"a5 ..."@ms`, `--log`.

**Bluetooth and 2.4G** (`src/wireless.rs`): the radio hardware isn't emulated, but everything the keyboard
firmware does around it is its own code, driven the way WCH's radio library drives it. The emulated PC
connects and disconnects through the firmware's GAP state callback (0x27e36), pairs through its pairing
callback (0x25720, sets the slot's bond bit), and the 2.4G receiver through the 2.4G task's events
(0x20 / 0x80). While a link is up, what the firmware hands to its radio (0x13240) reaches the PC (keys,
media keys, the vendor channel Studio uses), and the PC's vendor reports go into the firmware's wireless
inbox. Rules like a real PC: a paired slot reconnects by itself; a new one needs Pair while the keyboard is
in pairing mode; PC Bluetooth off, receiver out, out of range, mode change, sleep or restart drop the link
(with the right disconnect reason). The window's PC Bluetooth / 2.4G receiver / Out of range / Pair /
Forget buttons drive it; pairings the emulated PC remembers are in ~/.config/nd104-emu/wireless_pairings.txt.
Studio and the engine reach the emulated keyboard over whichever link is up (switching links ends open
connections, like on a real PC). Tests: `examples/airtest.rs` (every case on the official firmware) and
`nd104-studio/examples/air_test.rs` (through the Studio link).

Not emulated yet:

- WCH's bootloader itself.
- Radio-level detail: signal strength, interference, the real pairing handshake.
- The screen's own USB device (5542:0001).
- Flashing screen firmware in the simulator.

## Build

```
cargo build --release                       # core + CLI tools (no dependencies)
cargo build --release --features gui        # + kbemu-gui (egui)
cargo test --release                        # ISA tests + end-to-end test on the stock firmware
```

## Tools

| command | what it does |
|---|---|
| `kbcheck my.bin [--from installed.bin]` | **Simulated flash + safety check.** File checks (right chip, fits, product id, settings overlap). Then it enters update mode on the installed firmware and does the DFU write at 0x6000, keeping your saved settings like the real bootloader. It reboots and tests: boot, USB, VIA, every key, the knob, stray flash writes, a typing soak, and **LShift+RShift+B still enters update mode**. Errors are spelled out. Exit code 0 means safe, and it prints the exact `dfu-util` command. |
| `kbemu-gui [my.bin]` | Interactive keyboard. Click a key to tap it; press and hold it for 0.5 s (or right-click) and it stays held, for combos, scroll or click the knob, press the Calc button, type on your own keyboard. Shows live LEDs, USB reports, the firmware's debug log and the screen link. **Flash firmware (simulated)** runs the same flash as kbcheck on the emulated keyboard, shows each step in the Flash tab, then runs the new firmware so you can try it. |
| `kbscript "tap A" "tap Fn+F1" "knob 3" "press-knob" "leds" "via 01" "log" "screen" "status"` | Scripted runs for testing. |
| `kbemu --log` / `--watch addr+len` / `--break pc` | Low-level boot report, peripheral access log, RAM watchpoints, breakpoints. |
| `kbkeymap` | Dumps the 6-layer VIA keymap from the running firmware. |
| `kbprobe`, `kbknob` | The probes used to map the matrix and the encoder. |

## Safe workflow for modding the keyboard firmware

1. Change a copy of the firmware (never the files in `../official/`).
2. `kbscript --fw my.bin ...` and/or `kbemu-gui my.bin` until it behaves.
3. `kbcheck my.bin` (or the GUI's Flash button) must say **SAFE TO FLASH**.
4. Flash: LShift+RShift+B on the keyboard, then
   `dfu-util -a 0 -d 5542:0104 -s 0x6000:leave -D my.bin`.
5. To undo: the same command with `../official/VN001_314A108_1V0_RGB_TYPE1_20260710.bin`.

The keyboard can't be read back (DFU upload is scrambled). The two official images in
`../official/` are your restore points, so keep them.

## Firmware facts found while building this (stock V3.0.14)

- Image linked at 0x6000; RAM code copied to 0x2000BC00; gp = 0x20001410.
- EEPROM (data flash) at 0x70000. WCH's ISP library ORs 0x80000 into flash addresses. The
  factory info page is at 0x7F000, with the MAC at 0x7F018.
- Matrix state: 0x20005CB8 (8 × u16). LED colours: 0x2000193C (3 bytes per LED). WS2812 DMA
  buffer: 0x20002430–0x200056D0. LED table `g_led_config`: 0x4D558.
- The stock firmware dereferences a NULL table, which points into the bootloader at flash 0. The
  emulator puts zeros there, as the real bootloader's vector table does.
- Debug log on UART0 (PA14) at 1 Mbaud-ish. Screen link on UART1 (PA9).

## Saved settings

The emulator saves both chips' settings to `~/.config/nd104-emu/` and loads them on start, so they
survive restarts like on the real keyboard.

- **`keyboard_eeprom.bin`** is the keyboard's data flash (0x70000–0x78000): keymap, lighting,
  connection mode, Win/Mac and so on.
- **`screen_settings.bin`** is the screen's settings flash (0x60000–0x80000), written through its
  mask-ROM erase (0x11000471) and program (0x110004C1) helpers, which the emulator implements.

The GUI's **Reset saved settings** button deletes both files and restarts, giving you a factory-new
keyboard.

The **Key functions** tab lists every shortcut from Chilkey's manual, grouped by area. Hovering a row
outlines the keys to press, and **Do it** performs it on the emulated keyboard.

## Update mode (DFU) in the emulator

1. Put the emulated keyboard into update mode: LShift+RShift+B (or the "DFU combo" button). The
   window then shows **KEYBOARD IN UPDATE MODE (DFU 5542:0104)** and the lights go dark.
2. Pick a firmware file and press **Download**. This does what
   `dfu-util -a 0 -d 5542:0104 -s 0x6000:leave -D file` does: writes 4 KB pages from 0x6000, keeps
   your saved settings, clears the bootloader flag and starts the new firmware.
3. The Flash tab shows dfu-util-style output, then whether the new firmware started and connected
   over USB.
   - A file that's too big is refused, as dfu-util would refuse it.
   - A firmware that doesn't start is reported as a brick.
   - **Recovery: force bootloader** lets you try another file.
4. **Leave without updating** restarts the installed firmware.

**Update screen (DFU)** writes the screen MCU file (0x8000) and UI file (0x70080000) the same way
and restarts the screen emulator. A keyboard file is refused here.

`tests/stock_fw.rs::dfu_update_round_trip` covers the keyboard path:

- the key combo reaches DFU
- V3.0.12 is downloaded and boots
- settings are kept
- an oversized file is refused
- a corrupt file does not boot

Underside and front views are traced from the ND104 line drawings (`~/Desktop/CHILLKEY`).

## Real-time speed, cable, colours (Dec 2026)

- **Speed**: both chips run in real time (status bar shows % of real time).
  - Keyboard MCU (RISC-V): ≈100%. Wait loops (same short loop, unchanged registers, no peripheral
    access) are skipped to the next timer event; reading the RTC counter lets time pass. Never
    skipped while the USB host is busy. `KB_NO_IDLE=1` / `KB_NO_RTCSKIP=1` switch it off.
  - Screen MCU (Cortex-M33): emulated time follows the wall clock. While a page is shown its LVGL
    code redraws ~30×/s in software and never idles, more than this PC can interpret at 120 MHz,
    so each instruction is charged extra cycles (`Screen::cycle_scale`, 1/16 steps). The chip then
    behaves like a slower-clocked one: clock, timers, animations and serial timing stay real-time,
    only redraws are less frequent. The status bar shows the effective clock (≈50 MHz on the
    Celeron N5095 this was built on; a faster PC gets closer to 120).
  - Screen speedups, all proven exact by `tests/screen_fast.rs` (identical registers, cycles,
    frames and image with them on/off) and by `scremu --png` comparisons:
    pre-decoded instruction cache with flat handlers (`src/armfast.rs`, ~96% of instructions;
    IT blocks, Thumb-2 data processing, indexed loads/stores, push/pop; everything else and any
    peripheral access uses the exact decoder), native memmove, native LVGL object-tree search,
    LVGL heap self-check (TLSF) run for real every 32nd call (its last real result is returned
    otherwise, so heap corruption is still reported), idle-thread skipping, lean run loop,
    LTO + target-cpu=native. Located by code signature, so rebuilt firmware gets them too.
    Off switches: `SCR_NO_DCACHE=1`, `SCR_NO_HLE=1`, `SCR_NO_IDLE=1`.
  - `scremu --bench 30` paces like the GUI and prints the effective clock; `--prof` hottest guest
    PCs; `--slowprof` encodings that miss the decode cache. Reaching a full 120 MHz on this PC
    would need a JIT (translating Thumb-2 to x86 code), not done.
- **USB cable**: "Unplug USB cable" in the status bar drops VBUS (PA15) and the PC's connection,
  exactly like pulling the cable; "Plug in USB cable" re-enumerates. `Session::set_cable()` does the
  same in scripts, `kbcable` shows the firmware's reaction, and `kbcheck` has a critical
  "survives USB cable unplug / replug" check.
- **Colourway**: Black (default, shows the RGB best) or Grey, top-bar combo box or `KBEMU_GREY=1`;
  the underside follows it.
- **Top module**: Calc button | screen | knob are pinned so they never overlap. The knob is drawn
  as on the real board: its own square plate with 4 screws, a smooth cylinder and a raised fin
  across the top that turns with it.
- Profiling: `scremu --prof` prints the hottest screen-firmware PCs.

## Dec 10 2026: 1:1 manual check, firmware picker, patches

- Every Fn / Fn+RShift / long-press / LShift+RShift combination verified against the stock firmware and
  Chilkey's manual. Results: ../FIRMWARE_BUGS.md. How the firmware works and how to patch it: ../FIRMWARE_GUIDE.md.
- Fixed in the emulator:
  - Knob push switch = matrix r6c9 (Chilkey VIA layout option 5,1).
  - Screen backlight (on/off + PWM brightness) shown on the screen image.
  - Screen system reset restarts the screen chip.
  - Real chip shutdown/sleep: stays off until an armed wake pin; restart or resume per R16_POWER_PLAN.
  - Battery ADC scale (`set_battery`, `% battery` slider).
  - Charger status pin PA11 (Fn breathes green while charging).
  - Cable state kept across reboots.
  - Keyboard no longer resizes while status text changes.
  - Detented knob (20 clicks/turn).
- Window:
  - Keyboard firmware picker (original V3.0.14 / V3.0.12 / your Desktop copy / mods), "Run it", "Flash it
    (DFU)", one-click "⟲ Flash ORIGINAL firmware".
  - Behaviour toggle Original ⇄ Manual-matching.
  - Screen firmware picker (official from ND104 Studio is the default; modded builds selectable).
  - "✋ Hold keys" toggle + "Release all" for any combo.
  - Event banner (factory reset, deep sleep, settings wiped…).
- New tools: kbpatch (named patches, original-bytes check, DFU CRC fix), kbfn, kbfn2, kbholds, kbmagic*,
  kblinked, kbsleep, kbpower, kbbatt, kbreset*, kbmanual*, kbadc, kbchg*, kbconst, kbwho, kbtxwho.
- kbcheck now also tests the Fn functions (11 checks, warns about the Fn+Enter bug) and cable unplug/replug.
- Fix (Dec 10, late): the GUI forwarded keyboard→screen UART bytes only from its run slice, so frames the
  keyboard sent while an action was being processed (knob turns, "Do it", knob clicks) never reached the
  screen; Fn + knob didn't change pages. Both directions now forward from a running position and only
  whole A5 frames. `KBEMU_AUTOTEST=fnknob` replays "click Fn, then Knob ▶" in the real window.

## Part of Chilkey ND104 Studio (Dec 10 2026)

The emulator now lives in the Studio workspace: `~/nd104/rust/crates/nd104-kbemu`
(`~/nd104/keyboard-firmware/emu` is a symlink to it; binaries are in `~/nd104/rust/target/release`,
also reachable as `keyboard-firmware/emu/target/release`). Build everything with
`cd ~/nd104/rust && cargo build --release` (the emulator window alone: `-p nd104-kbemu --features gui`).

- **Studio → 💻 Emulator page** shows the same panel as `kbemu-gui` (`nd104_kbemu::gui::EmuPanel`).
  "Studio talks to: Real keyboard / This emulator" writes `~/.config/nd104/target`; nd104-core's
  `Device` then connects to the emulator instead of USB, so Studio *and* the nd104 engine (time,
  weather, scenes, settings, games...) drive the emulated keyboard + screen. `ND104_TARGET=emulator`
  does the same for one program only.
- **Bridge**: `src/bridge.rs`, TCP 127.0.0.1:47104 (`ND104_EMU_PORT`), carries the keyboard's 32-byte
  vendor (VIA/raw HID) reports both ways + a "plugged in?" query. Unplugging the emulated cable makes
  the keyboard disappear for Studio/the engine like the real one.
- **Apply / Restore official firmware** in Studio, with the target on the emulator, build as usual and
  install on the emulated screen (`EmuHandle::install_screen_firmware`): no DFU, nothing recorded as
  installed on the real keyboard. Test without a window: `cargo run --release -p nd104-studio
  --example apply_to_emulator -- /tmp/out.bin`.
- Studio passes its bundled official screen firmware to the emulator; if Chilkey's keyboard firmware
  file is missing the Emulator page asks for it (saved as `[emulator] keyboard_fw` in Studio's config).
- Fixed while merging: data-flash reads came back one byte late, so the stock firmware rejected its
  saved settings and factory-reset at every emulated power-on. Settings now survive power cycles.

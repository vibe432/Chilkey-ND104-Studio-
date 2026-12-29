# CLAUDE.md: guide for AI coding agents (Claude Code etc.)

Claude Code reads this file automatically when started in this folder. If you are a person, see
`AI-HANDOFF-PROMPT.md` for the prompt to paste, and `README.md` for what the project is.

## What this project is

**ND104 Studio**: custom firmware + a desktop app for the **ND104** keyboard, which has a 320x172 colour
screen and a knob. The app (Windows / macOS / Linux, Rust + egui) lets the user tick the screens they want; it then
**builds a patched screen firmware** (our C code linked into the official firmware) and installs it over USB
(DFU). A small background engine feeds live data (time, weather, Spotify, system stats) to the screen over USB
cable or Bluetooth.

Independent community project, made with the official team's blessing. The official firmware files are redistributed with
the manufacturer's permission (see `NOTICE.md`), but the manufacturer did not allow its name or images to be used: never write its name or show its logo
in the app, docs or art (write "official" for its firmware and tools), and never present this as an official product.

Version: see `rust/Cargo.toml` `[workspace.package] version` (currently 1.1.0).

## The hardware (two chips)

| Chip | What | Our code |
|---|---|---|
| **Screen MCU** (ARM Cortex-M33, ~120 MHz, LVGL UI, 16 MB external flash mapped at 0x70000000, PSRAM) | Draws the screen | `firmware/nowplaying_patch.c` (+ `assets.h`), linked into the official screen firmware by the builder. Patch area **160 KB (163,840 B) and nearly full**. |
| **Keyboard MCU** (WCH CH585, RISC-V, QMK 0.19.2 + Vial) | Keys, lighting, knob, USB/BT/2.4G | Small binary patches: `rust/crates/nd104-kbemu/src/patches/*.S` -> `keyboard-firmware/mods/*.bin` |

The keyboard forwards every key, the knob (consumer codes 0xE9/0xEA, press 0xE2) and Calc (0x192) to the screen
as UART "0x3A" frames, computer on or off. That is how on-device menus/games get input with no PC.

## Folder map

| Path | What |
|---|---|
| `rust/crates/nd104-core` | Keyboard protocol (`protocol.rs`, `device.rs`), **firmware builder** (`firmware.rs`: the Rust port of `firmware/build_patch.py`; both must produce byte-identical output), keyboard fw install (`kbfirmware.rs`), Spotify, weather, pet, fish tank, backups, signed updates (`update.rs`), new versions on GitHub (`release.rs`), Windows registry/WinUSB helpers |
| `rust/crates/nd104-engine` | Background engine `nd104` (knob routing `knob.rs`, pages, radar, apps, per-OS backends in `platform/`) |
| `rust/crates/nd104-studio` | The GUI app `nd104-studio` (egui). Keep the existing look (sidebar, 36 px nav buttons); users disliked redesigns |
| `rust/crates/nd104-kbemu` | **Emulator** of both chips (keyboard RISC-V + screen Cortex-M33 + LCD), `kbcheck` safety gate, keyboard patches (`src/patches/*.S`). `README.md` inside has the hardware facts |
| `rust/crates/nd104-setup` | Windows installer (copies the exes next to it; never embeds them: antivirus false positives) |
| `rust/crates/nd104-town` | WIP: PC-side isometric art baker for the town game (see below) |
| `rust/crates/*/examples/*.rs` | The **test suite**: emulator end-to-end tests (`ci_e2e`, `knobfwd`, `ondevice`, `towntest`, ...). Many need `ND104_CI_FW` or an ARM compiler |
| `firmware/` | Screen firmware patch source (C), asset generators (`gen_*.py`, `compress_assets.py`), `patch.ld`, official files in `official/` |
| `keyboard-firmware/` | The official keyboard firmware + our screen-link mod, `SHA256SUMS`, patch link scripts |
| `wip/town-game/` | WIP on-device life-sim game (C, runs from external flash / XIP) |
| `wip/screen-firmware-town/` | Screen firmware sources **with** the town-game page (`NW_TOWN`, build option `town`). Not merged into `firmware/` yet |
| `docs/dev/` | Reverse-engineering notes: screen firmware, keyboard firmware guide, known official firmware bugs |
| `docs/RELEASING.md`, `docs/releases/` | How to publish a version; release notes per version. Built programs go in GitHub Releases, never in the repo |
| `.github/workflows/build.yml` | CI: tests + e2e emulator run on Linux, Windows, macOS; release on `v*` tag |
| `tools/make-windows-zip.sh` | Cross-builds the Windows zip + update file from Linux (llvm-mingw) |
| `udev/` | Linux device rules |

## Build and test

```sh
cd rust
cargo build --release          # programs in rust/target/release: nd104 (engine), nd104-studio (app)
cargo test --release
cargo run --release -p nd104-studio --example ci_e2e -- /tmp/e2e   # full emulator end-to-end test (what CI runs)
```

Linux build deps: `libudev-dev libxkbcommon-dev libwayland-dev libx11-dev libgl1-mesa-dev pkg-config`.
Building screen firmware needs `arm-none-eabi-gcc` (Studio downloads one automatically on first Apply).
Windows exe from Linux: `tools/make-windows-zip.sh` (instructions at its top). macOS: built by GitHub Actions only.

## Rules that matter (learned the hard way)

1. **Every screen feature is selectable.** Each screen/app gets its own build flag in the firmware and its own tick
   box in Studio's Screens page showing its space cost. Nothing PC-only without a toggle.
2. **On-device first.** Knob, Calc, menus, Settings and games must work on the keyboard with the computer OFF. The
   PC only supplies fresh data (time, weather, music). No scripts or hidden engine tricks for UI logic.
3. **Firmware safety.**
   - Test screen firmware in the emulator first. Keep the last good `.bin` for rollback (`nd104 flash <file.bin>`).
     The screen's DFU bootloader can't be overwritten, so the screen is always recoverable.
   - **Never flash keyboard firmware unless `kbcheck` says SAFE** on that exact file, and the user agreed. The
     keyboard has no readback backup. DFU combo LShift+RShift+B must keep working.
   - Python (`firmware/build_patch.py`) and Rust (`nd104-core/src/firmware.rs`) builders must produce identical bytes.
4. **Space.** The 160 KB patch area is ~full. New screen code needs savings elsewhere, or must run from external
   flash (XIP). On real hardware **byte/halfword loads from XIP return wrong data**; use 32-bit word loads only
   (the emulator models this: `ScreenBoard.xip_narrow`, must be 0).
5. **Screen RAM.** Never put patch data in internal RAM 0x20001130-0x20001FFF. Command-hook stubs
   (`.text.stub3a/.stub3d`) must come first in `patch.ld`. The official flash erase/program wrappers (0x9744/0x97D0)
   need the controller unlocked first (0x97AC) and locked after (0x978C).
6. **Performance.** Keep pages light: few LVGL objects, no constant full-screen animation (a full redraw is
   ~185 ms on real hardware).
7. **Knob routing.** The original keyboard firmware passes the knob to the screen itself; never forward it from
   the PC too (double steps). The engine detects keyboards that don't and forwards only then (`knob.rs`).
8. **Windows.** Avoid things antivirus ML flags: no PowerShell/reg.exe/cmd tricks, no payload embedded in the
   installer, no self-delete. Strip/remap home paths out of binaries (`--remap-path-prefix`).
9. **Updates** (`.nd104update`) are signed with the author's private key, which is NOT in this repo. Forks need
   their own key (`nd104 update-make ...`) and must change the public key in `nd104-core/src/update.rs`, and the
   repository id in `nd104-core/src/release.rs` (where Studio looks for new versions).
10. **No personal data** in commits (Wi-Fi names, IPs, home paths, locations). The town list `cities.tsv` is public
    GeoNames data.
11. **Original content only.** No other companies' logos/names in new art; games must be original designs.

## Current state / where to pick up

- **Released:** 1.1.0 (Windows, Linux, macOS). Knob forwarding, WinUSB auto-install, fonts & graphics repair, GIF screen
  file picker + "put the teddy bear back". Unverified on real hardware: WinUSB auto-install on real Windows, the
  teddy-bear restore upload, the macOS build (never run on a real Mac).
- **In progress: "Tiny Town"**, an original isometric life-sim that runs on the keyboard screen with the PC off.
  - Game code: `wip/town-game/` (C, linked at 0x70410000 in external flash, uses the GIF screen's space, so the
    game and the GIF screen are either/or in Studio). No global variables; all state in `game_t`. Build:
    `python3 wip/town-game/tools/build.py`. Build rules: tables in `.rd` copied to RAM, reached via r9 (`-fPIC
    -msingle-pic-base -mpic-register=r9`), `-fno-jump-tables`, entry stubs save r4-r11+ip.
  - Screen side: `wip/screen-firmware-town/` (page VP_TOWN = 15, page id 0xEF, header check "TOWN" API 1).
  - Emulator test: `cargo run --release -p nd104-kbemu --example towntest -- <screen-fw.bin> <town.bin>`.
  - Art: `nd104-town` crate pre-renders isometric sprites on the PC (`cargo run -p nd104-town --example
    roompreview -- <dir>`).
  - Design: Studio = setup/launcher (create characters, families, houses, town, pick content packs), bakes all art
    and data, installs it; the keyboard only blits sprites and runs the simulation (needs, AI, pathing, time,
    jobs, aging, saves). Controls: knob + press + Calc for menus, arrow keys move a cursor, Enter = select.
  - Next steps: character sprites + animation, sprite pack format (palette/RLE, word-read decoder), device
    blitter (alpha, depth sort, dirty rects), Studio install of the game to 0x70410000, Rust builder `town` option.
- Other queued ideas: faster on-device Settings animation (move code to external flash); pet + fish tank art in
  external flash.

## How to work with the owner

Explain changes in plain language. Test in the emulator before anything touches a real keyboard. Do one or two
screens at a time and test them properly. Ask before flashing real hardware.

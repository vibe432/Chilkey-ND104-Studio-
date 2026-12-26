# ND104 Studio 1.0.14

Custom screens for the Chilkey ND104 keyboard's display. Windows, Linux (and macOS, built by GitHub Actions).

## Downloads

| Computer | File | Then |
|---|---|---|
| Windows 10 / 11 | `ND104-Studio-1.0.14-Windows.zip` | unzip, run **ND104 Studio Setup** |
| Linux (x86-64) | `ND104-Studio-1.0.14-Linux-x86_64.tar.gz` | unpack, follow `INSTALL-LINUX.txt` |
| Already installed? | `ND104-Studio-1.0.14-windows.nd104update` / `-linux.nd104update` | double-click it or drop it on the Studio window |
| Developers / AI | `ND104-Studio-1.0.14-Source-code.zip` | see `AI-HANDOFF-PROMPT.md` to keep building it with Claude Code |

## What's new since 1.0.13

- **GIF screen:** a Browse button, drop a file on the window, clearer warnings, and **"Put the teddy bear back"**
  restores Chilkey's original animation.
- **Engine always matches Studio:** after an update, Studio restarts an older background engine that was still
  running, and fixes the "start with my computer" entry on Windows.
- Includes 1.0.13: knob works on every screen, fonts & graphics repair, automatic WinUSB driver on Windows.

## Work in progress (in the source, not in the apps yet)

**Tiny Town**, an original isometric life-sim that runs on the keyboard's screen with the computer off. See
`wip/` and `CLAUDE.md`.

## Known gaps

Not yet confirmed on real hardware: the automatic WinUSB driver install on Windows, the teddy-bear restore, and the
macOS app (built and tested by GitHub's Macs, never tried by a person). If something goes wrong:
Studio -> Logs -> Save log file, and attach it to an Issue.

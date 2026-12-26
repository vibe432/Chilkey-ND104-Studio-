# Continue building ND104 Studio with Claude Code

This project was built with AI (Claude Code). You can keep building it the same way.

## Steps

1. Download the source: **Code -> Download ZIP** on GitHub (or `git clone`), and unzip it.
2. Install [Claude Code](https://claude.com/claude-code) and [Rust](https://rustup.rs).
3. Open a terminal **in the unzipped folder** (the one with `CLAUDE.md` in it) and run `claude`.
4. Paste the prompt below. Replace the last line with what you want to do.

## The prompt (copy everything in the box)

```text
You are continuing development of ND104 Studio, an open-source project: custom screen firmware plus a desktop
app (Rust/egui, Windows/macOS/Linux) for the Chilkey ND104 keyboard, which has a 320x172 screen and a knob.

Before changing anything:
1. Read CLAUDE.md completely. It has the folder map, build/test commands, the hardware facts and the safety rules.
   Then skim README.md, and docs/dev/ when you touch firmware.
2. Build and test so you know the starting point works:
     cd rust && cargo build --release && cargo test --release
   and the emulator end-to-end test:
     cargo run --release -p nd104-studio --example ci_e2e -- <some empty folder>
   Tell me what passed and what failed before going further.
3. Give me a short plain-language summary of how the project fits together (app, engine, screen firmware,
   keyboard firmware, emulator) and what's in progress (the "Tiny Town" game in wip/).

Rules while working:
- Follow every rule in CLAUDE.md. Most important: every screen feature gets its own tick box with its space cost;
  on-device features must work with the computer off; test firmware in the emulator first; NEVER flash keyboard
  firmware without kbcheck saying SAFE on that exact file AND my OK; ask me before flashing anything to my real
  keyboard; keep the Python and Rust firmware builders byte-identical.
- The screen's 160 KB patch area is almost full: say how many bytes a change costs and where the space comes from.
- Keep the app's existing look. Explain what you changed in plain words, and keep CLAUDE.md's "Current state"
  section up to date when something is finished.
- Keep my personal details (Wi-Fi names, IP addresses, home folder paths, location) out of the code and commits.

What I want to work on:
<describe your goal here, e.g. "finish the Tiny Town game's character sprites", "add a new screen that shows X",
"fix this bug: ...", or "just get it building on my Windows PC">
```

## Notes

- **Signed updates:** `.nd104update` files are signed with the original author's private key, which is not shared.
  If you publish your own builds, make your own key and change `PUBLIC_KEY_HEX` in
  `rust/crates/nd104-core/src/update.rs` (ask Claude to do it).
- **Safe to experiment:** the screen's update mode can't be overwritten, and Studio's *Firmware -> Restore official
  firmware* puts Chilkey's original back. Keyboard firmware is the risky part; that's what `kbcheck` and the
  emulator are for.
- Share fixes back with a pull request.

# Contributing

Bug reports, fixes and new screens are welcome. For a bug, open an issue and attach the file from
*Studio → Logs → Save log file*.

## Build and test

You need [Rust](https://rustup.rs). On Debian or Ubuntu, also install:

```sh
sudo apt install pkg-config libudev-dev libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev libxrandr-dev libxi-dev libgl1-mesa-dev
```

Then:

```sh
cd rust
cargo build --release -p nd104-engine -p nd104-studio    # programs land in rust/target/release/
cargo test --release -p nd104-core -p nd104-engine
```

The end-to-end test builds a screen firmware and runs it on the emulated keyboard. It needs `arm-none-eabi-gcc`:

```sh
cargo run --release -p nd104-studio --example ci_e2e -- /tmp/e2e
```

GitHub runs the same checks on Linux, Windows and macOS for every pull request.

## Where things are

| Folder | What's in it |
|---|---|
| `rust/crates/nd104-studio` | The desktop app |
| `rust/crates/nd104-engine` | The background program (`nd104`) that keeps the screen up to date |
| `rust/crates/nd104-core` | Keyboard protocol, firmware builder and installer, Spotify, weather, pet, fish tank, updates |
| `rust/crates/nd104-kbemu` | The keyboard and screen emulator, and the firmware safety check |
| `rust/crates/nd104-setup` | The Windows installer |
| `rust/crates/nd104-town`, `wip/` | Work in progress: the Tiny Town game |
| `firmware/` | The screen firmware patch (C) and Chilkey's official screen firmware |
| `keyboard-firmware/` | Chilkey's official keyboard firmware and the modified build |
| `udev/` | Linux device rules |
| `tools/` | Windows packaging script, pet art generator |
| `docs/dev/` | Notes on how the screen and keyboard firmware work |
| `docs/media/` | Pictures and GIFs for the README |
| `docs/releases/` | Release notes, one file per version |

## Before you send a pull request

- Read the "Rules that matter" section in [CLAUDE.md](CLAUDE.md). It applies to people as well as AI agents.
- **Test firmware in the emulator first.** Never flash keyboard firmware unless `kbcheck` says SAFE for that exact file.
- Don't commit built programs or archives (`.exe`, `.zip`, `.tar.gz`, `.nd104update`). They belong in
  [Releases](../../releases).
- Keep personal details out of commits: Wi-Fi names, IP addresses, home folder paths, locations.

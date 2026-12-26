<p align="center"><img src="docs/media/icon.png" width="120" alt=""></p>

<h1 align="center">Chilkey ND104 Studio</h1>

<p align="center">Custom screens, widgets and games for the <b>Chilkey ND104</b> keyboard's built-in display.<br>
Pick the screens you want, press <b>Apply</b>, done.</p>

<p align="center">
<a href="../../releases/latest"><b>Download</b></a> ·
<a href="#install">Install</a> ·
<a href="#first-steps">First steps</a> ·
<a href="#screens">Screens</a> ·
<a href="#known-issues">Known issues</a> ·
<a href="CONTRIBUTING.md">Contribute</a>
</p>

<p align="center"><img src="docs/media/hero.gif" width="640" alt="ND104 Studio on the keyboard's screen: clock faces, Spotify, weather, fish tank, pet, Blocks, Settings"></p>

> Independent community project, made with the blessing of the Chilkey team. Not an official Chilkey product.

## What it does

- **Builds your own screen firmware.** Choose the screens you want; the app builds the firmware and installs it.
- **Lets you try it first.** A built-in emulator runs every screen without a keyboard.
- **Works over cable or Bluetooth.** Installing firmware needs the USB cable. After that, screens update either way.
- **Has a lighting effects designer.** Make your own RGB effects and store them on the keyboard.
- **Can be undone.** *Firmware → Restore official firmware* puts Chilkey's original firmware back.

## Install

Get the file for your computer from the **[latest release](../../releases/latest)**:

| Computer | File to download | Then |
|---|---|---|
| **Windows** 10 / 11 | `ND104-Studio-<version>-Windows.zip` | Unzip the **whole** folder, run **ND104 Studio Setup** |
| **Linux** (x86-64) | `ND104-Studio-<version>-Linux-x86_64.tar.gz` | Unpack, follow the [Linux](#linux) step below, run `./nd104-studio` |
| **macOS** | `ND104-Studio-<version>-macOS.dmg`, when the release has one | Open it, drag **ND104 Studio** to Applications |
| **Already installed?** | the `.nd104update` file for your system | Double-click it, or drop it on the Studio window |

### Windows

- Windows may warn about an unknown publisher, because the app isn't signed with a paid certificate:
  *More info → Run anyway*.
- The first firmware install needs the WinUSB driver. Studio installs it for you and asks for admin permission once.
  If that fails, it shows the manual steps.

### Linux

Allow your user to talk to the keyboard. You only do this once, from the unpacked folder:

```sh
sudo cp udev/*.rules /etc/udev/rules.d/ && sudo udevadm control --reload && sudo udevadm trigger
```

Then install `dfu-util` from your package manager. Studio uses it to install firmware.

### macOS

The app isn't notarized by Apple. The first time, right-click **ND104 Studio → Open → Open**. If macOS says the app
"is damaged", run this once in Terminal:

```sh
xattr -dr com.apple.quarantine "/Applications/ND104 Studio.app"
```

Allow *Accessibility* and *Input Monitoring* if asked. The knob and typing on the Notes screen need them.

## First steps

1. **Plug in the USB cable** and open ND104 Studio.
2. **Screens page:** tick the screens you want and put them in order. The progress bar shows how much space is left.
3. **Press *Apply to keyboard*.** The first time, Studio may download a compiler (about 150 MB). If the screen doesn't
   enter update mode by itself, hold <kbd>Fn</kbd> + <kbd>F13</kbd> until it shows "DFU bootloader".
4. **Setup page:** choose your town for the weather, connect Spotify, and pair Bluetooth if you want to go cable-free.
5. **Turn the knob** to move between screens, and press it to use one.

**Knob modes.** With the custom keyboard firmware (*Firmware* page), press <kbd>Calculator</kbd> + knob together to
switch between *custom mode* (knob and calculator button control the screen) and *factory mode* (knob controls volume,
calculator button opens the calculator).

**If an install fails,** install again. The screen's update mode can't be overwritten.

## Screens

<p align="center"><img src="docs/media/screens-grid.png" alt="All the screens side by side"></p>

| Screen | What it does |
|---|---|
| **Clock** | 29 faces, from Nixie tubes to a lava lamp. Pick the ones you want to cycle through |
| **Spotify** | Song, album art, playlists, likes and search, controlled with the knob |
| **Weather · Radar** | Local weather, 7-day forecast and a live rain radar |
| **Pet** | A desk pet to feed and play with, plus games such as Blocks, Echo and Rock-Paper-Scissors |
| **Fish tank** | Breed fish, decorate the tank and run a fish shop |
| **System · Storage · Wi-Fi** | CPU, temperature, RAM, drives, signal and a speed test |
| **Pomodoro** | Focus timer; the screen flashes when it's break time |
| **Notes** | A checklist you type right on the keyboard |
| **Agenda · Notifications · Clipboard** | Your calendar, your computer's notifications, and copied text ready to paste |
| **Crypto · Moon · Typing stats** | Prices you follow, the moon phase, and your words per minute |
| **Dice** | D6, D20, coin flip, 8-ball, spin the bottle, random picker |
| **Visualizer** | Effects that follow your music |
| **Image · GIF** | Your own pictures and GIFs |
| **DVD screensaver** | The bouncing logo, with a corner-hitting game |
| **Settings** | Colours, lighting, connection and more, right on the keyboard |

<details><summary><b>See the clock faces</b></summary>

<p align="center"><img src="docs/media/clock-faces.gif" width="480" alt="The clock faces, one after another"></p>
<p align="center"><img src="docs/media/faces-grid.png" alt="All the clock faces"></p>
</details>

<details><summary><b>See more screens in motion</b></summary>

| | |
|:---:|:---:|
| <img src="docs/media/spotify.gif" width="400" alt="Spotify"><br>Spotify | <img src="docs/media/settings-accent.gif" width="400" alt="Settings"><br>Settings |
| <img src="docs/media/fish-tank.gif" width="400" alt="Fish tank"><br>Fish tank | <img src="docs/media/pet-blocks.gif" width="400" alt="Blocks"><br>Pet games: Blocks |
| <img src="docs/media/wifi-speedtest.gif" width="400" alt="Wi-Fi speed test"><br>Wi-Fi speed test | <img src="docs/media/visualizer.gif" width="400" alt="Visualizer"><br>Visualizer |
| <img src="docs/media/dice.gif" width="400" alt="Dice"><br>Dice | <img src="docs/media/dvd.gif" width="400" alt="DVD screensaver"><br>DVD screensaver |
</details>

<details><summary><b>See the desktop app</b></summary>

<p align="center"><img src="docs/media/studio/studio-screens.png" width="760" alt="The Screens page"></p>
<p align="center"><img src="docs/media/studio/studio-lighting-effects.png" width="760" alt="The lighting effects designer"></p>
<p align="center"><img src="docs/media/studio/studio-emulator.png" width="760" alt="The built-in emulator"></p>
</details>

## Known issues

- Development happens on Linux. The Windows and macOS builds have had little or no testing on real computers.
- Screen recording from inside the app needs work.
- The 2.4 GHz receiver doesn't carry live data. Weather, Spotify and similar screens need the cable or Bluetooth.

Something wrong? Open an [issue](../../issues) and attach the file from *Studio → Logs → Save log file*.

## For developers

| I want to... | Read |
|---|---|
| Build it, find my way around the code, send a change | [CONTRIBUTING.md](CONTRIBUTING.md) |
| Keep building it with Claude Code | [AI-HANDOFF-PROMPT.md](AI-HANDOFF-PROMPT.md) |
| Understand the hardware and firmware | [docs/dev/](docs/dev) |
| Publish a new version | [docs/RELEASING.md](docs/RELEASING.md) |
| See what changed in a version | [docs/releases/](docs/releases) |

## Credits

- The OpenTamagotchi open-source project, whose code was used heavily for the pet
- Built with [Claude Code](https://claude.com/claude-code)

## Support

Independent, free, made for fun. If you want to support it, check out the designs at
[www.vibe432.com](https://www.vibe432.com). T-shirts available.

## License

[MIT](LICENSE). Chilkey's firmware files, the fonts and the town list keep their own terms: see [NOTICE.md](NOTICE.md).

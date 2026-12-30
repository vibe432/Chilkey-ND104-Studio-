<p align="center"><img src="docs/media/icon.png" width="120" alt=""></p>

<h1 align="center">ND104 Studio</h1>

<p align="center">Custom screens, widgets and games for the <b>ND104</b> keyboard's built-in display.<br>
Pick the screens you want, press <b>Apply</b>, done.</p>

<p align="center">
<a href="../../releases/latest"><b>Download</b></a> ·
<a href="#install">Install</a> ·
<a href="#first-steps">First steps</a> ·
<a href="#find-your-way-around-the-app">The app</a> ·
<a href="#screens">Screens</a> ·
<a href="#something-not-working">Help</a> ·
<a href="CONTRIBUTING.md">Contribute</a>
</p>

<p align="center"><img src="docs/media/hero.gif" width="640" alt="ND104 Studio on the keyboard's screen: clock faces, Spotify, weather, fish tank, pet, Blocks, Settings"></p>

> Independent community project, made with the blessing of the keyboard's official team. Not an official product.

## What it does

- **Builds your own screen firmware.** Choose the screens you want; the app builds the firmware and installs it.
- **Lets you try it first.** A built-in emulator runs every screen without a keyboard.
- **Works over cable or Bluetooth.** Installing firmware needs the USB cable. After that, screens update either way.
- **Has a lighting effects designer.** Make your own RGB effects and store them on the keyboard.
- **Can be undone.** *Firmware → Restore official firmware* puts the original firmware back.

## Install

Get the file for your computer from the **[latest release](../../releases/latest)**:

| Computer | File to download | Then |
|---|---|---|
| **Windows** 10 / 11 | `ND104-Studio-<version>-Windows.zip` | Unzip the **whole** folder, run **ND104 Studio Setup** |
| **Linux** (x86-64) | `ND104-Studio-<version>-Linux-x86_64.tar.gz` | Unpack, run `./nd104-studio` |
| **macOS** | `ND104-Studio-<version>-macOS.dmg`, when the release has one | Open it, drag **ND104 Studio** to Applications |
| **Already installed?** | nothing, if your Studio has *Setup → Updates → Look for a new version* | Studio downloads new versions, you press **Install**. Older versions: get the `.nd104update` file for your system and double-click it, or drop it on the Studio window |

### Windows

- Windows may warn about an unknown publisher, because the app isn't signed with a paid certificate:
  *More info → Run anyway*.
- In the setup window, **Start the ND104 engine with Windows** is optional. The engine is a small background program for
  the screens that need data from your computer: see [the engine](#1-check-that-everything-is-connected).
- The first time you install firmware, Windows asks *"Do you want to allow this app to make changes?"*. Click **Yes**:
  it sets up the USB driver the keyboard needs, nothing to download. If you clicked No, press **Install USB driver** at
  the top of the Studio window. If that fails too, Studio shows the manual steps.

## First steps

### 1. Check that everything is connected

Plug in the USB cable and open ND104 Studio. It starts on the **Overview** page.

<p align="center"><img src="docs/media/studio/studio-overview.png" width="760" alt="The Overview page, with the connection lights marked 1 and the Start engine button marked 2"></p>

- **(1)** *Keyboard* and *Screen* should have a green dot.
- **(2)** The **engine** is optional, so *Engine not running* is fine. It's a small background program that sends data from
  your computer to the screens that need it: Weather, Radar, Spotify, Notifications, Agenda, Clipboard, Crypto, System,
  Storage, Wi-Fi and Visualizer. It also keeps the clock exact. If you use any of those, press **Start engine**, and
  **Start with my computer** to have it start by itself. You don't need it to install screens, or for Clock, Dice,
  Pomodoro, Typing stats and other screens that run on the keyboard.

The same three dots are always at the bottom left of the window.

### 2. Choose your screens and install them

Open the **Screens** page.

<p align="center"><img src="docs/media/studio/studio-screens.png" width="760" alt="The Screens page, with the list of screens marked 1, the space bars marked 2, the Apply button marked 3 and the live picture marked 4"></p>

- **(1)** Tick the screens you want. Drag the dots on the left to change their order. Click a name to see its options,
  such as the clock styles.
- **(2)** The bars show how much space is left. Each screen and clock style shows its size.
- **(3)** Press **Apply to keyboard** and keep the cable plugged in until it finishes. The first time, Studio may
  download a compiler (about 150 MB). To test without touching the keyboard, press **Try in emulator** instead.
- **(4)** This is a live picture of the keyboard's screen. The buttons under it change what the keyboard shows; they need
  the engine.

If the screen doesn't enter update mode by itself, hold <kbd>Fn</kbd> + <kbd>F13</kbd> until it shows "DFU bootloader".

**Your own GIF:** click **GIF** in the list, press **Browse...** to choose the file, then **Put it on the GIF screen**. You
don't need to press Apply for this if the GIF screen is already on the keyboard. **Put the teddy bear back** restores the
original animation.

### 3. Fill in the Setup page

Only do the parts you want:

- **Weather location:** type your town, press **Search**, and pick it from the list.
- **Spotify:** make a free app at [developer.spotify.com](https://developer.spotify.com/dashboard), add the Redirect URI
  shown on the page, paste the app's Client ID into Studio, and press **Log in to Spotify**.
- **Bluetooth:** press **Pair as Bluetooth 1**. Once it's paired, the screens keep updating without the cable.

### 4. Use it

**Turn the knob** to move between screens, and **press it** to use the one you're on.

**Optional: the screen-link firmware.** On the *Firmware* page, **Install the screen-link firmware** lets you change the
lighting, connection and sleep time from the keyboard's own Settings screen. It also adds two knob modes. Press
<kbd>Calculator</kbd> + knob together to switch between them:

| Mode | Knob | Calculator button |
|---|---|---|
| **Custom** | Controls the screen | Controls the screen |
| **Factory** | Changes the volume | Opens the calculator |

**Remapped the knob?** We recommend keeping the knob's original keys. If you gave it others, open the *Controls* page,
press the big **Read them from the keyboard** button, then **Apply to keyboard**. To set a key yourself, click its box
and turn the knob or press the key.

## Find your way around the app

| Page | Use it to |
|---|---|
| **Overview** | See if the keyboard and screen are connected, start the optional engine |
| **Setup** | Update Studio, pair Bluetooth, set the weather town, connect Spotify |
| **Screens** | Choose, order and set up screens, then install them |
| **Live view** | See the keyboard's screen on your computer, save a screenshot or a GIF |
| **Controls** | Choose which keys control the screens, if you remapped the knob |
| **Keyboard** | Change the lighting: effect, colour, brightness, speed |
| **Effects** | Design your own lighting effects |
| **Backups** | Go back to earlier settings, notes, pet and scores (saved automatically) |
| **Diagnostics** | Check what's working and what isn't |
| **Logs** | Save a log file to attach to a bug report |
| **Firmware** | Go back to the original firmware, repair fonts and graphics, install the screen-link firmware |
| **Emulator** | Try everything on a virtual keyboard |
| **Showcase** | See every screen and clock face on a virtual screen |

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

<details><summary><b>See the effects designer and the emulator</b></summary>

<p align="center"><img src="docs/media/studio/studio-lighting-effects.png" width="760" alt="The lighting effects designer"></p>
<p align="center"><img src="docs/media/studio/studio-emulator.png" width="760" alt="The built-in emulator"></p>
</details>

## Something not working?

| What you see | What to do |
|---|---|
| Weather, Spotify, notifications or other computer data doesn't update | These need the engine: *Overview* → **Start engine** |
| *Keyboard not found* | Use the USB cable. On Linux, also press *Diagnostics* → **Install device rules** |
| An install failed | Press **Apply to keyboard** again. The screen's update mode can't be overwritten, so you can always retry |
| *Too much to install* | Untick some screens or clock styles |
| Text or clock digits show as empty boxes | *Firmware* → **Repair fonts & graphics** (about 2 minutes) |
| You want the original screen back | *Firmware* → **Restore official firmware** |
| Something else | *Diagnostics* → **Run checks** |

Still stuck? Open an [issue](../../issues) and attach the file from *Logs → Save log file*.

### Known issues

- Development happens on Linux. The Windows and macOS builds have had little or no testing on real computers.
- Screen recording from inside the app needs work.
- The 2.4 GHz receiver doesn't carry live data. Weather, Spotify and similar screens need the cable or Bluetooth.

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

[MIT](LICENSE). The official firmware files, the fonts and the town list keep their own terms: see [NOTICE.md](NOTICE.md).

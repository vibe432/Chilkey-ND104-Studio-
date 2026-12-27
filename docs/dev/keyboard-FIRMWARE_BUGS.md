# Bugs and mismatches in Chilkey's ND104 keyboard firmware V3.0.14

Found by running Chilkey's original file (sha256 `634834e2…`) in the emulator, pressing every key,
combination and hold, and comparing with Chilkey's manual (https://chilkey.com/pages/nd104-keyboard_support_c)
and their VIA layout file. The tool that reproduces each finding is named, so anyone can re-run it.

## Real bugs

### 1. LShift + RShift + Backspace silently wipes your settings and keymap (high)
QMK's debug "Command" feature was left switched on. Holding both Shift keys turns many keys into commands.
Backspace runs "Clearing EEPROM": your VIA/Vial key remaps, lighting and modes are back to default after
the next power-off. There's no warning and no light; it's easy to hit while fixing a typo with Shift held.
Reproduce: `kbmagic3`.

### 2. LShift + RShift + a number / F-key makes the keyboard "go haywire" (high)
LShift + RShift + 1–9 or F1–F9 makes that layer the base layer. With layer 1 (the Fn layer) as base:

- The **arrows change the lighting** instead of moving.
- **] changes the effect**, **N toggles NKRO** and **Win locks the Win key**.
- **Z switches to Bluetooth**, which drops the USB connection.

LShift + RShift + 0 or ` undoes it, and so does a power-off. But anything those keys changed meanwhile
(NKRO, Win lock, Bluetooth mode...) is saved and stays after the power-off. Reproduce: `kbmagic2`.

### 3. LShift + RShift + Esc also enters update mode (medium)
Not just B: Esc does too (QMK's "bootloader alt" key). The keyboard then stops typing until it's
updated or 3 minutes pass. Easy to trigger by accident. Reproduce: `kbmagic`.

Other Command keys only print debug text: E, S, V, D, X, K, M, and C (opens a console). N toggles NKRO.

**Fix for 1–3:** build without `COMMAND_ENABLE`, or change `IS_COMMAND()`. Keep the update-mode combo
some other way (the toolbox's "Enter DFU" already works over USB).

### 4. Fn + Enter ("LCD enter") also toggles the calculator (medium)
In the custom-keycode handler (0x24f0c), the `LCD_ENTER` case has no `break`. After sending "enter" (`03`)
to the screen it falls into the `LCD_CALC` case and sends `a0`, so the calculator opens or closes every time.
Fixed by the 14-byte patch `lcd-enter-fix` (`mods/VN001_V3.0.14_lcd-enter-fix.bin`, passes kbcheck).
Reproduce: `kbfn --only 3,12` and `kbtxwho`.

### 5. Settings flash is rewritten even when nothing changed (low)
Fn + Up at full brightness, or Fn + [ at full saturation, still rewrites the saved-settings record. Every
deep sleep also rewrites the Bluetooth pairing block (0x778c4…). It's extra flash wear, not
dangerous in normal use. Reproduce: `kbfn` ("eeprom: 20 writes" with no value change).

### 6. Debug output left on (low)
The firmware prints constantly on its debug UART ("processed:", battery reads, every RGB change). It costs
CPU time and power on battery. Version strings disagree: the header says `MINOR V1.0.1`, the log says
`VERSION: V1.0.0`. Typo `rghlight_config.mode`.

## Firmware doesn't do what the manual says

| Manual says | Firmware does | Check |
|---|---|---|
| Factory reset: hold Space + Backspace **3–5 s** | needs **5.5 s**; even a 5 s hold does nothing (timer starts ~0.5 s late, limit 4999 ms) | `kbreset`, `kbmodcheck` |
| Deep sleep: hold Fn + Caps **5–8 s** | after **3.0 s** | `kbholds`, `kbsleep` |
| Deep sleep: "plugging in a USB cable wakes the keyboard" | USB isn't armed as a wake source (only key rows PA0–6, PB8 and knob PB13). Plugging in doesn't wake it | `kbsleep --usb` |
| Auto sleep (10 min on battery): "the connection stays active" | it's a full power-down; on a key press the keyboard restarts, so Bluetooth has to reconnect | `kbpower` |
| "When connected via USB, the keyboard automatically prioritizes USB mode" | only at power-on. Plugging in while on Bluetooth/2.4G keeps it wireless (typing doesn't reach USB) until Fn + Space | `kbmanual2` |
| Fn + Right Shift + P / ; changes the light-bar colour | ignored on light-bar effects 6–14, which includes the default effect 6; works from effect 15 | `kbfn2` |
| Fn + Right Shift + L: "default startup lighting effect off/on" | saves a flag (0x70007 bit 2), but the keyboard's own lighting at start-up looks identical; probably affects Windows Dynamic Lighting | `kbstartup` |

Verified to match the manual (no problem): every short Fn combination, Bluetooth/2.4G pairing holds
(3 s, Z/X/C flash green, V flashes purple), Fn + Q / W (3 s), Fn + Backspace battery display, Fn + M
charging light (Fn breathes green while charging), no sleep on USB power, auto sleep after exactly 10 min on
battery, knob = volume, knob press = mute.

## Not Chilkey's fault (found along the way)
- The modded screen firmware (`~/nd104/firmware/build/ND104_SCREEN_custom.bin`) shows no visible change on the
  first Fn + PgUp / Fn + knob page step; Chilkey's official screen firmware switches straight away.
- Emulator problems fixed today:
  - The knob press was on the wrong matrix position (r7c15 instead of r6c9).
  - The screen backlight and screen restart weren't modelled.
  - The battery was mis-scaled (always read as empty).
  - The charger pin wasn't modelled.
  - Deep sleep restarted instantly instead of staying off.
  - Data-flash reads came back one byte late, so the stock firmware rejected its saved settings and
    factory-reset at every emulated power-on (fixed Dec 10: settings now survive power cycles like on the
    real keyboard; the LShift + RShift + Backspace wipe was re-checked with the fix and is real).

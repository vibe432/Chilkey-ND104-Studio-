# ND104 screen firmware notes (MCU V1.2.2, 12h/°F build)

Files (verified against community SHA256SUMS):
- ND104_SCREEN_MCU_CF_320_172_V1.0.0_20260305.bin  sha256 76f555d6...2282000  (program, loads at 0x8000)
- ND104_SCREEN_UI_320_172_V1.0.0_20251230.bin      sha256 e99a6c16...42d6cf   (LVGL assets, flashed at 0x70080000)
Source zip: ~/Desktop/Screen Firmware with 12-hour time format and Fahrenheit support-*.zip

Chip: U-BEST UB32F341S (ARM Cortex-M, RTX + LVGL 8). Vector table at file offset 0, SP 0x2000C708, reset 0x81BD.
Bootloader lives below 0x8000 and is not part of the MCU file.

Flashing (community gist borrougagnou/ab98c68c...): Fn+F13 -> DFU 5542:1000
  dfu-util -a 0 -d 5542:1000 -s 0x8000 -D <MCU.bin>
  dfu-util -a 0 -d 5542:1000 -s 0x70080000:leave -D <UI.bin>   (get_status error at end is expected)

## Command handler (frames: A5 cmd 00 len payload... checksum=~sum)
Dispatcher 0x40FD0; checksum fn 0x40E10; reply fn 0x40F80 (status FE=ok, FC=rejected, FD=bad).
Jump table at 0x41062: cmd 0x31..0x41 (index = cmd-0x31), 0x41446 = reject.
  0x31 -> 0x41088   reads 0x2000C02B, calls 0x414A0
  0x32 -> 0x41138
  0x34 -> 0x411FE   reset (len 2)
  0x35 -> 0x41242   keyboard status, 22..24 bytes -> 0x20003868
                    (+0xE battery 0..109 -> 11 icons, +0xF connection/charge, +0x17 bit0 caps-lock icon)
  0x38 -> 0x4126A   time (len 10)
  0x39 -> 0x41302   menu buttons (len 2)
  0x3A -> 0x410D2   len 3, forwards 0x55-prefixed data via 0x20003864 (needs uptime > 2 s)
  0x41 -> 0x41114   len 1, check 0x40EF8 (A5 41 xx 01) - likely DFU entry: DO NOT BREAK
  0xFE (outside table, 0x410A0) weather, len 8 -> 0x2000397C, then 0x1AA60
  0x3B..0x40 currently rejected: free command numbers for a custom widget command.
Brightness level 0x20003990 (1..10, x10 -> 0x2153C).

## Pages (from asset names)
clock (dg/sg digit images), weather (weather_*), calculator (cal_*), typing visualiser
(key_*, typewriting_bg), uploaded image/GIF (static.jpg). Page dots: page0..3.
Status icons: battery power0-10, charge0-10, bluetooth, numlock, Uppercase/Lowercase.

## Memory map (armlink scatter table at 0x5592C)
RW  0x20002000-0x20002B08 (compressed in flash), ZI 0x20000008-0x20001130, ZI 0x20002B08-0x2000C708 (stacks; SP 0x2000C708)
PSRAM RW 0x80000000-0x80001500, ZI 0x80001500-0x801EA9A4. UI assets memory-mapped at 0x70080000.
0x20001130-0x20001FFF: inside IRAM1 but never referenced -> planned home for widget text (0x20001C00..).

## GUI (GUI Guider style, lv_ui struct at 0x20002000)
Screen table 0x4FF00: (screen ptr slot, setup fn): ui+0x0C 0x434E0, ui+0x48 0x43C1C (weather), ui+0x130 0x41E04,
ui+0x13C 0x41EC8, ui+0xCC 0x41620, ui+0x70 0x42C84, ui+0xA0 0x4257C, ui+0x108 0x41F80.
Screens created once (0x48132: setup only if slot NULL), loaded with lv_scr_load 0x358A4; never deleted.
10 ms GUI timer (0x11262 -> lv_timer_create(0x401A5,10)) calls 0x402A0, 0x3F8F8, 0x3FC34 (bl at 0x4026E).
0x3FC34: status bar + weather refresh; weather part runs when lv_scr_act()==ui+0x48 (branch 0x3FD4E).
Weather setup 0x43C1C..0x440BA objects (parent ui+0x48):
  label +0x50 (102,58) 216x58 font 0x50D64 (current temp) | img +0x54 (257,14) | img +0x58 (259,152)
  label +0x5C (112,123) 187x18 (min/max) | label +0x60 (10,17) 100x20 | img +0x64 (6,44) 101x101 weather icon
  img +0x68 (245,14) | label +0x6C (261,19) 33x11
Weather icon table 0x555F8: 0 sun,1 mostly_cloudy,2 sun_cloudy,3 cloudy,4 rain,5 snow,6 night,7 cloudy_at_night,8 fog,9 thunder.

## LVGL functions
lv_label_create 0x2BDD0, lv_label_set_text 0x2D460, lv_label_set_text_fmt 0x2D614, lv_label_set_long_mode 0x2D324,
lv_img_create 0x2A34C, lv_img_set_src 0x2B588, lv_img_get_src 0x2B258, lv_obj_set_pos 0x34800, lv_obj_set_size 0x34A20,
style setters 0x34E54..0x34F54 (text_color 0x34F14, text_font 0x34F24, text_opa 0x34F54, text_align 0x34F04),
lv_color_hex 0x246A0, lv_scr_act 0x35898, lv_scr_load 0x358A4, strcmp 0x84B8, memcpy 0x83F6, memcmp 0x84D4.
Fonts (lv_font_t, 24 bytes each): Bold12 0x50D04, Thin18 0x50D1C, Thin38 0x50D34, N125 0x50D4C, N65 0x50D64,
N69 0x50D7C, N82 0x50D94, Regular17 0x50DAC, Regular21 0x50DC4. Regular17/21 cover U+0020-U+007F (4 bpp).

## Dispatcher register state at jump-table targets
r4=&cmd byte, r5=frame start (A5), r6=payload len, r1=payload ptr (r5+4), r7=0, r8=0x2000C028,
status byte at [sp,#0x26] (set 0xFE for OK); common tail at 0x41262 (cmp r7,#0; bne 0x4144C; b 0x40FEE).

## Verified on hardware (2026-12-05)
Keyboard relays any cmd to the screen: cmd 0x3B -> reply "1c 02 .. a5 3b 00 02 fc 00 c6" (rejected), time -> "fe" (ok).
PC->keyboard frames are 32 bytes: payload max 19 bytes per frame.

## Flashing lessons (2026-12-05)
- An undisturbed program flash (erase + write 0x8000..) takes ~4 s.
- NEVER run dfu-util -l (or anything else touching 5542:1000) while a flash is in progress:
  doing so stalled a flash until the bootloader's 3-minute timeout cut it off mid-write.
- A half-written program crash-loops (screen black/flickering, no USB device), but holding Fn+F13
  still reaches the bootloader (it handles the combo itself). Recovery = flash_screen.sh official.
- Bootloader shows "DFU bootloader mode v1.4" on the screen while in update mode.

## Status (2026-12-05, evening)
- Patched firmware v2 (Spotify-style weather + now playing) is flashed and running.
  Build: firmware/build_patch.py -> build/ND104_SCREEN_MCU_CF_V1.2.2_nowplaying.bin; flash: firmware/flash_screen.sh patched.
- The image must end on a 256-byte boundary: a ragged final block (585 B) failed with
  "Error during download get_status" at 97 % and left the screen crash-looping.
- Style setter wrappers (LVGL 8.3 prop ids): bg_color 0x34E34 (32), bg_grad_dir 0x34E44 (35), bg_opa 0x34E54 (33),
  border_width 0x34E64 (50), img_opa 0x34E84 (70), opa 0x34E94 (96), pad_bottom 0x34EA4 (17), pad_left 0x34EB4 (18),
  pad_right 0x34EC4 (19), pad_top 0x34ED4 (16), radius 0x34EE4 (11), shadow_width 0x34EF4 (64), text_align 0x34F04 (91),
  text_color 0x34F14 (85), text_font 0x34F24 (87), letter_space 0x34F34 (88), line_space 0x34F44 (89), text_opa 0x34F54 (86).
  Generic lv_obj_set_local_style_prop(obj, prop, value, selector) = 0x347D8. lv_obj_create = 0x2F408.
  No lv_img_set_zoom in this build. Weather screen default bg #FFFFD0.
- Date string shared by all pages: 0x20003810 (weather label ui+0x60).
- Protocol op 04 = playing, pos (s, BE16), dur (s, BE16); screen advances position itself (10 ms tick).

## v3 (2026-12-05): separate Spotify page, weather page untouched
Page cycle: stock counter 0x200036AD (0 clock, 1 weather, 2 image, 3 gif; table entry 4 = upload screen).
Key handler 0x20C14(key) called only from 0x20D9A: keys 0x12/0x13 next ((n+1)&3), 0x11/0x14 prev ((n-1)&3),
0x53 upload screen. Guard at 0x20C1E: ignore when [0x20002000]!=0 && [0x2000C13D]==0.
Page switch fn 0x480F4(index 0..7) -> table 0x4FF00; lv_scr_act 0x35898, lv_scr_load 0x358A4.
Patch hooks: 0x20D9A bl->nw_key, 0x4026E bl->nw_tick, TBH[0x3B]->nw_cmd_stub. Own screen = lv_obj_create(NULL).

## v4 (2026-12-05): dark mode for all stock pages
lv_color_hex exists as 8 identical copies (one per GUI Guider file): 0x245DC 0x245F8 0x24614 0x24630 0x2464C
0x24668 0x24684 0x246A0, 30 call sites total, all constant colours. Each copy's first insn (mov.w r1,#0xF800,
4ff47841) is replaced by B.W nw_color, which remaps: FFFFD0->121212, 5C5C5C->F5F5F5, 626161->E8E8E8,
787777->A7A7A7, 000000->FFFFFF, 0B0B0B->F0F0F0, C0C0C0->4A4A4A; accents FF7800/FF0027/2195F6 and darks
15171A/282B30/2F3237 unchanged. UI assets: 88 LVGL images, all CF 5 (RGB565+A8); 65 JPEGs = default GIF
(dg00-21, teddy bear), boot animation (sg00-41), default picture (static.jpg). Extracted in firmware/ui_extract/.

## v5 (2026-12-05): forecast page + pop-up return fix
Page cycle: clock -> weather -> FORECAST -> NOW PLAYING -> image -> gif. nw_t is 0x3A8 bytes at 0x20001C00.
Pop-ups (volume etc.): 0x48004(slot, save) shows table screen, saves page|0x80 in 0x200036AE, sets 0x200036AD,
timestamps 0x200037D6/0x200037D8; ~2 s later 0x48004(NULL) restores via bl 0x480F4 at 0x4804E.
0x45676 also re-shows the current page. Both bl sites -> nw_resume(page): stock switch, then our page if NW->home set.
Start-up page: 0x480F4 / 0x48004 note page | popup << 8 in 0x200037D6; after 2 s 0x40272 saves it in the settings
(byte 0xF, sector 0x7F000). Sleep (command 0x32 02) ends in a reset with 0xAA55AA55 left at 0x20000004, and start-up
(0x11144) then shows the saved page. bl 0x1A8DC there -> nw_boot_page: always the clock (page 4, upload, is kept).
After a sleep 0x2000C13D is already 1, so page keys count at once, also ones queued (0x2000BF14) while starting: a
button pin that reads low for a few ms (button 1 = previous page, 0x40041800 pin 9) moved the clock to the last page.
nw_key drops every key in the first 3 s. Reproduced in the emulator (ci_e2e "sleep"); not measured on a real board.
After a deep sleep the keyboard sends 0x32 00 (on, with the start-up animation) ~130 ms after its first sign of life; after
a light sleep 0x31, then 0x32 01 (on, no animation). Arriving before LVGL has a screen, the stock handler (0x41138) calls
lv_obj_invalidate(NULL) at 0x3FC2E: endless loop (0x32FAC), black screen until the task watchdog restarts it (~13 s stock,
~20 s ours in the emulator), and that restart skips the animation. bl 0x49164 at 0x41144 -> nw_power_cmd waits until
0x20000004 is 0 (start-up over). Reproduced in the emulator (ci_e2e "sleep"); not measured on a real board.
Protocol op 05 forecast day (icon, hi s16, lo s16, precip %, name<=5), op 06 commit; text field 2 = location.
flash_screen.sh: don't pipe dfu-suffix into grep -q under pipefail (SIGPIPE -> false "bad DFU suffix").

## v6 (2026-12-05): forecast strip on weather page, album art, diagnostics
- nw_t moved to 0x20001800 (limit 0x800; currently 0x3B8 bytes). Forecast page removed; strip lives on the
  stock weather screen (nw_setup_hook at 0x440B0 re-lays out date/icon/temp/minmax/dots).
- lv_mem_alloc 0x2D960, lv_mem_realloc 0x2DC80, lv_mem_free 0x2DC24; LVGL heap = 1 MB TLSF at 0x800A2C04 (PSRAM).
- lv_img_create 0x2A34C, lv_img_set_src 0x2B588 (lv_img_dsc_t: header cf|w<<10|h<<21, data_size, data).
- Album art: 120x120 RGB565 LE, double-buffered in LVGL heap; ops 07/08/09/0A; op 0B = query.
- Link speeds: keyboard path 10.3 ms/msg with reply (19-byte payload); screen USB 2.1 ms/msg (51-byte payload).
- SCREEN USB FRAMING: send bare "A5 3B 00 len payload chk" padded to 64. The screen parses a frame at EVERY
  0xA5 in the packet, so no 0xA5 may follow the leading one (no 1C header; scrub 0xA5 from data, offsets, chk).
- Key code mapping (0x20D00..): btn1 press 0x11 prev page, btn2 press 0x12 next page, btn5 turn 0x13/0x14,
  btn6 press 0x53 (ring pop-up ui+0xCC), long-press variants 0x1B,0x0B,0x09,0x02,0x03, btn3 0x0A, btn4 0x08.

## v8 (2026-12-05, built, NOT flashed yet): system + storage pages, icon install
- Unit/clock flags: 0x2000382E (1=°F), 0x2000382F (1=12h), set at 0x11126 (22 bytes, build option).
- Page list: Now playing (1), System (2), Storage (3), each optional (NW_SPOTIFY/NW_SYSTEM/NW_STORAGE).
- Ops 0D system stats, 0E/0F drives. nw_t = 0x604 bytes at 0x20001800.
- UI file: last 16 bytes ("signature.bin") are just a DFU suffix. Same-size icon replacement keeps the
  layout byte-identical; app/uiassets.build_ui + flasher.flash_ui (0x70080000, ~1 min, get_status at end OK).

## 2026-12-06: performance findings, reverted to v7 layout
- Screen restarts were the firmware's task watchdog ('CONSOLE' task). Most likely cause: patch variables in
  internal RAM 0x20001800+ overlapped firmware data once nw_t grew past ~0x430 bytes. Fix kept: nw_t lives in
  PSRAM at 0x801F0000; restart detected by uptime (0x20002B0C, ms) going back > 2 s. Internal RAM is wiped on
  every restart; PSRAM above 0x801EA9A4 survives (flight recorder at 0x801FFF00 used for diagnosis).
- Rendering: every change on a page costs a full-page refresh (~0.9 s on a ~40-object page, ~0.3 s for stock
  weather). Cost scales with object count, not radius or text. lv_obj_set_pos/size trigger relayout.
  Lean rewrite (pictures for buttons/icons, chart as one image) is in build/nowplaying_patch_v16_lean.c.
- User preferred the v7 look and asked to drop System/Storage; current source = v7 + PSRAM move.
- Screen-link queries: 0x80+37 = 0xA5 cannot be sent on the screen USB link (frame marker).
- The user switches pages with the knob (Fn alone does nothing).

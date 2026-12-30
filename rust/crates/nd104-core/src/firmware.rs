//! Custom screen firmware: build it from the official file (needs the ARM GCC compiler, which the app
//! downloads on Windows/macOS) and install it with dfu-util. Same patch points and checks as
//! firmware/build_patch.py: the official file is verified, every original instruction is checked
//! before it is changed, the image is padded to 256 bytes and gets a fresh DFU suffix CRC.
use crate::config::FirmwareOptions;
use crate::paths;
use sha2::Digest;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use crate::proc::command as cmd_new;

pub const OFFICIAL_SHA256: &str = "76f555d65e3f9604112684eebf3df564e6ca4f00df8a55af3c2ad8ee32282000";
pub const OFFICIAL_NAME: &str = "ND104_SCREEN_MCU_CF_320_172_V1.0.0_20260305.bin";
const BASE: u32 = 0x8000;
pub const PATCH_ADDR: u32 = 0x56000;
pub const SETTINGS_SECTOR: u32 = 0x7F000;
pub const CODE_BUDGET: u32 = SETTINGS_SECTOR - 0x1000 - PATCH_ADDR;
const JT_BASE: u32 = 0x41066;
const COLOR_HEX_COPIES: [u32; 8] = [0x245DC, 0x245F8, 0x24614, 0x24630, 0x2464C, 0x24668, 0x24684, 0x246A0];
const MOVW_R1_F800: [u8; 4] = [0x4f, 0xf4, 0x78, 0x41];
const FLAGS_AT: u32 = 0x11126;

// The patch sources travel inside the program (single source of truth: ../firmware in the project).
const PATCH_C: &str = include_str!("../../../../firmware/nowplaying_patch.c");
const ASSETS_H: &str = include_str!("../../../../firmware/assets.h");
const PATCH_LD: &str = include_str!("../../../../firmware/patch.ld");
/// EMULATOR ONLY ("no limits", for showing everything at once): the command hooks stay at 0x56000 (the 16-bit jump
/// table reaches only 128 KB), the rest goes from 0x80000 up: flash only the emulator has (the real chip ends at
/// 0x80000; its settings sectors 0x7E000-0x7FFFF stay free). Such a file is refused by `flash`.
const UNLIMITED_LD: &str = "MEMORY { PATCH (rx) : ORIGIN = 0x56000, LENGTH = 0x28000\n         EXTRA (rx) : ORIGIN = 0x80000, LENGTH = 0x78000 }\n\
SECTIONS\n{\n    .text : { KEEP(*(.text.stub)) KEEP(*(.text.stub3a)) KEEP(*(.text.stub3d)) } > PATCH\n\
    .text2 : { *(.text*) *(.rodata*) } > EXTRA\n    /DISCARD/ : { *(.data*) *(.bss*) *(.ARM.*) *(.comment) }\n}\n";
/// The biggest file the REAL screen takes: up to its settings sectors.
pub const REAL_MAX_FILE: usize = (SETTINGS_SECTOR - 0x1000 - BASE) as usize + 16;

#[derive(Debug, thiserror::Error)]
pub enum BuildError {
    #[error("not the supported firmware: expected the official {OFFICIAL_NAME} (screen V1.2.2)")]
    WrongFile,
    #[error("the ARM compiler is not installed yet (ND104 Studio downloads it on first build)")]
    NoCompiler,
    #[error("compiler failed:\n{0}")]
    Compile(String),
    #[error("{0}")]
    Check(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub fn is_official(path: &Path) -> bool {
    std::fs::read(path).map(|b| hex(&sha2::Sha256::digest(&b)) == OFFICIAL_SHA256).unwrap_or(false)
}

fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }

/// The official file kept by ND104 Studio after you add it once.
pub fn stored_official() -> PathBuf { paths::config_dir().join("firmware").join(OFFICIAL_NAME) }

// ---------------------------------------------------------------- Thumb-2 encoders
fn branch(src: u32, dst: u32, link: bool) -> Result<[u8; 4], BuildError> {
    let off = dst as i64 - (src as i64 + 4);
    if !(-(1 << 24)..(1 << 24)).contains(&off) || off & 1 != 0 {
        return Err(BuildError::Check("branch out of range".into()));
    }
    let off = off as u32;
    let s = (off >> 24) & 1;
    let (i1, i2) = ((off >> 23) & 1, (off >> 22) & 1);
    let (j1, j2) = ((!i1 ^ s) & 1, (!i2 ^ s) & 1);
    let hw1 = 0xF000 | (s << 10) | ((off >> 12) & 0x3FF);
    let hw2 = if link { 0xD000 } else { 0x9000 } | (j1 << 13) | (j2 << 11) | ((off >> 1) & 0x7FF);
    let mut out = [0u8; 4];
    out[..2].copy_from_slice(&(hw1 as u16).to_le_bytes());
    out[2..].copy_from_slice(&(hw2 as u16).to_le_bytes());
    Ok(out)
}
pub fn thumb_bl(src: u32, dst: u32) -> Result<[u8; 4], BuildError> { branch(src, dst, true) }
fn thumb_b_w(src: u32, dst: u32) -> Result<[u8; 4], BuildError> { branch(src, dst, false) }

fn flags_stock() -> Vec<u8> {
    let mut v = vec![0x43, 0xf6, 0x2e, 0x00, 0xc2, 0xf2, 0x00, 0x00, 0x01, 0x21, 0x01, 0x70];
    v.extend([0x43, 0xf6, 0x2f, 0x00, 0xc2, 0xf2, 0x00, 0x00, 0x01, 0x70]);
    v
}

fn flags_code(unit_f: bool, clock_12: bool) -> Vec<u8> {
    let mut v = vec![0x43, 0xf6, 0x2e, 0x00, 0xc2, 0xf2, 0x00, 0x00];
    v.extend([unit_f as u8, 0x21, 0x01, 0x70, 0x01, 0x30, clock_12 as u8, 0x21, 0x01, 0x70, 0x01, 0x21, 0x00, 0xbf]);
    v
}

// ---------------------------------------------------------------- compiler
pub const TOOLCHAIN_VERSION: &str = "13.3.rel1";

pub fn toolchain_dir() -> PathBuf { paths::config_dir().join("toolchain") }

/// The programs gcc starts itself. Without them it can't build anything ("cannot execute 'cc1'").
const GCC_PARTS: [&str; 2] = ["cc1", "collect2"];

/// What each gcc said about its parts: their paths, or None when one is missing. Studio asks on every frame it draws,
/// so gcc is started once per copy; `ensure_tools` forgets the answers.
static GCC_CHECKED: Mutex<BTreeMap<PathBuf, Option<Vec<PathBuf>>>> = Mutex::new(BTreeMap::new());

/// Where gcc finds one of its own programs. It answers with the bare name when it can't find it.
fn gcc_part(gcc: &Path, name: &str) -> Option<PathBuf> {
    let out = cmd_new(gcc).arg(format!("-print-prog-name={name}")).output().ok()?;
    let p = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    (out.status.success() && p.is_absolute()).then_some(p)
}

/// Is this gcc complete? An interrupted unpack or an antivirus can leave gcc without the programs it starts.
fn gcc_complete(gcc: &Path) -> bool {
    let mut known = GCC_CHECKED.lock().unwrap();
    let parts = known.entry(gcc.to_path_buf()).or_insert_with(|| GCC_PARTS.iter().map(|n| gcc_part(gcc, n)).collect());
    parts.as_ref().is_some_and(|v| v.iter().all(|p| p.is_file()))
}

/// arm-none-eabi-gcc: on PATH, or the copy ND104 Studio downloaded. Incomplete copies don't count.
pub fn find_gcc() -> Option<PathBuf> {
    let exe = if cfg!(windows) { "arm-none-eabi-gcc.exe" } else { "arm-none-eabi-gcc" };
    let path = std::env::var_os("PATH").unwrap_or_default();
    let on_path = std::env::split_paths(&path).map(|d| d.join(exe)).find(|p| p.is_file() && gcc_complete(p));
    on_path.or_else(|| {
        std::fs::read_dir(toolchain_dir()).ok()?.flatten().map(|e| e.path().join("bin").join(exe)).find(|p| p.is_file() && gcc_complete(p))
    })
}

/// Official Arm GNU Toolchain download for this computer.
pub fn toolchain_url() -> Option<&'static str> {
    const U: &str = "https://developer.arm.com/-/media/Files/downloads/gnu/13.3.rel1/binrel/";
    let _ = U;
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("https://developer.arm.com/-/media/Files/downloads/gnu/13.3.rel1/binrel/arm-gnu-toolchain-13.3.rel1-x86_64-arm-none-eabi.tar.xz")
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        Some("https://developer.arm.com/-/media/Files/downloads/gnu/13.3.rel1/binrel/arm-gnu-toolchain-13.3.rel1-aarch64-arm-none-eabi.tar.xz")
    } else if cfg!(target_os = "windows") {
        Some("https://developer.arm.com/-/media/Files/downloads/gnu/13.3.rel1/binrel/arm-gnu-toolchain-13.3.rel1-mingw-w64-i686-arm-none-eabi.zip")
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("https://developer.arm.com/-/media/Files/downloads/gnu/13.3.rel1/binrel/arm-gnu-toolchain-13.3.rel1-darwin-arm64-arm-none-eabi.tar.xz")
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Some("https://developer.arm.com/-/media/Files/downloads/gnu/13.3.rel1/binrel/arm-gnu-toolchain-13.3.rel1-darwin-x86_64-arm-none-eabi.tar.xz")
    } else { None }
}

// ---------------------------------------------------------------- build
pub struct Built { pub file: PathBuf, pub patch_bytes: usize, pub size: usize, pub sha256: String }

fn order_define(o: &FirmwareOptions) -> String {
    o.order.iter().filter_map(|k| crate::config::ORDER_CODES.iter().find(|c| c.0 == k)).map(|c| c.1.to_string()).collect::<Vec<_>>().join(",")
}

fn defines(o: &FirmwareOptions) -> Vec<(String, u32)> {
    let f = |k: &str| o.on(k) as u32;
    vec![
        ("NW_SPOTIFY".into(), f("spotify")), ("NW_FORECAST".into(), f("forecast")), ("NW_SYSTEM".into(), f("system")),
        ("NW_STORAGE".into(), 0), ("NW_UNIT_F".into(), (o.units == "F") as u32), ("NW_HIDE_VOLUME".into(), f("hide_volume")),
        ("NW_POMODORO".into(), f("pomodoro")), ("NW_WIFI".into(), f("wifi")), ("NW_NOTES".into(), f("notes")),
        ("NW_DRIVES".into(), f("drives")), ("NW_PET".into(), f("pet")), ("NW_TANK".into(), f("tank")), ("NW_RADAR".into(), f("radar")), ("NW_SETTINGS".into(), f("settings")), ("NW_DVD".into(), f("dvd")),
        ("NW_APP_MASK".into(), crate::config::APP_KEYS.iter().enumerate().map(|(i, k)| (o.on(k) as u32) << i).sum()),
        ("NW_VIZ".into(), o.on("app_visualizer") as u32),
        ("NW_LIGHT".into(), (o.theme == "light") as u32),
        ("NW_STOCK".into(), f("clock_page") | f("weather_page") << 1 | f("image_page") << 2 | f("gif_page") << 3),
        // clock styles: the same numbers as build_patch.py (Classic always; the start style by its place in the list)
        ("NW_CLK_MASK".into(), 1 | crate::config::CLOCK_STYLES.iter().enumerate().skip(1).filter(|(_, k)| !crate::config::REMOVED_STYLES.contains(k)).map(|(i, k)| (o.on(&format!("clock_{k}")) as u32) << i).sum::<u32>()),
        ("NW_CLK_DEFAULT".into(), crate::config::CLOCK_STYLES.iter().position(|k| *k == o.clock_style && !crate::config::REMOVED_STYLES.contains(k)).unwrap_or(0) as u32),
    ]
}

/// Compile the patch in a private temporary folder. Returns (binary, symbols).
pub fn compile(o: &FirmwareOptions) -> Result<(Vec<u8>, std::collections::HashMap<String, u32>), BuildError> { compile_ld(o, PATCH_LD) }

fn compile_ld(o: &FirmwareOptions, ld: &str) -> Result<(Vec<u8>, std::collections::HashMap<String, u32>), BuildError> {
    let gcc = find_gcc().ok_or(BuildError::NoCompiler)?;
    let bin = gcc.parent().unwrap();
    let tool = |n: &str| bin.join(if cfg!(windows) { format!("arm-none-eabi-{n}.exe") } else { format!("arm-none-eabi-{n}") });
    let work = std::env::temp_dir().join(format!("nd104-build-{}-{}", std::process::id(), rand::random::<u32>()));
    std::fs::create_dir_all(&work)?;
    struct Cleanup(PathBuf);
    impl Drop for Cleanup { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
    let _c = Cleanup(work.clone());
    std::fs::write(work.join("nowplaying_patch.c"), PATCH_C)?;
    std::fs::write(work.join("assets.h"), ASSETS_H)?;
    std::fs::write(work.join("patch.ld"), ld)?;
    let elf = work.join("patch.elf");
    let mut cmd = cmd_new(&gcc);
    cmd.current_dir(&work).args(["-mcpu=cortex-m3", "-mthumb", "-Os", "-ffreestanding", "-fno-builtin",
        "-fno-tree-loop-distribute-patterns", "-nostdlib", "-Wall", "-Wextra", "-ffunction-sections", "-fdata-sections",
        "-Wl,--gc-sections", "-Wl,-e,nw_cmd_stub", "-Wl,-u,nw_key", "-Wl,-u,nw_color", "-Wl,-u,nw_resume", "-Wl,-u,nw_boot_page",
        "-Wl,-u,nw_setup_hook", "-Wl,-u,nw_tick", "-Wl,-u,nw_key3a_stub",
        "-Wl,-u,nw_fault_hard", "-Wl,-u,nw_fault_mem", "-Wl,-u,nw_fault_bus", "-Wl,-u,nw_fault_usage", "-Wl,-u,nw_wdog", "-Wl,-u,nw_idle", "-Wl,-u,nw_power_cmd"]);
    if PATCH_C.contains("nw_br3d_stub") { cmd.arg("-Wl,-u,nw_br3d_stub"); }   // keyboard bridge answers (same as build_patch.py)
    for (k, v) in defines(o) { cmd.arg(format!("-D{k}={v}")); }
    cmd.arg(format!("-DNW_ORDER={}", order_define(o)));
    cmd.arg(format!("-DNW_CTL={}", o.controls.map(|k| crate::controls::frame_code(k).to_string()).join(",")));
    cmd.args(["-T", "patch.ld", "-o"]).arg(&elf).arg("nowplaying_patch.c");
    let out = cmd.output()?;
    if !out.status.success() {
        let e = String::from_utf8_lossy(&out.stderr);
        return Err(BuildError::Compile(e.chars().rev().take(2000).collect::<String>().chars().rev().collect()));
    }
    let binf = work.join("patch.bin");
    cmd_new(tool("objcopy")).args(["-O", "binary", "--gap-fill=0xff"]).arg(&elf).arg(&binf).status()?;   // (gaps only in no-limits builds)
    let nm = cmd_new(tool("nm")).arg(&elf).output()?;
    let mut syms = std::collections::HashMap::new();
    for line in String::from_utf8_lossy(&nm.stdout).lines() {
        let p: Vec<&str> = line.split_whitespace().collect();
        if p.len() == 3 { if let Ok(a) = u32::from_str_radix(p[0], 16) { syms.insert(p[2].to_string(), a); } }
        if p.len() == 2 && p[0] == "U" { return Err(BuildError::Check(format!("unresolved symbol {}", p[1]))); }
    }
    Ok((std::fs::read(binf)?, syms))
}

pub fn build(official: &Path, o: &FirmwareOptions, output: &Path, log: &mut dyn FnMut(&str)) -> Result<Built, BuildError> {
    build_inner(official, o, output, log, false)
}

/// EMULATOR ONLY: the same firmware with no program-space limit (see UNLIMITED_LD), to show every screen and clock
/// face at once. The real screen can't hold it, and `flash` refuses it.
pub fn build_unlimited(official: &Path, o: &FirmwareOptions, output: &Path, log: &mut dyn FnMut(&str)) -> Result<Built, BuildError> {
    build_inner(official, o, output, log, true)
}

fn build_inner(official: &Path, o: &FirmwareOptions, output: &Path, log: &mut dyn FnMut(&str), unlimited: bool) -> Result<Built, BuildError> {
    if !["dark", "light"].contains(&o.theme.as_str()) || !["F", "C"].contains(&o.units.as_str()) || !["12", "24"].contains(&o.clock.as_str()) {
        return Err(BuildError::Check(format!("bad options {o:?}")));
    }
    let raw = std::fs::read(official)?;
    if hex(&sha2::Sha256::digest(&raw)) != OFFICIAL_SHA256 { return Err(BuildError::WrongFile); }
    if &raw[raw.len() - 8..raw.len() - 5] != b"UFD" { return Err(BuildError::Check("file has no DFU suffix".into())); }
    let suffix = raw[raw.len() - 16..raw.len() - 4].to_vec();
    let mut img = raw[..raw.len() - 16].to_vec();
    // the 0x3A stub keeps its own copy of NW_MAGIC: refuse to build if they disagree
    let magic = PATCH_C.lines().find_map(|l| l.strip_prefix("#define NW_MAGIC").map(|r| r.split_whitespace().next().unwrap_or("").trim_end_matches('u').to_lowercase()));
    if let Some(m) = magic { if !PATCH_C.to_lowercase().contains(&format!("\"ldr r3, ={m}")) {
        return Err(BuildError::Check("the 0x3A stub's NW_MAGIC copy is out of date".into()));
    } }
    log("compiling patch...");
    let (blob, syms) = if unlimited { compile_ld(o, UNLIMITED_LD)? } else { compile(o)? };
    for need in ["nw_cmd_stub", "nw_key", "nw_tick", "nw_cmd", "nw_color", "nw_resume", "nw_boot_page", "nw_setup_hook", "nw_idle", "nw_power_cmd"] {
        if !syms.contains_key(need) { return Err(BuildError::Check(format!("symbol {need} missing"))); }
    }
    if syms["nw_cmd_stub"] != PATCH_ADDR { return Err(BuildError::Check("nw_cmd_stub must be first".into())); }
    if !unlimited && PATCH_ADDR as usize + blob.len() > (SETTINGS_SECTOR - 0x1000) as usize { return Err(BuildError::Check("patch too big".into())); }
    if unlimited && PATCH_ADDR as usize + blob.len() > 0xF8000 { return Err(BuildError::Check("too big even for the emulator".into())); }
    let at = |img: &Vec<u8>, a: u32, n: usize| img[(a - BASE) as usize..(a - BASE) as usize + n].to_vec();
    if thumb_bl(0x20D9A, 0x20C14)?.to_vec() != at(&img, 0x20D9A, 4) || thumb_bl(0x4026E, 0x3FC34)?.to_vec() != at(&img, 0x4026E, 4) {
        return Err(BuildError::Check("BL encoder self-test failed".into()));
    }
    img.resize((PATCH_ADDR - BASE) as usize, 0xFF);
    img.extend(&blob);
    while img.len() % 256 != 0 { img.push(0xFF); }
    log("patching:");
    let mut put = |img: &mut Vec<u8>, a: u32, old: &[u8], new: &[u8], what: &str| -> Result<(), BuildError> {
        let s = (a - BASE) as usize;
        if img[s..s + old.len()] != *old {
            return Err(BuildError::Check(format!("{what}: expected {} at {a:#x}, found {}", hex(old), hex(&img[s..s + old.len()]))));
        }
        img[s..s + new.len()].copy_from_slice(new);
        log(&format!("  {a:#07x} {what}"));
        Ok(())
    };
    put(&mut img, 0x20D9A, &thumb_bl(0x20D9A, 0x20C14)?, &thumb_bl(0x20D9A, syms["nw_key"])?, "page keys -> nw_key")?;
    put(&mut img, 0x4026E, &thumb_bl(0x4026E, 0x3FC34)?, &thumb_bl(0x4026E, syms["nw_tick"])?, "10 ms GUI timer -> nw_tick")?;
    let jt = |cmd: u32| JT_BASE + 2 * (cmd - 0x31);
    put(&mut img, jt(0x3B), &(((0x41446 - JT_BASE) / 2) as u16).to_le_bytes(), &(((syms["nw_cmd_stub"] - JT_BASE) / 2) as u16).to_le_bytes(), "command 0x3B -> nw_cmd_stub")?;
    put(&mut img, 0x440B0, &thumb_bl(0x440B0, 0x1494C)?, &thumb_bl(0x440B0, syms["nw_setup_hook"])?, "weather setup -> nw_setup_hook")?;
    if o.on("hide_volume") {
        if let Some(s) = syms.get("nw_key3a_stub") {
            put(&mut img, jt(0x3A), &(((0x410D2 - JT_BASE) / 2) as u16).to_le_bytes(), &(((s - JT_BASE) / 2) as u16).to_le_bytes(), "key report 0x3A -> drop knob pop-ups")?;
        }
    }
    if let Some(s) = syms.get("nw_br3d_stub") {        // keyboard bridge answers (Settings on the screen)
        put(&mut img, jt(0x3D), &(((0x41446 - JT_BASE) / 2) as u16).to_le_bytes(), &(((s - JT_BASE) / 2) as u16).to_le_bytes(), "command 0x3D (keyboard bridge answer) -> nw_br3d_stub")?;
    }
    for site in [0x4804E, 0x45676] {
        put(&mut img, site, &thumb_bl(site, 0x480F4)?, &thumb_bl(site, syms["nw_resume"])?, "return-to-page -> nw_resume")?;
    }
    put(&mut img, 0x11144, &thumb_bl(0x11144, 0x1A8DC)?, &thumb_bl(0x11144, syms["nw_boot_page"])?, "start-up page -> nw_boot_page")?;
    put(&mut img, 0x41144, &thumb_bl(0x41144, 0x49164)?, &thumb_bl(0x41144, syms["nw_power_cmd"])?, "screen on / off command -> nw_power_cmd (wait for start-up)")?;
    // movw r0, #0xBF10 in the RTOS idle thread: sleep until the next interrupt instead of spinning (saves battery)
    put(&mut img, 0x3CF74, &[0x4b, 0xf6, 0x10, 0x70], &thumb_bl(0x3CF74, syms["nw_idle"])?, "idle thread -> nw_idle (wait for interrupt)")?;
    // crash recorder: fault vectors and the task-watchdog restart call (same as the Linux builder)
    if syms.contains_key("nw_fault_hard") {
        for (vec, orig, sym) in [(3u32, 0x9B31u32, "nw_fault_hard"), (4, 0xA74D, "nw_fault_mem"), (5, 0x8EC5, "nw_fault_bus"), (6, 0xCFDD, "nw_fault_usage")] {
            put(&mut img, BASE + 4 * vec, &orig.to_le_bytes(), &(syms[sym] | 1).to_le_bytes(), "fault vector -> crash recorder")?;
        }
        put(&mut img, 0x113C0, &thumb_bl(0x113C0, 0x112F8)?, &thumb_bl(0x113C0, syms["nw_wdog"])?, "task watchdog restart -> nw_wdog")?;
        // the debug console task (priority 32, below LVGL's 33) gets no CPU while a page draws; its watchdog allowance
        // of 3 checks (~3 s) restarted the screen during long drawings: give it 15 (same as the Linux builder)
        put(&mut img, 0x4AAB4, &[0x03, 0x21], &[0x0f, 0x21], "console task watchdog 3 s -> 15 s")?;
    }
    // The official LVGL was built with two "slow" debug checks on (same as the Linux builder):
    // LV_USE_ASSERT_OBJ: every lv_obj_* call first searched every object of every screen (lv_obj_is_valid), and
    // LV_USE_ASSERT_MEM_INTEGRITY: the whole graphics heap was walked after every timer callback and event (lv_mem_test).
    // Together most of the screen's CPU on a still page (44-54% + most of the rest; display stalls of 0.2-1.2 s).
    // All their callers are asserts (fail = log + endless loop): answer "valid" / LV_RES_OK at once, LVGL's release setting.
    put(&mut img, 0x33190, &[0xf0, 0xb5, 0x81, 0xb0], &[0x01, 0x20, 0x70, 0x47], "lv_obj_is_valid -> always valid")?;
    put(&mut img, 0x2DD14, &[0x10, 0xb5, 0x82, 0xb0], &[0x01, 0x20, 0x70, 0x47], "lv_mem_test -> OK")?;
    if o.theme == "dark" {
        for c in COLOR_HEX_COPIES {
            put(&mut img, c, &MOVW_R1_F800, &thumb_b_w(c, syms["nw_color"])?, "colour converter -> dark theme")?;
        }
    }
    put(&mut img, FLAGS_AT, &flags_stock(), &flags_code(o.units == "F", o.clock == "12"), "start-up flags")?;
    let mut out = img;
    out.extend(&suffix);
    let crc = !crc32fast::hash(&out);
    out.extend(crc.to_le_bytes());
    paths::write_atomic(output, &out)?;
    Ok(Built { file: output.to_path_buf(), patch_bytes: blob.len(), size: out.len(), sha256: hex(&sha2::Sha256::digest(&out)) })
}

/// Code size for these options, without writing anything. Links into a roomy pretend area, so a selection
/// that's too big still gets a number (the real build refuses it).
pub fn measure(o: &FirmwareOptions) -> Result<usize, BuildError> {
    let roomy = PATCH_LD.replacen(&format!("LENGTH = 0x{CODE_BUDGET:X}"), "LENGTH = 0x80000", 1);
    Ok(compile_ld(o, &roomy)?.0.len())
}

/// How full the screen's program space is, and what each feature costs.
#[derive(Clone, Debug, Default)]
pub struct Space {
    /// Bytes of new code for the selection, and the room there is.
    pub used: usize,
    pub budget: usize,
    /// Per feature key: bytes it takes (on) or would add (off).
    pub cost: std::collections::HashMap<String, usize>,
}

fn space_cache() -> PathBuf { crate::paths::config_dir().join("space_cache.json") }
fn space_key(o: &FirmwareOptions) -> String { format!("{}{}", source_version(), o.as_json()) }

/// The last measurement, if it was for exactly this selection and this firmware source.
pub fn space_cached(o: &FirmwareOptions) -> Option<Space> {
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(space_cache()).ok()?).ok()?;
    if v["key"].as_str()? != space_key(o) { return None; }
    let cost = v["cost"].as_object()?.iter().filter_map(|(k, c)| Some((k.clone(), c.as_u64()? as usize))).collect();
    Some(Space { used: v["used"].as_u64()? as usize, budget: CODE_BUDGET as usize, cost })
}

/// Measure the selection and every feature (in parallel; a minute or two). `progress(done, total)` is called as
/// measurements finish; `stop()` true gives up early (the selection changed). A finished one is kept on disk.
pub fn space(o: &FirmwareOptions, progress: &(dyn Fn(usize, usize) + Sync), stop: &(dyn Fn() -> bool + Sync)) -> Result<Space, BuildError> {
    if let Some(c) = space_cached(o) { return Ok(c); }
    let used = measure(o)?;
    let keys: Vec<String> = o.features.keys().cloned().collect();
    let total = keys.len();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done = std::sync::atomic::AtomicUsize::new(0);
    let cost = std::sync::Mutex::new(std::collections::HashMap::new());
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).clamp(1, 8);
    std::thread::scope(|sc| for _ in 0..threads { sc.spawn(|| loop {
        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let Some(k) = keys.get(i) else { break };
        if stop() { break; }
        let mut t = o.clone();
        let on = t.on(k);
        t.features.insert(k.clone(), !on);
        if let Ok(other) = measure(&t) {
            let c = if on { used.saturating_sub(other) } else { other.saturating_sub(used) };
            cost.lock().unwrap().insert(k.clone(), c);
        }
        progress(done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1, total);
    }); });
    let cost = cost.into_inner().unwrap();
    if stop() { return Err(BuildError::Check("stopped".into())); }
    let _ = std::fs::write(space_cache(), serde_json::json!({ "key": space_key(o), "used": used, "cost": cost }).to_string());
    Ok(Space { used, budget: CODE_BUDGET as usize, cost })
}

// ---------------------------------------------------------------- installing (dfu-util)
pub const DFU_ID: &str = "5542:1000";
pub const EXPECTED_LAYOUT: &str = "8*4Ka,120*4Kg";

pub fn find_dfu_util() -> Option<PathBuf> {
    let exe = if cfg!(windows) { "dfu-util.exe" } else { "dfu-util" };
    if let Ok(path) = std::env::var("PATH") {
        for d in std::env::split_paths(&path) { if d.join(exe).is_file() { return Some(d.join(exe)); } }
    }
    let p = toolchain_dir().join("dfu-util").join(exe);
    p.is_file().then_some(p)
}

/// Is the screen waiting in update mode? (Only lists devices; never touches one that is being written.)
pub fn dfu_layout() -> Option<String> {
    let out = cmd_new(find_dfu_util()?).args(["-l", "-d", DFU_ID]).output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout).to_string();
    s.lines().find(|l| l.contains("Found DFU") && l.contains("alt=0")).map(|l| l.split("name=").nth(1).unwrap_or("").trim_matches('"').to_string())
}

#[derive(Debug, thiserror::Error)]
pub enum FlashError {
    #[error("dfu-util is not available")]
    NoDfuUtil,
    #[error("the screen did not enter update mode (nothing was written){}", if cfg!(windows) { ". On Windows this usually means the update-mode driver is missing: Diagnostics page, \"Windows: update-mode driver\"." } else { "" })]
    NoUpdateMode,
    #[error("the keyboard did not show up in update mode (nothing was written){}", if cfg!(windows) { ". On Windows this usually means the keyboard's update-mode driver is missing: Diagnostics page, \"Windows: update-mode driver\"." } else { "" })]
    KbNoUpdateMode,
    #[error("unexpected flash layout {0}")]
    Layout(String),
    #[error("cancelled before anything was written")]
    Cancelled,
    #[error("the install did not start (nothing was written): {0}")]
    NotStarted(String),
    #[error("flash failed:\n{0}")]
    Failed(String),
}

/// Windows: what to do when a device is in update mode but has no driver for it yet (once per device, with Zadig).
pub fn driver_help(usb_id: &str, what: &str) -> String {
    format!("Windows can't talk to {what} in update mode yet: it needs the WinUSB driver, once. Press \"Install USB driver\" at the \
             top of the ND104 Studio window. If that doesn't work, open Zadig (Diagnostics page -> \"Get Zadig\"), Options -> List All Devices, pick the device whose USB ID shows {usb_id}, choose WinUSB, press \
             Install Driver. Leave it plugged in: the install carries on by itself as soon as the driver is there. Don't pick \
             \"ND104 screen\" 5542 0001 or the keyboard 6D67 016C: those are the normal connections. If {usb_id} isn't listed, \
             press Options -> List All Devices again to refresh; update mode only lasts about 3 minutes, and this program \
             puts it back by itself when it runs out.")
}

/// USB product ids (vendor 5542) of the two update modes.
pub const SCREEN_DFU_PID: u16 = 0x1000;
pub const KB_DFU_PID: u16 = 0x0104;

/// Windows: is this update mode plugged in (None = no), and does it have a driver dfu-util can use? None elsewhere.
pub fn update_mode_driver(pid: u16) -> Option<bool> {
    #[cfg(windows)]
    { crate::winusb::has_driver(0x5542, pid) }
    #[cfg(not(windows))]
    { let _ = pid; None }
}

static INSTALLING_DRIVER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Is the driver being installed right now (or its Windows prompt open)?
pub fn installing_driver() -> bool { INSTALLING_DRIVER.load(std::sync::atomic::Ordering::Relaxed) }

/// While an install waits for update mode: decides when to install the missing driver. Once per wait, and only after
/// the device has been without one for a moment (Windows needs a second or two to set up a device it already knows).
#[derive(Default)]
pub(crate) struct DriverWatch { since: Option<std::time::Instant>, tried: bool }

impl DriverWatch {
    fn due(&mut self, missing: bool, now: std::time::Instant) -> bool {
        if self.tried || !missing { self.since = None; return false; }
        if now.duration_since(*self.since.get_or_insert(now)) < std::time::Duration::from_secs(3) { return false; }
        self.tried = true;
        true
    }
    /// Installs the driver if it's missing; true when it just tried to.
    pub(crate) fn check(&mut self, pid: u16, what: &str, status: &mut dyn FnMut(&str)) -> bool {
        if self.tried || !self.due(update_mode_driver(pid) == Some(false), std::time::Instant::now()) { return false; }
        auto_driver(pid, what, status);
        true
    }
}

/// Windows: the update-mode device (vid 5542, `pid`) has no driver, so put Windows' own WinUSB driver on it (one
/// administrator prompt). Falls back to the Zadig steps when that's refused or fails. Elsewhere: nothing to do.
pub fn auto_driver(pid: u16, what: &str, status: &mut dyn FnMut(&str)) -> bool {
    #[cfg(windows)]
    {
        use std::sync::atomic::Ordering;
        if INSTALLING_DRIVER.swap(true, Ordering::Relaxed) { return false; }   // the button and an install at the same time
        status(&format!("Windows needs its built-in USB driver for {what} in update mode (once): click Yes on the Windows prompt."));
        let r = crate::winusb::install_elevated(0x5542, pid);
        INSTALLING_DRIVER.store(false, Ordering::Relaxed);
        crate::log::studio(&format!("winusb driver for 5542:{pid:04x}: {r:?}"));
        match r {
            Ok(_) => { status("Driver installed. Carrying on..."); return true; }
            Err(e) => { status(&format!("The driver couldn't be installed automatically ({e}). {}", driver_help(&format!("5542 {pid:04x}"), what))); return false; }
        }
    }
    #[allow(unreachable_code)]
    { let _ = (pid, what, status); false }
}

pub fn wait_for_update_mode(timeout: std::time::Duration, cancelled: &dyn Fn() -> bool, status: &mut dyn FnMut(&str)) -> Result<(), FlashError> {
    // ask the screen to go there itself (what Fn + F13 does); the keys are the fallback
    let mut asked = dfu_layout().is_none() && crate::device::Device::screen().is_ok_and(|scr| crate::protocol::enter_update_mode(&scr));
    status(if asked { "Putting the screen into update mode..." } else { "Hold Fn + F13 until the screen shows \"DFU bootloader\", then let go." });
    let fallback = std::time::Instant::now() + std::time::Duration::from_secs(12);
    let end = std::time::Instant::now() + timeout;
    let mut driver_wait = false;
    let mut back_since: Option<std::time::Instant> = None;
    let mut watch = DriverWatch::default();
    while std::time::Instant::now() < end {
        // in update mode, however it got there (asked, Fn + F13, or still there from last time), but without a driver
        if watch.check(SCREEN_DFU_PID, "the screen", status) { driver_wait = true; asked = false; }
        if asked && std::time::Instant::now() > fallback {
            asked = false;
            // the screen left its normal USB connection but dfu-util can't reach its update mode
            if cfg!(windows) && !crate::device::screen_present() {
                driver_wait = true;
                status(&if update_mode_driver(SCREEN_DFU_PID).is_some() { driver_help("5542 1000", "the screen") }
                    else { "Windows doesn't see the screen's update mode yet. Unplug the USB cable, plug it back in, then hold Fn + F13 until the screen shows \"DFU bootloader\".".into() });
            }
            else { status("Hold Fn + F13 until the screen shows \"DFU bootloader\", then let go."); }
        }
        // waiting for the driver and the screen's update mode timed out (it came back normally): put it back by itself
        if driver_wait {
            if crate::device::screen_present() {
                let t = *back_since.get_or_insert_with(std::time::Instant::now);
                if t.elapsed() > std::time::Duration::from_secs(3)
                    && crate::device::Device::screen().is_ok_and(|scr| crate::protocol::enter_update_mode(&scr)) {
                    back_since = None;
                    status(&format!("The screen's update mode timed out, so it was put back into update mode. {}", driver_help("5542 1000", "the screen")));
                }
            } else { back_since = None; }
        }
        if cancelled() { return Err(FlashError::Cancelled); }
        if let Some(l) = dfu_layout() {
            if !l.contains(EXPECTED_LAYOUT) && !l.contains("4Kg") { return Err(FlashError::Layout(l)); }
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(700));
    }
    Err(FlashError::NoUpdateMode)
}

/// The devices in a `dfu-util -l` output, one line each (their first memory area, the one installs write to).
fn dfu_devices(list: &str) -> Vec<String> {
    list.lines().filter(|l| l.contains("Found DFU") && l.contains("alt=0,")).map(|l| l.trim().to_string()).collect()
}

/// Wait (up to ~15 s) until exactly one update-mode device `id` is listed, twice in a row. dfu-util refuses to work
/// when it sees two, which was seen on Windows in the second after the driver was installed.
fn wait_for_single(id: &str, status: &mut dyn FnMut(&str)) -> Result<(), FlashError> {
    let dfu = find_dfu_util().ok_or(FlashError::NoDfuUtil)?;
    let end = std::time::Instant::now() + std::time::Duration::from_secs(15);
    let (mut steady, mut told) = (0, false);
    loop {
        let out = cmd_new(&dfu).args(["-l", "-d", id]).output().map_err(|e| FlashError::NotStarted(e.to_string()))?;
        let found = dfu_devices(&String::from_utf8_lossy(&out.stdout));
        steady = if found.len() == 1 { steady + 1 } else { 0 };
        if steady == 2 { return Ok(()); }
        if found.len() > 1 && !told {
            told = true;
            crate::log::studio(&format!("dfu-util lists {} update-mode devices:\n  {}", found.len(), found.join("\n  ")));
            status("The computer lists the update mode twice. Waiting for it to settle...");
        }
        if std::time::Instant::now() > end {
            return Err(FlashError::NotStarted(if found.len() > 1 { two_devices_help(id) } else { "the update mode went away. Unplug the USB cable, plug it back in and install again.".into() }));
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
}

/// What to do when two update-mode devices stay listed. On Windows, Zadig's driver is the way out if replugging isn't.
fn two_devices_help(id: &str) -> String {
    let mut t = String::from("the computer lists more than one device in update mode. If two ND104 keyboards are plugged in, unplug one. \
                              Otherwise unplug the USB cable, plug it back in and install again.");
    if cfg!(windows) {
        t += &format!(" If it happens again, replace the driver within about 3 minutes, while update mode is still on: open Zadig (Diagnostics page -> \"Get Zadig\"), \
                       Options -> List All Devices, pick the device whose USB ID shows {}, choose WinUSB, press Replace Driver, then install again.", id.replace(':', " "));
    }
    t
}

/// Did dfu-util stop before it touched the device because it saw two of them?
fn saw_two(lines: &[String]) -> bool { lines.iter().any(|l| l.contains("More than one DFU capable")) }

/// Write `file` with dfu-util, once the update-mode device `id` is there exactly once.
pub(crate) fn run_dfu_id(id: &str, addr: &str, file: &Path, progress: &mut dyn FnMut(u8), status: &mut dyn FnMut(&str)) -> Result<(Vec<String>, bool), FlashError> {
    for _ in 0..3 {
        wait_for_single(id, status)?;
        let r = run_dfu_once(id, addr, file, progress)?;
        if !saw_two(&r.0) { return Ok(r); }
        crate::log::studio("dfu-util saw two update-mode devices and wrote nothing: trying again");
    }
    Err(FlashError::NotStarted(two_devices_help(id)))
}

fn run_dfu_once(id: &str, addr: &str, file: &Path, progress: &mut dyn FnMut(u8)) -> Result<(Vec<String>, bool), FlashError> {
    use std::io::Read;
    let mut child = cmd_new(find_dfu_util().ok_or(FlashError::NoDfuUtil)?)
        .args(["-a", "0", "-d", id, "-s", &format!("{addr}:leave"), "-D"]).arg(file)
        .stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped())
        .spawn().map_err(|e| FlashError::NotStarted(e.to_string()))?;
    let mut out = child.stdout.take().unwrap();
    let mut buf = Vec::new();
    let mut chunk = [0u8; 64];
    let mut lines = Vec::new();
    while let Ok(n) = out.read(&mut chunk) {
        if n == 0 { break; }
        buf.extend_from_slice(&chunk[..n]);
        while let Some(i) = buf.iter().position(|&b| b == b'\r' || b == b'\n') {
            let line = String::from_utf8_lossy(&buf[..i]).trim().to_string();
            buf.drain(..=i);
            if line.is_empty() { continue; }
            if let Some(pct) = line.split('%').next().and_then(|s| s.rsplit(' ').next()).and_then(|s| s.parse::<u8>().ok()) {
                if line.starts_with("Erase") { progress(pct / 2) } else if line.starts_with("Download") { progress(50 + pct / 2) }
            }
            lines.push(line);
        }
    }
    let mut err = String::new();
    let _ = child.stderr.take().map(|mut e| e.read_to_string(&mut err));
    lines.extend(err.lines().map(String::from));
    let ok = child.wait().map(|s| s.success()).unwrap_or(false);
    Ok((lines, ok))
}

/// Did dfu-util write the whole file? Its own exit status isn't enough: after "Submitting leave request..." the chip
/// restarts into the new program at once, so the last status read often fails ("Error during download get_status",
/// seen on Windows with every install). That's harmless once every byte is written and acknowledged.
pub(crate) fn dfu_wrote_ok(lines: &[String], ok: bool, graphics: bool) -> bool {
    let downloaded = lines.iter().any(|l| l.contains("File downloaded successfully"));
    let reached_100 = lines.iter().any(|l| l.starts_with("Download") && l.contains("100%"));
    let leave_error = lines.iter().position(|l| l.contains("leave request"))
        .is_some_and(|i| lines[i..].iter().any(|l| l.contains("get_status") || l.contains("get_state")));
    (ok && downloaded) || (downloaded && reached_100 && leave_error) || (graphics && reached_100)
}

/// Before the graphics file is overwritten: try to save what the screen has there now (its maker may have shipped a
/// different graphics set), so it can be put back. Best effort: some bootloaders can't be read from.
fn backup_graphics(status: &mut dyn FnMut(&str)) {
    let Some(dfu) = find_dfu_util() else { return };
    let dir = paths::config_dir().join("firmware").join("graphics-backups");
    let _ = std::fs::create_dir_all(&dir);
    let f = dir.join(format!("graphics-{}.bin", chrono::Local::now().format("%Y%m%d-%H%M%S")));
    status("Saving a copy of the screen's current graphics first (about a minute)...");
    let r = cmd_new(dfu).args(["-a", "0", "-d", DFU_ID, "-s", &format!("0x70080000:{}", OFFICIAL_UI.len()), "-U"]).arg(&f)
        .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
    let ok = r.is_ok_and(|s| s.success()) && std::fs::metadata(&f).is_ok_and(|m| m.len() as usize == OFFICIAL_UI.len());
    crate::log::studio(&format!("graphics backup: {}", if ok { f.display().to_string() } else { "not possible (skipped)".into() }));
    if !ok { let _ = std::fs::remove_file(&f); }
}

fn graphics_mark() -> PathBuf { paths::config_dir().join("firmware").join("graphics_written.txt") }
/// Has this program already written the official graphics file (the fonts and pictures the firmware expects)?
pub fn graphics_written() -> bool {
    std::fs::read_to_string(graphics_mark()).is_ok_and(|s| s.trim() == OFFICIAL_UI.len().to_string())
}
pub fn mark_graphics_written() { let _ = paths::write_atomic(&graphics_mark(), OFFICIAL_UI.len().to_string().as_bytes()); }

/// Write a firmware file (program at 0x8000) or the graphics file (0x70080000).
pub fn flash(file: &Path, graphics: bool, progress: &mut dyn FnMut(u8), status: &mut dyn FnMut(&str), cancelled: &dyn Fn() -> bool) -> Result<(), FlashError> {
    // an emulator-only "no limits" build (or anything else too big) never goes to the real screen
    if !graphics && std::fs::metadata(file).map(|m| m.len() as usize > REAL_MAX_FILE).unwrap_or(false) {
        return Err(FlashError::Layout("this file is bigger than the real screen's program space (an emulator-only \"no limits\" build?): nothing was written".into()));
    }
    wait_for_update_mode(std::time::Duration::from_secs(300), cancelled, status)?;
    if graphics { backup_graphics(status); }
    status(if graphics { "Writing the graphics file... about a minute. Keep the keyboard plugged in." } else { "Installing... keep the keyboard plugged in." });
    let addr = if graphics { "0x70080000" } else { "0x8000" };
    for attempt in 0..8 {
        let (lines, ok) = run_dfu_id(DFU_ID, addr, file, progress, status)?;
        let busy = lines.iter().any(|l| l.contains("Cannot claim interface") || l.contains("LIBUSB_ERROR_BUSY"));
        let started = lines.iter().any(|l| l.starts_with("Erase") || l.starts_with("Download"));
        if busy && !started {
            status(&format!("Update connection busy, trying again ({})...", attempt + 1));
            std::thread::sleep(std::time::Duration::from_millis(1500));
            continue;
        }
        crate::log::studio(&format!("dfu-util ({}, exit ok: {ok}):\n  {}", if graphics { "graphics" } else { "firmware" }, lines.join("\n  ")));
        if dfu_wrote_ok(&lines, ok, graphics) {
            progress(100);
            status("Done. The screen restarts on its own.");
            return Ok(());
        }
        return Err(FlashError::Failed(format!("{}\n\nRecovery: hold Fn + F13 again and install again (or restore the official firmware).",
            lines.iter().rev().take(6).rev().cloned().collect::<Vec<_>>().join("\n"))));
    }
    Err(FlashError::NotStarted("the update connection stayed busy. Unplug the USB cable, plug it back in and install again.".into()))
}

/// Wait for the screen to come back after an install.
pub fn wait_for_screen(timeout: std::time::Duration) -> bool {
    let end = std::time::Instant::now() + timeout;
    while std::time::Instant::now() < end {
        if crate::device::screen_present() { return true; }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    false
}

/// What is on the keyboard now (written after every successful install), shared with the Python app.
pub fn installed() -> Option<serde_json::Value> {
    serde_json::from_str(&std::fs::read_to_string(paths::installed_firmware_file()).ok()?).ok()
}

/// Fingerprint of the firmware source built into this program (same as the Python app's firmware_version()).
pub fn source_version() -> String {
    use sha2::Digest;
    let mut h = sha2::Sha256::new();
    for part in [PATCH_C, ASSETS_H, PATCH_LD] { h.update(part.as_bytes()); }
    h.finalize().iter().take(6).map(|b| format!("{b:02x}")).collect()
}

pub fn record_installed(o: &FirmwareOptions, file: &Path) {
    let v = serde_json::json!({"options": o.as_json(), "file": file, "time": chrono::Utc::now().timestamp(), "fw_version": source_version()});
    let _ = paths::write_atomic(&paths::installed_firmware_file(), v.to_string().as_bytes());
}

// ---------------------------------------------------------------- first-use downloads (Windows / macOS)
const DFU_UTIL_URL: &str = "https://dfu-util.sourceforge.net/releases/dfu-util-0.11-binaries.tar.xz";

fn download(url: &str, dest: &Path, progress: &mut dyn FnMut(u64, u64)) -> anyhow::Result<()> {
    use std::io::{Read, Write};
    let resp = ureq::get(url).timeout(std::time::Duration::from_secs(3600)).call()?;
    let total: u64 = resp.header("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut r = resp.into_reader();
    let mut f = std::fs::File::create(dest)?;
    let (mut done, mut buf) = (0u64, vec![0u8; 1 << 16]);
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 { break; }
        f.write_all(&buf[..n])?;
        done += n as u64;
        progress(done, total);
    }
    Ok(())
}

fn extract(archive: &Path, into: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(into)?;
    let name = archive.to_string_lossy();
    if name.ends_with(".zip") {
        zip::ZipArchive::new(std::fs::File::open(archive)?)?.extract(into)?;
    } else {
        tar::Archive::new(xz2::read::XzDecoder::new(std::fs::File::open(archive)?)).unpack(into)?;
    }
    Ok(())
}

/// Unpack the compiler next to its final place and move it there only when all of it is out, so a half-unpacked
/// copy is never used. Replaces an incomplete copy from before.
fn unpack_toolchain(archive: &Path, root: &Path) -> anyhow::Result<()> {
    let tmp = root.join("compiler-unpack");
    if tmp.exists() { std::fs::remove_dir_all(&tmp)?; }
    extract(archive, &tmp)?;
    for e in std::fs::read_dir(&tmp)? {
        let e = e?;
        let dest = root.join(e.file_name());
        if dest.exists() { std::fs::remove_dir_all(&dest)?; }
        // on Windows an antivirus still reading the new files can block the move for a moment
        let mut tries = 0;
        while let Err(err) = std::fs::rename(e.path(), &dest) {
            tries += 1;
            if tries == 20 { return Err(err.into()); }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    }
    let _ = std::fs::remove_dir_all(&tmp);
    Ok(())
}

/// Make sure the ARM compiler and dfu-util are available; downloads what is missing (status shows progress).
pub fn ensure_tools(status: &mut dyn FnMut(String)) -> anyhow::Result<()> {
    let root = toolchain_dir();
    std::fs::create_dir_all(&root)?;
    GCC_CHECKED.lock().unwrap().clear();   // look again: it may have been repaired or damaged since
    if find_gcc().is_none() {
        let url = toolchain_url().ok_or_else(|| anyhow::anyhow!("no ARM compiler download for this computer"))?;
        let file = root.join(url.rsplit('/').next().unwrap());
        status("Downloading the ARM compiler (one time)...".into());
        download(url, &file, &mut |d, t| if t > 0 && d % (8 << 20) < (1 << 16) { status(format!("Downloading the ARM compiler: {}%", 100 * d / t)) })?;
        status("Unpacking the ARM compiler...".into());
        unpack_toolchain(&file, &root)?;
        let _ = std::fs::remove_file(&file);
        GCC_CHECKED.lock().unwrap().clear();
        if find_gcc().is_none() { anyhow::bail!("the ARM compiler is incomplete after unpacking. An antivirus may have removed a part of it (cc1): allow the folder {} and try again", root.display()); }
    }
    if find_dfu_util().is_none() {
        if cfg!(target_os = "linux") { anyhow::bail!("dfu-util is missing: ND104 Studio → Setup installs it"); }
        let file = root.join("dfu-util-binaries.tar.xz");
        status("Downloading dfu-util...".into());
        download(DFU_UTIL_URL, &file, &mut |_, _| {})?;
        let tmp = root.join("dfu-util-unpack");
        extract(&file, &tmp)?;
        let sub = if cfg!(windows) { "win64" } else { "darwin-x86_64" };
        let dest = root.join("dfu-util");
        std::fs::create_dir_all(&dest)?;
        for e in walk(&tmp) {
            if e.to_string_lossy().contains(sub) && e.is_file() {
                std::fs::copy(&e, dest.join(e.file_name().unwrap()))?;
            }
        }
        #[cfg(unix)]
        { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(dest.join("dfu-util"), std::fs::Permissions::from_mode(0o755)); }
        let _ = std::fs::remove_dir_all(&tmp);
        let _ = std::fs::remove_file(&file);
    }
    Ok(())
}

fn walk(d: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(d) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() { out.extend(walk(&p)); } else { out.push(p); }
        }
    }
    out
}

// ---------------------------------------------------------------- the official files, bundled (with the manufacturer's OK)
/// The official screen firmware (V1.2.2) and graphics file, built into the program so building,
/// installing and restoring never need a separate download.
pub const OFFICIAL_MCU: &[u8] = include_bytes!("../../../../firmware/official/ND104_SCREEN_MCU_CF_320_172_V1.0.0_20260305.bin");
pub const OFFICIAL_UI: &[u8] = include_bytes!("../../../../firmware/official/ND104_SCREEN_UI_320_172_V1.0.0_20251230.bin");

/// The stock GIF screen's teddy-bear animation (22 JPEG frames, 320x172), straight out of the official graphics file:
/// they sit one after another from this offset (with zero padding between).
const BEAR_AT: usize = 3_023_280;
pub const BEAR_FRAMES: usize = 22;
/// Frame time used when putting the bear back (the graphics file doesn't say; 100 ms looks like the stock one).
pub const BEAR_FRAME_MS: u32 = 100;
pub fn bear_jpegs() -> Vec<&'static [u8]> {
    let ui = OFFICIAL_UI;
    let find = |from: usize, pat: &[u8]| ui[from..].windows(pat.len()).position(|w| w == pat).map(|i| from + i);
    let mut out = Vec::new();
    let mut p = BEAR_AT;
    while out.len() < BEAR_FRAMES {
        let Some(s) = find(p, &[0xFF, 0xD8, 0xFF, 0xE0]) else { break };
        let Some(e) = find(s, &[0xFF, 0xD9]) else { break };
        out.push(&ui[s..e + 2]);
        p = e + 2;
    }
    out
}

/// Path of the official firmware: the bundled copy, written out once to the config folder.
pub fn official_path() -> std::io::Result<PathBuf> {
    let p = stored_official();
    if !is_official(&p) { paths::write_atomic(&p, OFFICIAL_MCU)?; }
    Ok(p)
}

pub fn official_ui_path() -> std::io::Result<PathBuf> {
    let p = paths::config_dir().join("firmware").join("ND104_SCREEN_UI_320_172_V1.0.0_20251230.bin");
    if std::fs::metadata(&p).map(|m| m.len() as usize != OFFICIAL_UI.len()).unwrap_or(true) { paths::write_atomic(&p, OFFICIAL_UI)?; }
    Ok(p)
}

#[cfg(test)]
mod bear {
    #[test]
    fn bear_frames_are_the_stock_gif() {
        let f = super::bear_jpegs();
        assert_eq!(f.len(), super::BEAR_FRAMES);
        for j in &f {
            let im = image::load_from_memory(j).expect("frame decodes");
            assert_eq!((im.width(), im.height()), (320, 172));
        }
    }
}

#[cfg(test)]
mod bundled {
    #[test]
    fn bundled_official_is_the_supported_file() {
        use sha2::Digest;
        let h: String = sha2::Sha256::digest(super::OFFICIAL_MCU).iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(h, super::OFFICIAL_SHA256);
    }
}

#[cfg(test)]
mod dfu_tests {
    use super::dfu_wrote_ok;
    fn l(s: &str) -> Vec<String> { s.lines().map(String::from).collect() }
    #[test]
    fn leave_status_error_after_full_write_is_success() {
        // exactly what a Windows user got (reported as "flash failed")
        let out = l("Download [======================== ] 96% 380928 bytes\nDownload [=========================] 100% 395776 bytes\n\
                     Download done.\nFile downloaded successfully\nSubmitting leave request...\nError during download get_status");
        assert!(dfu_wrote_ok(&out, false, false));
    }
    #[test]
    fn half_written_is_failure() {
        let out = l("Download [=========   ] 40% 160000 bytes\nError during download get_status");
        assert!(!dfu_wrote_ok(&out, false, false));
        assert!(!dfu_wrote_ok(&l("Cannot open DFU device 5542:1000"), false, false));
    }
}

#[cfg(all(test, unix))]
mod toolchain_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A pretend compiler that answers -print-prog-name like gcc: the full path, or the bare name if it's missing.
    fn fake_gcc(top: &Path) -> PathBuf {
        for d in ["bin", "libexec"] { std::fs::create_dir_all(top.join(d)).unwrap(); }
        for p in GCC_PARTS { std::fs::write(top.join("libexec").join(p), "x").unwrap(); }
        let gcc = top.join("bin/arm-none-eabi-gcc");
        std::fs::write(&gcc, "#!/bin/sh\nn=${1#-print-prog-name=}\nf=$(dirname \"$0\")/../libexec/$n\n[ -f \"$f\" ] && echo \"$f\" || echo \"$n\"\n").unwrap();
        std::fs::set_permissions(&gcc, std::fs::Permissions::from_mode(0o755)).unwrap();
        gcc
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("nd104-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn gcc_without_cc1_is_not_used() {
        let d = scratch("gcc-parts");
        let whole = fake_gcc(&d.join("whole"));
        assert!(gcc_complete(&whole));
        std::fs::remove_file(d.join("whole/libexec/cc1")).unwrap();   // removed after the first look
        assert!(!gcc_complete(&whole));
        let broken = fake_gcc(&d.join("broken"));
        std::fs::remove_file(d.join("broken/libexec/cc1")).unwrap();
        assert!(!gcc_complete(&broken));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn unpacking_replaces_an_incomplete_compiler() {
        let d = scratch("gcc-unpack");
        fake_gcc(&d.join("src/arm-toolchain"));
        let archive = d.join("compiler.tar.xz");
        let mut t = tar::Builder::new(xz2::write::XzEncoder::new(std::fs::File::create(&archive).unwrap(), 1));
        t.append_dir_all("arm-toolchain", d.join("src/arm-toolchain")).unwrap();
        t.into_inner().unwrap().finish().unwrap();
        let root = d.join("toolchain");
        fake_gcc(&root.join("arm-toolchain"));
        std::fs::remove_file(root.join("arm-toolchain/libexec/cc1")).unwrap();
        unpack_toolchain(&archive, &root).unwrap();
        assert!(gcc_complete(&root.join("arm-toolchain/bin/arm-none-eabi-gcc")));
        assert!(!root.join("compiler-unpack").exists());
        // a damaged archive leaves the working copy alone
        std::fs::write(&archive, "not an archive").unwrap();
        assert!(unpack_toolchain(&archive, &root).is_err());
        assert!(root.join("arm-toolchain/libexec/cc1").is_file());
        std::fs::remove_dir_all(&d).unwrap();
    }
}

#[cfg(test)]
mod driver_watch {
    use super::DriverWatch;
    use std::time::{Duration, Instant};

    #[test]
    fn installs_once_and_only_when_the_driver_stays_missing() {
        let (t, s) = (Instant::now(), Duration::from_secs);
        let mut w = DriverWatch::default();
        assert!(!w.due(false, t));
        assert!(!w.due(true, t + s(1)));
        assert!(!w.due(false, t + s(3)));    // Windows found the driver by itself
        assert!(!w.due(true, t + s(10)));    // the wait starts over
        assert!(!w.due(true, t + s(12)));
        assert!(w.due(true, t + s(13)));
        assert!(!w.due(true, t + s(60)));    // refused: never a second prompt by itself
    }
}

#[cfg(test)]
mod one_device {
    use super::{dfu_devices, saw_two};

    #[test]
    fn counts_devices_not_memory_areas() {
        let dev = |path: &str, alt: u8| format!("Found DFU: [5542:0104] ver=0100, devnum=7, cfg=1, intf=0, path=\"{path}\", alt={alt}, name=\"x\", serial=\"1\"\r\n");
        assert_eq!(dfu_devices("dfu-util 0.11\r\n\r\n").len(), 0);
        assert_eq!(dfu_devices(&format!("dfu-util 0.11\r\n{}{}", dev("1-2", 1), dev("1-2", 0))).len(), 1);
        assert_eq!(dfu_devices(&format!("{}{}", dev("1-2", 0), dev("1-3", 0))).len(), 2);
    }

    #[test]
    fn two_devices_is_not_a_failed_write() {
        let l = |s: &str| vec![s.to_string()];
        assert!(saw_two(&l("dfu-util: More than one DFU capable USB device found! Try `--list' and specify the serial number or disconnect all but one device")));
        assert!(!saw_two(&l("Download done.")));
    }
}

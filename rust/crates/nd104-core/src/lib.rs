//! ND104 core: everything that talks to the ND104 keyboard and its screen,
//! plus the services the engine and the Studio app share.
//!
//! Device facts (see docs/screen-firmware-notes.md in the Python project):
//! * keyboard 6d67:016c (2.4G dongle 6d66:8572), vendor interface usage page 0xFF60 / usage 0x61,
//!   32-byte reports carrying 0x1C frames (CRC16) around an `A5 cmd 00 len payload chk` body;
//! * screen 5542:0001 (own USB link), 64-byte reports carrying a bare `A5 3B 00 len payload chk`.
//!   The screen parses a frame at EVERY 0xA5 byte, so no 0xA5 may follow the first one.

pub mod device;
pub mod frames;
pub mod protocol;
pub mod paths;
pub mod update;
pub mod bluetooth;
pub mod config;
pub mod controls;
pub mod weather;
pub mod store;
pub mod pet;
pub mod pet_home;
pub mod tank;
pub mod tank_art;
pub mod scene;
pub mod sprites;
pub mod sysinfo_ext;
pub mod log;
pub mod proc;
pub mod spotify;
pub mod firmware;
pub mod kbfirmware;

pub use device::{Device, DeviceError, Link};
pub mod release;
pub mod remote;
#[cfg(windows)]
pub mod winreg;
#[cfg(windows)]
pub mod winusb;

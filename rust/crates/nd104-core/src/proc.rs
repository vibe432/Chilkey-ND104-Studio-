//! Starting helper programs (compiler, dfu-util, reg, powershell...) without a console window.
//! On Windows a GUI program that starts a console program gets a new terminal window for it, and gcc alone
//! starts four more (cc1, as, collect2, ld): measuring the screen space once opened ~90 windows. Every program
//! this project starts goes through here.
use std::ffi::OsStr;
use std::process::Command;

/// CREATE_NO_WINDOW: the child gets a hidden console, and the programs it starts share it.
#[cfg(windows)]
pub const NO_WINDOW: u32 = 0x0800_0000;

/// `Command::new(prog)` that never shows a window (Windows), plain elsewhere.
pub fn command(prog: impl AsRef<OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(prog);
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; c.creation_flags(NO_WINDOW); }
    c
}

/// The same, started detached from us (keeps running after we exit).
pub fn detached(prog: impl AsRef<OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(prog);
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; c.creation_flags(NO_WINDOW | 0x0000_0008); }   // + DETACHED_PROCESS
    c
}

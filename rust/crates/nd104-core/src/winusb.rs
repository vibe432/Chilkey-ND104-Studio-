//! Windows: put Microsoft's own WinUSB driver on the keyboard's or screen's update-mode device, so dfu-util can talk to
//! it, with no Zadig. It is the same as Device Manager -> Update driver -> Browse -> Let me pick -> Universal Serial Bus
//! devices -> "WinUSB Device": the driver is Windows' built-in C:\Windows\INF\winusb.inf (signed by Microsoft), so no
//! certificate or driver package of ours is ever installed. Needs administrator rights: Studio runs
//! `nd104.exe winusb <vid> <pid> <result file>` through the Windows "run as administrator" prompt (`install_elevated`).
//! The device has to be plugged in (in update mode) at the time.
use std::path::{Path, PathBuf};
use windows::core::{w, PCWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Foundation::*;

/// Windows' own class for "Universal Serial Bus devices" (what winusb.inf installs into).
const USB_DEVICE_CLASS: &str = "{88BAE032-5A81-49F0-BC3D-A4FF138216D6}";

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }

fn hwids(devs: HDEVINFO, dev: &SP_DEVINFO_DATA) -> Vec<String> {
    let mut buf = [0u8; 4096];
    if unsafe { SetupDiGetDeviceRegistryPropertyW(devs, dev, SPDRP_HARDWAREID, None, Some(&mut buf), None) }.is_err() { return vec![]; }
    let u: Vec<u16> = buf.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16_lossy(&u).split('\0').filter(|s| !s.is_empty()).map(|s| s.to_uppercase()).collect()
}

/// Does this hardware id list belong to the whole USB device vid:pid (not one interface of a composite device)?
fn matches(ids: &[String], vid: u16, pid: u16) -> bool {
    let want = format!("USB\\VID_{vid:04X}&PID_{pid:04X}");
    ids.iter().any(|s| (s == &want || s.starts_with(&format!("{want}&REV_"))) && !s.contains("&MI_"))
}

/// The drivers dfu-util can work through.
fn usable(service: &str) -> bool { ["winusb", "libusbk", "libusb0"].contains(&service.to_lowercase().as_str()) }

/// Is vid:pid plugged in, and does it have a driver dfu-util can use? None = not plugged in. Needs no administrator rights.
pub fn has_driver(vid: u16, pid: u16) -> Option<bool> {
    unsafe {
        let devs = SetupDiGetClassDevsW(None, w!("USB"), HWND::default(), DIGCF_PRESENT | DIGCF_ALLCLASSES).ok()?;
        let r = find(devs, vid, pid).map(|dev| {
            let mut buf = [0u8; 512];
            let _ = SetupDiGetDeviceRegistryPropertyW(devs, &dev, SPDRP_SERVICE, None, Some(&mut buf), None);   // fails when there is no driver
            let u: Vec<u16> = buf.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
            usable(&String::from_utf16_lossy(&u))
        });
        let _ = SetupDiDestroyDeviceInfoList(devs);
        r
    }
}

unsafe fn find(devs: HDEVINFO, vid: u16, pid: u16) -> Option<SP_DEVINFO_DATA> {
    for i in 0.. {
        let mut d = SP_DEVINFO_DATA { cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
        if SetupDiEnumDeviceInfo(devs, i, &mut d).is_err() { break; }
        if matches(&hwids(devs, &d), vid, pid) { return Some(d); }
    }
    None
}

/// Install WinUSB on the plugged-in device vid:pid. Must run as administrator. Ok(text) says what was done.
pub fn install(vid: u16, pid: u16) -> Result<String, String> {
    let inf = PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())).join("INF").join("winusb.inf");
    if !inf.exists() { return Err(format!("{} is missing (Windows 7 or older?): use Zadig instead", inf.display())); }
    unsafe {
        let devs = SetupDiGetClassDevsW(None, w!("USB"), HWND::default(), DIGCF_PRESENT | DIGCF_ALLCLASSES)
            .map_err(|e| format!("couldn't list the USB devices: {e}"))?;
        let r = install_in(devs, vid, pid, &inf);
        let _ = SetupDiDestroyDeviceInfoList(devs);
        r
    }
}

unsafe fn install_in(devs: HDEVINFO, vid: u16, pid: u16, inf: &Path) -> Result<String, String> {
    let mut dev = find(devs, vid, pid)
        .ok_or_else(|| format!("no USB device {vid:04X} {pid:04X} is plugged in right now (it only exists while in update mode)"))?;
    // a device with no driver has no class yet: give it "Universal Serial Bus devices" so winusb.inf's driver is offered
    let cls: Vec<u8> = wide(USB_DEVICE_CLASS).iter().flat_map(|c| c.to_le_bytes()).collect();
    let _ = SetupDiSetDeviceRegistryPropertyW(devs, &mut dev, SPDRP_CLASSGUID, Some(&cls));
    let mut p = SP_DEVINSTALL_PARAMS_W { cbSize: std::mem::size_of::<SP_DEVINSTALL_PARAMS_W>() as u32, ..std::mem::zeroed() };
    SetupDiGetDeviceInstallParamsW(devs, Some(&dev), &mut p).map_err(|e| format!("install settings: {e}"))?;
    let path = wide(&inf.to_string_lossy());
    if path.len() > p.DriverPath.len() { return Err("Windows folder path too long".into()); }
    p.DriverPath = [0; 260];
    p.DriverPath[..path.len()].copy_from_slice(&path);
    p.Flags |= DI_ENUMSINGLEINF;
    p.FlagsEx |= DI_FLAGSEX_ALLOWEXCLUDEDDRVS;
    SetupDiSetDeviceInstallParamsW(devs, Some(&dev), &p).map_err(|e| format!("install settings: {e}"))?;
    SetupDiBuildDriverInfoList(devs, Some(&mut dev), SPDIT_CLASSDRIVER).map_err(|e| format!("reading winusb.inf: {e}"))?;
    // pick "WinUSB Device" (the first entry if none says WinUSB)
    let mut chosen = None;
    for n in 0.. {
        let mut d = SP_DRVINFO_DATA_V2_W { cbSize: std::mem::size_of::<SP_DRVINFO_DATA_V2_W>() as u32, ..std::mem::zeroed() };
        if SetupDiEnumDriverInfoW(devs, Some(&dev), SPDIT_CLASSDRIVER, n, &mut d).is_err() { break; }
        let desc = String::from_utf16_lossy(&d.Description).trim_end_matches('\0').to_string();
        let winusb = desc.to_lowercase().contains("winusb");
        if chosen.is_none() || winusb { chosen = Some((d, desc)); }
        if winusb { break; }
    }
    let (mut drv, desc) = chosen.ok_or("winusb.inf offered no driver for this device")?;
    SetupDiSetSelectedDriverW(devs, Some(&mut dev), Some(&mut drv)).map_err(|e| format!("selecting {desc}: {e}"))?;
    let mut reboot = BOOL(0);
    DiInstallDevice(HWND::default(), devs, &dev, Some(&drv), DIINSTALLDEVICE_FLAGS(0), Some(&mut reboot))
        .map_err(|e| format!("installing {desc}: {e}"))?;
    Ok(format!("installed Windows' {desc} driver for {vid:04X} {pid:04X}{}", if reboot.as_bool() { " (Windows asks for a restart)" } else { "" }))
}

/// Run `install` as administrator: Windows shows its "Do you want to allow this app to make changes" prompt once.
/// Uses nd104.exe (the engine) next to this program.
pub fn install_elevated(vid: u16, pid: u16) -> Result<String, String> {
    use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SEE_MASK_NO_CONSOLE, SHELLEXECUTEINFOW};
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = me.with_file_name("nd104.exe");
    if !exe.exists() { return Err(format!("{} not found", exe.display())); }
    let out = std::env::temp_dir().join(format!("nd104-winusb-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&out);
    let file = wide(&exe.to_string_lossy());
    let args = wide(&format!("winusb {vid:04x} {pid:04x} \"{}\"", out.display()));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NO_CONSOLE,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        nShow: 0, // hidden
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut info).map_err(|e| format!("the administrator prompt was refused or failed ({e})"))?;
        if info.hProcess.is_invalid() { return Err("no process".into()); }
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 1u32;
        let _ = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        let text = std::fs::read_to_string(&out).unwrap_or_default();
        let _ = std::fs::remove_file(&out);
        if code == 0 { Ok(text) } else { Err(if text.is_empty() { format!("the driver helper failed (code {code})") } else { text }) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drivers_dfu_util_can_use() {
        for s in ["WinUSB", "WINUSB", "libusbK", "libusb0"] { assert!(usable(s), "{s}"); }
        for s in ["", "usbccgp", "HidUsb", "CH375_A64"] { assert!(!usable(s), "{s}"); }
    }

    #[test]
    fn whole_device_only() {
        let ids = |s: &str| vec![s.to_string()];
        assert!(matches(&ids("USB\\VID_5542&PID_0104&REV_0100"), 0x5542, 0x0104));
        assert!(matches(&ids("USB\\VID_5542&PID_0104"), 0x5542, 0x0104));
        assert!(!matches(&ids("USB\\VID_5542&PID_0104&MI_00"), 0x5542, 0x0104));
        assert!(!matches(&ids("USB\\VID_5542&PID_0001"), 0x5542, 0x0104));
    }

    #[test]
    fn a_device_that_is_not_there() { assert_eq!(has_driver(0x5542, 0xFFFE), None); }
}

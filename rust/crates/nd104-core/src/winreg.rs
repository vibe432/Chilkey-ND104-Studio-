//! Windows: the registry (current user only), shortcuts and the Bluetooth radio, through Windows' own APIs - no
//! reg.exe, no PowerShell (helper programs started by an unsigned app are what antivirus programs flag).
use windows::core::{Interface, HSTRING, PCWSTR};
use windows::Win32::System::Registry::*;

fn w(s: &str) -> HSTRING { HSTRING::from(s) }
fn ok(e: windows::Win32::Foundation::WIN32_ERROR) -> std::io::Result<()> {
    if e.is_ok() { Ok(()) } else { Err(std::io::Error::from_raw_os_error(e.0 as i32)) }
}

/// HKCU\<key> value <name> (None = the default value) = text.
pub fn set_str(key: &str, name: Option<&str>, value: &str) -> std::io::Result<()> {
    let data: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    let n = name.map(w);
    unsafe {
        ok(RegSetKeyValueW(HKEY_CURRENT_USER, &w(key), n.as_ref().map(|x| PCWSTR(x.as_ptr())).unwrap_or(PCWSTR::null()), REG_SZ.0,
            Some(data.as_ptr() as *const _), (data.len() * 2) as u32))
    }
}
/// HKCU\<key> value <name> as text (None = missing).
pub fn get_str(key: &str, name: &str) -> Option<String> {
    let mut buf = vec![0u16; 2048];
    let mut len = (buf.len() * 2) as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, &w(key), &w(name), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut len)) };
    if r.is_err() { return None; }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
    Some(String::from_utf16_lossy(&buf[..n]))
}
/// HKCU\<key> value <name> = a number.
pub fn set_dword(key: &str, name: &str, value: u32) -> std::io::Result<()> {
    unsafe { ok(RegSetKeyValueW(HKEY_CURRENT_USER, &w(key), &w(name), REG_DWORD.0, Some(&value as *const u32 as *const _), 4)) }
}
pub fn delete_value(key: &str, name: &str) -> std::io::Result<()> {
    unsafe { ok(RegDeleteKeyValueW(HKEY_CURRENT_USER, &w(key), &w(name))) }
}
/// Remove HKCU\<key> and everything under it.
pub fn delete_tree(key: &str) -> std::io::Result<()> {
    unsafe { ok(RegDeleteTreeW(HKEY_CURRENT_USER, &w(key))).and_then(|_| ok(RegDeleteKeyW(HKEY_CURRENT_USER, &w(key)))).or(Ok(())) }
}

/// A .lnk shortcut to `target` (working folder `dir`), made with the Windows shell's own IShellLink.
pub fn shortcut(lnk: &std::path::Path, target: &std::path::Path, dir: &std::path::Path) -> std::io::Result<()> {
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Shell::*;
    let e = |x: windows::core::Error| std::io::Error::other(x.to_string());
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(e)?;
        link.SetPath(&w(&target.display().to_string())).map_err(e)?;
        link.SetWorkingDirectory(&w(&dir.display().to_string())).map_err(e)?;
        let file: IPersistFile = link.cast().map_err(e)?;
        file.Save(&w(&lnk.display().to_string()), true).map_err(e)?;
    }
    Ok(())
}

/// Delete a file now, or (if it's in use, e.g. this running program) when Windows next starts.
pub fn delete_soon(path: &std::path::Path) {
    use windows::Win32::Storage::FileSystem::*;
    if std::fs::remove_file(path).is_ok() || std::fs::remove_dir(path).is_ok() { return; }
    unsafe { let _ = MoveFileExW(&w(&path.display().to_string()), PCWSTR::null(), MOVEFILE_DELAY_UNTIL_REBOOT); }
}

/// The Bluetooth radio: read it, or switch it on / off (Windows.Devices.Radios).
pub fn bluetooth_radio(set: Option<bool>) -> Option<bool> {
    use windows::Devices::Radios::*;
    let radios = Radio::GetRadiosAsync().ok()?.get().ok()?;
    let r = (0..radios.Size().ok()?).filter_map(|i| radios.GetAt(i).ok()).find(|r| r.Kind().ok() == Some(RadioKind::Bluetooth))?;
    if let Some(on) = set { let _ = r.SetStateAsync(if on { RadioState::On } else { RadioState::Off }).ok()?.get(); }
    Some(r.State().ok()? == RadioState::On)
}

/// Windows' own Open dialog (comdlg32). `filter` = (label, "*.gif;*.png") pairs. None = cancelled.
pub fn pick_file(title: &str, filter: &[(&str, &str)]) -> Option<std::path::PathBuf> {
    use windows::Win32::UI::Controls::Dialogs::*;
    unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED); }
    let mut f: Vec<u16> = Vec::new();
    for (label, pat) in filter { f.extend(label.encode_utf16()); f.push(0); f.extend(pat.encode_utf16()); f.push(0); }
    f.push(0);
    let t: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let mut buf = vec![0u16; 1024];
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: PCWSTR(f.as_ptr()),
        lpstrFile: windows::core::PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrTitle: PCWSTR(t.as_ptr()),
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER,
        ..Default::default()
    };
    if !unsafe { GetOpenFileNameW(&mut ofn) }.as_bool() { return None; }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
    Some(std::path::PathBuf::from(String::from_utf16_lossy(&buf[..n])))
}

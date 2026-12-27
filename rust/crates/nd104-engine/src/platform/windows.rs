//! Windows: media via the system media controls (GSMTC: Spotify and most players),
//! knob/typing capture via a low-level keyboard hook (only while the knob is in computer mode or something is being
//! typed into a screen; never counting or keeping keys otherwise), autostart via the Run key (registry API).
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use ::windows::Media::Control::{GlobalSystemMediaTransportControlsSessionManager as Manager,
                              GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status};
use ::windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
use ::windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use ::windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Default)]
pub struct Gsmtc { last_art_title: String, art: Art }

fn session() -> Option<::windows::Media::Control::GlobalSystemMediaTransportControlsSession> {
    Manager::RequestAsync().ok()?.get().ok()?.GetCurrentSession().ok()
}

fn read_thumb(r: IRandomAccessStreamReference) -> Option<Vec<u8>> {
    let s = r.OpenReadAsync().ok()?.get().ok()?;
    let size = s.Size().ok()? as u32;
    let reader = DataReader::CreateDataReader(&s).ok()?;
    reader.LoadAsync(size).ok()?.get().ok()?;
    let mut buf = vec![0u8; size as usize];
    reader.ReadBytes(&mut buf).ok()?;
    Some(buf)
}

impl Media for Gsmtc {
    fn now(&mut self) -> Option<Track> {
        let s = session()?;
        let props = s.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
        let title = props.Title().ok()?.to_string();
        if title.is_empty() { return None; }
        let artist = props.Artist().map(|a| a.to_string()).unwrap_or_default();
        let info = s.GetPlaybackInfo().ok()?;
        let playing = info.PlaybackStatus().ok() == Some(Status::Playing);
        let tl = s.GetTimelineProperties().ok()?;
        let ticks = |t: ::windows::Foundation::TimeSpan| (t.Duration / 10_000_000).max(0) as u32;
        if title != self.last_art_title {                    // the thumbnail is read once per song
            self.last_art_title = title.clone();
            self.art = props.Thumbnail().ok().and_then(read_thumb).map(Art::Bytes).unwrap_or_default();
        }
        Some(Track { title, artist, playing, pos_s: tl.Position().map(ticks).unwrap_or(0),
                     dur_s: tl.EndTime().map(ticks).unwrap_or(0), art: self.art.clone() })
    }
    fn command(&mut self, cmd: &str) {
        if let Some(s) = session() {
            let _ = match cmd { "next" => s.TrySkipNextAsync(), "previous" => s.TrySkipPreviousAsync(), _ => s.TryTogglePlayPauseAsync() }
                .and_then(|op| op.get());
        }
    }
    fn shuffle(&mut self) -> Option<bool> {
        session()?.GetPlaybackInfo().ok()?.IsShuffleActive().ok()?.Value().ok()
    }
    fn set_shuffle(&mut self, on: bool) {
        if let Some(s) = session() { let _ = s.TryChangeShuffleActiveAsync(on).and_then(|o| o.get()); }
    }
}

// ---------------------------------------------------------------- low-level keyboard hook
static KNOB: AtomicBool = AtomicBool::new(false);
static TYPING: AtomicBool = AtomicBool::new(false);
/// Regular mode with the original keyboard firmware: watch for Calc + knob press only (see `watch_combo`).
static WATCH: AtomicBool = AtomicBool::new(false);
static CALC_DOWN: AtomicBool = AtomicBool::new(false);
static COMBO_UP: AtomicBool = AtomicBool::new(false);

pub fn watch_combo(on: bool) {
    if on != WATCH.load(Ordering::Relaxed) { WATCH.store(on, Ordering::Relaxed); need(); }
}
static TX: OnceLock<crossbeam_channel::Sender<KeyEvent>> = OnceLock::new();
/// The hook thread while the hook is installed (0 = not installed).
static HOOK_THREAD: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// Why the hook isn't there (None = working).
static HOOK_PROBLEM: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
/// Our own key presses (pass_key) carry this mark, so the hook lets them through instead of catching them again.
const MARK: usize = 0x4E44_3130;   // "ND10"

/// Windows virtual key -> evdev code (what the engine understands).
fn vk_to_evdev(vk: u32) -> Option<u16> {
    Some(match vk {
        0xAF => KEY_VOLUMEUP, 0xAE => KEY_VOLUMEDOWN, 0xAD => KEY_MUTE, 0xB7 => KEY_CALC, 0xB3 => KEY_PLAYPAUSE,
        0xB0 => KEY_NEXTSONG, 0xB1 => KEY_PREVIOUSSONG,
        0x1B => KEY_ESC, 0x08 => KEY_BACKSPACE, 0x09 => KEY_TAB, 0x0D => KEY_ENTER, 0x20 => KEY_SPACE, 0x14 => KEY_CAPS,
        0xA0 => KEY_LSHIFT, 0xA1 => KEY_RSHIFT, 0x10 => KEY_LSHIFT, 0xA2 => KEY_LCTRL, 0xA3 => KEY_RCTRL, 0x11 => KEY_LCTRL,
        0x26 => KEY_UP, 0x28 => KEY_DOWN, 0x25 => KEY_LEFT, 0x27 => KEY_RIGHT, 0x2E => KEY_DELETE,
        0x30 => 11, 0x31..=0x39 => (vk - 0x31 + 2) as u16,
        0x41..=0x5A => {
            const QWERTY: &str = "qwertyuiopasdfghjklzxcvbnm";
            const CODES: [u16; 26] = [16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 30, 31, 32, 33, 34, 35, 36, 37, 38, 44, 45, 46, 47, 48, 49, 50];
            let c = (b'a' + (vk - 0x41) as u8) as char;
            CODES[QWERTY.find(c)?]
        }
        0xBD => 12, 0xBB => 13, 0xDB => 26, 0xDD => 27, 0xBA => 39, 0xDE => 40, 0xC0 => 41, 0xDC => 43, 0xBC => 51, 0xBE => 52, 0xBF => 53,
        _ => return None,
    })
}

/// The knob's keys back to Windows virtual keys (for pass_key).
fn evdev_to_vk(code: u16) -> Option<u16> {
    Some(match code {
        KEY_VOLUMEUP => 0xAF, KEY_VOLUMEDOWN => 0xAE, KEY_MUTE => 0xAD, KEY_CALC => 0xB7, KEY_PLAYPAUSE => 0xB3,
        KEY_NEXTSONG => 0xB0, KEY_PREVIOUSSONG => 0xB1,
        _ => return None,
    })
}

/// The knob's keys, as Linux holds them (KNOB_CODES there): volume, mute, Calculator (knob press), play, next, previous.
const KNOB_VKS: [u32; 7] = [0xAF, 0xAE, 0xAD, 0xB7, 0xB3, 0xB0, 0xB1];

unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let k = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        if k.dwExtraInfo == MARK { return CallNextHookEx(None, code, wparam, lparam); }   // our own pass_key: let it through
        let down = wparam.0 as u32 == WM_KEYDOWN || wparam.0 as u32 == WM_SYSKEYDOWN;
        let is_knob = KNOB_VKS.contains(&k.vkCode);
        if !KNOB.load(Ordering::Relaxed) && !TYPING.load(Ordering::Relaxed) && WATCH.load(Ordering::Relaxed) {
            // regular mode: everything goes to the computer, except the knob press while Calc is held (switch back)
            if k.vkCode == 0xB7 { CALC_DOWN.store(down, Ordering::Relaxed); }
            if k.vkCode == 0xAD && (CALC_DOWN.load(Ordering::Relaxed) || (!down && COMBO_UP.load(Ordering::Relaxed))) {
                COMBO_UP.store(down, Ordering::Relaxed);
                if down {
                    if let Some(tx) = TX.get() {
                        let _ = tx.send(KeyEvent { source: Source::Knob, code: KEY_CALC, value: 1 });
                        let _ = tx.send(KeyEvent { source: Source::Knob, code: KEY_MUTE, value: 1 });
                        let _ = tx.send(KeyEvent { source: Source::Knob, code: KEY_CALC, value: 0 });
                    }
                }
                return LRESULT(1);
            }
            return CallNextHookEx(None, code, wparam, lparam);
        }
        let swallow = (is_knob && KNOB.load(Ordering::Relaxed)) || TYPING.load(Ordering::Relaxed);
        if swallow {
            if let (Some(tx), Some(c)) = (TX.get(), vk_to_evdev(k.vkCode)) {
                let _ = tx.send(KeyEvent { source: if is_knob { Source::Knob } else { Source::Typing }, code: c, value: down as i32 });
            }
            return LRESULT(1);                                   // the computer never sees it
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

pub struct Hook { rx: crossbeam_channel::Receiver<KeyEvent> }

impl Hook {
    /// Nothing is hooked yet: the hook goes in only while it's needed (see `need`).
    pub fn start() -> Hook {
        let (tx, rx) = crossbeam_channel::unbounded();
        let _ = TX.set(tx);
        Hook { rx }
    }
}

/// Install the hook when the knob is held for the screen or a screen takes typing, take it out again when neither is.
fn need() {
    use ::windows::Win32::System::Threading::GetCurrentThreadId;
    let want = KNOB.load(Ordering::Relaxed) || TYPING.load(Ordering::Relaxed) || WATCH.load(Ordering::Relaxed);
    let t = HOOK_THREAD.load(Ordering::Relaxed);
    if want && t == 0 {
        *HOOK_PROBLEM.lock().unwrap() = None;
        let (ready_tx, ready_rx) = crossbeam_channel::bounded::<bool>(1);
        std::thread::Builder::new().name("keyboard-hook".into()).spawn(move || unsafe {
            use ::windows::Win32::System::LibraryLoader::GetModuleHandleW;
            // a low-level hook wants our module handle (a null one is refused on some Windows versions)
            let module = GetModuleHandleW(None).map(|m| ::windows::Win32::Foundation::HINSTANCE(m.0)).unwrap_or_default();
            let h = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), module, 0) {
                Ok(h) => { nd104_core::say!("knob: keyboard hook installed (while the knob or typing is held)"); h }
                Err(e) => {
                    nd104_core::say!("knob: ERROR keyboard hook refused by Windows: {e} - the knob can't drive the screen pages");
                    *HOOK_PROBLEM.lock().unwrap() = Some(format!("Windows refused the keyboard hook ({e})"));
                    let _ = ready_tx.send(false);
                    return;
                }
            };
            HOOK_THREAD.store(GetCurrentThreadId(), Ordering::Relaxed);
            let _ = ready_tx.send(true);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {        // ends on WM_QUIT (not needed any more)
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let _ = UnhookWindowsHookEx(h);
            HOOK_THREAD.store(0, Ordering::Relaxed);
            nd104_core::say!("knob: keyboard hook removed");
        }).ok();
        let _ = ready_rx.recv_timeout(std::time::Duration::from_secs(2));
    } else if !want && t != 0 {
        unsafe { let _ = PostThreadMessageW(t, WM_QUIT, WPARAM(0), LPARAM(0)); }
    }
}

fn hook_ok() -> bool { HOOK_PROBLEM.lock().unwrap().is_none() }

impl Input for Hook {
    fn grab_knob(&mut self, on: bool) -> bool {
        if on != KNOB.load(Ordering::Relaxed) { nd104_core::say!("knob: {} the knob", if on { "holding" } else { "releasing" }); }
        KNOB.store(on, Ordering::Relaxed);
        need();
        !on || hook_ok()
    }
    fn grab_typing(&mut self, on: bool) -> bool { TYPING.store(on, Ordering::Relaxed); need(); !on || hook_ok() }
    fn knob_held(&self) -> bool { KNOB.load(Ordering::Relaxed) }
    fn typing_held(&self) -> bool { TYPING.load(Ordering::Relaxed) }
    fn poll(&mut self, timeout: std::time::Duration) -> Vec<KeyEvent> {
        let mut v: Vec<KeyEvent> = self.rx.recv_timeout(timeout).into_iter().collect();
        v.extend(self.rx.try_iter());
        v
    }
    fn problem(&self) -> Option<String> { HOOK_PROBLEM.lock().unwrap().clone() }
    fn can_pass(&mut self) -> bool { true }
    /// Send a knob key on to Windows (marked, so our hook doesn't catch it again) - what uinput does on Linux.
    fn pass_key(&mut self, code: u16, value: i32) -> bool {
        use ::windows::Win32::UI::Input::KeyboardAndMouse::*;
        let Some(vk) = evdev_to_vk(code) else { return false };
        if value == 2 { return true; }                               // Windows repeats on its own
        let mut flags = KEYEVENTF_EXTENDEDKEY;
        if value == 0 { flags |= KEYEVENTF_KEYUP; }
        let input = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT {
            wVk: VIRTUAL_KEY(vk), wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: MARK } } };
        unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32) == 1 }
    }
}

pub fn autostart(exe: &std::path::Path, on: bool) -> std::io::Result<String> {
    let key = r"Software\Microsoft\Windows\CurrentVersion\Run";
    if on { nd104_core::winreg::set_str(key, Some("ND104"), &format!("\"{}\" daemon", exe.display()))?; }
    else { let _ = nd104_core::winreg::delete_value(key, "ND104"); }
    Ok(format!(r"HKCU\{key}\ND104"))
}

// ---------------------------------------------------------------- what the computer plays (visualizer)
/// Capture everything Windows plays on the default speakers (WASAPI loopback: every app, browsers, Spotify, the
/// Android subsystem...) and hand mono samples to `got` with the sample rate. Returns when the default speakers
/// change or something fails (the caller starts it again).
pub fn loopback(got: &mut dyn FnMut(&[f32], u32)) -> Result<(), String> {
    use ::windows::Win32::Media::Audio::*;
    use ::windows::Win32::System::Com::*;
    let e = |w: &'static str| move |x: ::windows::core::Error| format!("{w}: {x}");
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(e("device list"))?;
        let dev = en.GetDefaultAudioEndpoint(eRender, eConsole).map_err(e("no speakers"))?;
        let dev_id = |d: &IMMDevice| d.GetId().ok().map(|p| { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); s });
        let id = dev_id(&dev);
        let client: IAudioClient = dev.Activate(CLSCTX_ALL, None).map_err(e("open speakers"))?;
        let fmt = client.GetMixFormat().map_err(e("mix format"))?;
        let f = *fmt;
        let (ch, rate, bits, tag) = (f.nChannels.max(1) as usize, f.nSamplesPerSec, f.wBitsPerSample, f.wFormatTag as u32);
        let float = tag == 3 || (tag == ::windows::Win32::Media::KernelStreaming::WAVE_FORMAT_EXTENSIBLE && bits == 32);
        let r = client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 2_000_000, 0, fmt, None);
        CoTaskMemFree(Some(fmt as _));
        r.map_err(e("start capture"))?;
        let cap: IAudioCaptureClient = client.GetService().map_err(e("capture service"))?;
        client.Start().map_err(e("start"))?;
        nd104_core::say!("visualizer: capturing what Windows plays ({rate} Hz, {ch} ch, {bits}-bit{})", if float { " float" } else { "" });
        let mut mono: Vec<f32> = Vec::with_capacity(4096);
        let mut checked = std::time::Instant::now();
        loop {
            std::thread::sleep(std::time::Duration::from_millis(15));
            let mut n = cap.GetNextPacketSize().map_err(e("read"))?;
            while n > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut::<u8>(), 0u32, 0u32);
                cap.GetBuffer(&mut data, &mut frames, &mut flags, None, None).map_err(e("read"))?;
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null();
                for i in 0..frames as usize {
                    let mut acc = 0f32;
                    if !silent {
                        for c in 0..ch {
                            let k = i * ch + c;
                            acc += match (float, bits) {
                                (true, _) => *(data as *const f32).add(k),
                                (false, 16) => *(data as *const i16).add(k) as f32 / 32768.0,
                                (false, 32) => *(data as *const i32).add(k) as f32 / 2147483648.0,
                                (false, 24) => { let p = data.add(k * 3); (((*p as i32) << 8 | (*p.add(1) as i32) << 16 | (*p.add(2) as i32) << 24) >> 8) as f32 / 8388608.0 }
                                _ => 0.0,
                            };
                        }
                    }
                    mono.push(acc / ch as f32);
                }
                cap.ReleaseBuffer(frames).map_err(e("read"))?;
                n = cap.GetNextPacketSize().map_err(e("read"))?;
            }
            // about 46 ms of sound at a time (the same window as Linux: 1024 samples at 22 kHz)
            let win = (rate as usize / 22).max(256);
            while mono.len() >= win { got(&mono[..win], rate); mono.drain(..win); }
            if checked.elapsed() > std::time::Duration::from_secs(3) {   // speakers switched (headphones...): start again on the new ones
                checked = std::time::Instant::now();
                if en.GetDefaultAudioEndpoint(eRender, eConsole).ok().and_then(|d| dev_id(&d)) != id {
                    let _ = client.Stop();
                    nd104_core::say!("visualizer: the speakers changed, capturing the new ones");
                    return Ok(());
                }
            }
        }
    }
}

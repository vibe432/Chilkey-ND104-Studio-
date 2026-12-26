//! Local link so other programs (Chilkey ND104 Studio, the nd104 engine) can talk to the emulated
//! keyboard exactly like to the real one's USB vendor interface (VIA/raw HID, 32-byte reports).
//!
//! TCP on 127.0.0.1 only (port 47104, or $ND104_EMU_PORT). Frames both ways: kind u8, len u16 LE, bytes.
//!   client -> emulator: 1 = OUT report (32 bytes), 2 = "are you plugged in?"
//!   emulator -> client: 1 = IN report (32 bytes), 2 = [connected 0/1, configured 0/1, link 1 USB / 2 Bluetooth / 3 2.4G]
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub const DEFAULT_PORT: u16 = 47104;
/// The showcase emulator's link (Studio's Showcase page), beside the testing one.
pub const SHOWCASE_PORT: u16 = 47105;

pub fn port() -> u16 {
    std::env::var("ND104_EMU_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(DEFAULT_PORT)
}

pub fn write_frame(s: &mut impl Write, kind: u8, data: &[u8]) -> std::io::Result<()> {
    let mut b = Vec::with_capacity(3 + data.len());
    b.push(kind);
    b.extend_from_slice(&(data.len() as u16).to_le_bytes());
    b.extend_from_slice(data);
    s.write_all(&b)
}

pub fn read_frame(s: &mut impl Read) -> std::io::Result<(u8, Vec<u8>)> {
    let mut h = [0u8; 3];
    s.read_exact(&mut h)?;
    let mut d = vec![0u8; u16::from_le_bytes([h[1], h[2]]) as usize];
    s.read_exact(&mut d)?;
    Ok((h[0], d))
}

#[derive(Clone)]
pub struct Bridge {
    /// OUT reports from clients, for the emulator thread to feed to the virtual USB host.
    pub inbox: Arc<Mutex<VecDeque<Vec<u8>>>>,
    clients: Arc<Mutex<Vec<(u64, TcpStream)>>>,
    next_id: Arc<AtomicU64>,
    /// Cable plugged in / host configured (kept up to date by the emulator thread).
    pub plugged: Arc<AtomicBool>,
    pub configured: Arc<AtomicBool>,
    /// Which link the PC reaches the keyboard over: 1 USB, 2 Bluetooth, 3 2.4G.
    pub kind: Arc<std::sync::atomic::AtomicU8>,
    /// Counters for the status line.
    pub reports_in: Arc<AtomicU64>,
    pub reports_out: Arc<AtomicU64>,
    pub port: u16,
}

impl Bridge {
    /// Start listening. Fails if the port is taken (e.g. another emulator is already running).
    pub fn start() -> std::io::Result<Bridge> { Self::start_on(port()) }

    /// Start listening on this port.
    pub fn start_on(port: u16) -> std::io::Result<Bridge> {
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        let b = Bridge {
            inbox: Default::default(),
            clients: Default::default(),
            next_id: Default::default(),
            plugged: Arc::new(AtomicBool::new(true)),
            configured: Arc::new(AtomicBool::new(false)),
            kind: Arc::new(std::sync::atomic::AtomicU8::new(1)),
            reports_in: Default::default(),
            reports_out: Default::default(),
            port,
        };
        let bb = b.clone();
        std::thread::Builder::new().name("emu-bridge".into()).spawn(move || {
            for conn in listener.incoming().flatten() {
                let _ = conn.set_nodelay(true);
                let id = bb.next_id.fetch_add(1, Ordering::Relaxed);
                if let Ok(w) = conn.try_clone() {
                    bb.clients.lock().unwrap().push((id, w));
                }
                let c = bb.clone();
                std::thread::spawn(move || {
                    c.serve(conn);
                    c.clients.lock().unwrap().retain(|(i, _)| *i != id); // closed: forget it
                });
            }
        })?;
        Ok(b)
    }

    fn serve(&self, mut conn: TcpStream) {
        while let Ok((kind, data)) = read_frame(&mut conn) {
            match kind {
                1 => {
                    if !(self.plugged.load(Ordering::Relaxed) && self.configured.load(Ordering::Relaxed)) {
                        let _ = conn.shutdown(std::net::Shutdown::Both);   // no device: the write fails
                        break;
                    }
                    self.reports_out.fetch_add(1, Ordering::Relaxed);
                    let mut d = data;
                    d.resize(32, 0);
                    self.inbox.lock().unwrap().push_back(d);
                }
                2 => {
                    let st = [self.plugged.load(Ordering::Relaxed) as u8, self.configured.load(Ordering::Relaxed) as u8, self.kind.load(Ordering::Relaxed)];
                    if write_frame(&mut conn, 2, &st).is_err() {
                        break;
                    }
                }
                _ => {}
            }
        }
    }

    /// The cable and USB state from the emulator. Going from connected to not (cable pulled, keyboard reset or
    /// switched off) ends every open connection, like a real unplug: the device disappears and every program
    /// holding it gets an error, then has to find the keyboard again.
    pub fn set_state(&self, plugged: bool, configured: bool) { self.set_link(plugged, configured, 1); }

    /// The same, for any link: `kind` 1 USB, 2 Bluetooth, 3 2.4G. Changing from one link to another also ends
    /// every open connection (on a real PC each link is a different device).
    pub fn set_link(&self, plugged: bool, configured: bool, kind: u8) {
        let was = self.plugged.load(Ordering::Relaxed) && self.configured.load(Ordering::Relaxed);
        let old_kind = self.kind.swap(kind, Ordering::Relaxed);
        self.plugged.store(plugged, Ordering::Relaxed);
        self.configured.store(configured, Ordering::Relaxed);
        if was && (!(plugged && configured) || old_kind != kind) {
            for (_, c) in self.clients.lock().unwrap().drain(..) {
                let _ = c.shutdown(std::net::Shutdown::Both);
            }
        }
    }

    /// An IN report from the keyboard's vendor interface: every connected client gets a copy
    /// (like every open hidraw handle does).
    pub fn send_in(&self, report: &[u8]) {
        self.reports_in.fetch_add(1, Ordering::Relaxed);
        let mut cl = self.clients.lock().unwrap();
        cl.retain_mut(|(_, c)| write_frame(c, 1, report).is_ok());
    }

    pub fn client_count(&self) -> usize {
        self.clients.lock().unwrap().len()
    }
}

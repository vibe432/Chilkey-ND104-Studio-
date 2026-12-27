//! Talk to the engine's remote control (it drives the screen like the real knob). 127.0.0.1 only,
//! with the key from remote.json, which only your user account can read.
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::time::Duration;

/// Send one command to the running engine (used by `nd104 remote ...`).
pub fn send(cmd: &str) -> anyhow::Result<String> {
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(crate::paths::config_dir().join("remote.json")).map_err(|_| anyhow::anyhow!("the engine isn't running"))?)?;
    let port = v["port"].as_u64().unwrap_or(0) as u16;
    let mut s = TcpStream::connect(("127.0.0.1", port)).map_err(|_| anyhow::anyhow!("the engine isn't running"))?;
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    s.write_all(format!("{} {cmd}\n", v["token"].as_str().unwrap_or("")).as_bytes())?;
    let mut out = String::new();
    BufReader::new(&s).read_line(&mut out)?;
    Ok(out.trim().to_string())
}

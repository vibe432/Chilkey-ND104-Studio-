//! Signed update files (`.nd104update`): you send one, the other person opens it, Studio checks it and installs it.
//!
//! An update file is a zip holding
//!     manifest.json   {"version", "notes", "platform", "files": {path: sha256}}
//!     manifest.sig    the Ed25519 signature of manifest.json (64 bytes, hex)
//!     files/<path>    the program files, relative to the program's folder
//!
//! It installs only if the signature matches the public key built into this program, it is for this platform,
//! every file's hash matches, no path leaves the program folder, and it is newer than what is installed (unless
//! forced). Every file it replaces is kept in the updates folder first, so `rollback` puts the last version back.
//! Running programs are swapped safely: the old file is renamed to `<name>.old` (Windows allows that for a running
//! .exe), the new one takes its place, and the .old files go at the next start ([`cleanup_old`]).
//!
//! The screen firmware travels inside Studio, so a new Studio brings new screen features too: after the update,
//! Studio offers to install them on the screen (Apply).
use anyhow::{bail, Context, Result};
use sha2::Digest;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

/// The author's public key (its private half stays with the author: ~/.config/nd104/update_signing_key).
pub const PUBLIC_KEY_HEX: &str = "d586ae821e9637a778f9d89806bdeac4dcca836470756af0f49f03d7433b9838";
pub const EXT: &str = "nd104update";

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Manifest {
    pub version: String,
    #[serde(default)]
    pub notes: String,
    pub platform: String,
    pub files: BTreeMap<String, String>,
}

/// An update file that passed every check, ready to install.
pub struct Update {
    pub manifest: Manifest,
    bytes: Vec<u8>,
}

pub fn current_version() -> &'static str { env!("CARGO_PKG_VERSION") }

pub fn platform() -> &'static str {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) { "windows-x86_64" }
    else if cfg!(all(target_os = "linux", target_arch = "x86_64")) { "linux-x86_64" }
    else if cfg!(all(target_os = "macos", target_arch = "aarch64")) { "macos-aarch64" }
    else if cfg!(target_os = "macos") { "macos-x86_64" }
    else { "other" }
}

/// The folder the running program lives in (where its files are replaced).
pub fn program_dir() -> Result<PathBuf> {
    Ok(std::env::current_exe()?.canonicalize()?.parent().context("program folder")?.to_path_buf())
}

fn backups_root() -> PathBuf { crate::paths::config_dir().join("updates") }

fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
fn unhex(s: &str) -> Result<Vec<u8>> {
    let s = s.trim();
    if s.len() % 2 != 0 { bail!("bad hex"); }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).context("bad hex")).collect()
}
fn sha256(b: &[u8]) -> String { hex(&sha2::Sha256::digest(b)) }

/// "1.2.10" > "1.2.9"; missing parts count as 0.
pub fn version_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let p = |s: &str| s.split(|c: char| c == '.' || c == '-').map(|x| x.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    let (mut x, mut y) = (p(a), p(b));
    let n = x.len().max(y.len());
    x.resize(n, 0); y.resize(n, 0);
    x.cmp(&y)
}

/// A path from a manifest, made safe: relative, no "..", no drive letters; "/" separated.
fn safe_rel(p: &str) -> Result<PathBuf> {
    let path = Path::new(p);
    if p.is_empty() || p.contains('\\') || p.contains(':') { bail!("unsafe path in update: {p}"); }
    let mut out = PathBuf::new();
    for c in path.components() {
        match c { Component::Normal(s) => out.push(s), _ => bail!("unsafe path in update: {p}") }
    }
    Ok(out)
}

fn zip_entry(z: &mut zip::ZipArchive<std::io::Cursor<&[u8]>>, name: &str) -> Result<Vec<u8>> {
    let mut f = z.by_name(name).with_context(|| format!("{name} missing from the update"))?;
    let mut v = Vec::with_capacity(f.size() as usize);
    f.read_to_end(&mut v)?;
    Ok(v)
}

/// Open an update file and check everything (signature, platform, hashes, paths). Nothing is changed.
pub fn open(path: &Path) -> Result<Update> {
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes.as_slice())).context("not an update file (not a zip)")?;
    let man_bytes = zip_entry(&mut z, "manifest.json")?;
    let sig = unhex(&String::from_utf8_lossy(&zip_entry(&mut z, "manifest.sig")?))?;
    let key = ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, unhex(PUBLIC_KEY_HEX)?);
    key.verify(&man_bytes, &sig).map_err(|_| anyhow::anyhow!("this update isn't signed by the ND104 Studio author: not installed"))?;
    let manifest: Manifest = serde_json::from_slice(&man_bytes).context("manifest")?;
    if manifest.platform != platform() {
        bail!("this update is for {}, this computer needs {}", manifest.platform, platform());
    }
    if manifest.files.is_empty() { bail!("the update carries no files"); }
    for (p, want) in &manifest.files {
        safe_rel(p)?;
        let data = zip_entry(&mut z, &format!("files/{p}"))?;
        if &sha256(&data) != want { bail!("{p} in the update is damaged (hash differs): not installed"); }
    }
    drop(z);
    Ok(Update { manifest, bytes })
}

impl Update {
    pub fn is_newer(&self) -> bool { version_cmp(&self.manifest.version, current_version()) == std::cmp::Ordering::Greater }

    /// Install into `dir` (normally [`program_dir`]). Returns the files replaced or added.
    pub fn install_into(&self, dir: &Path, force: bool) -> Result<Vec<String>> {
        if !force && !self.is_newer() {
            bail!("version {} is already installed (this update is {})", current_version(), self.manifest.version);
        }
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(self.bytes.as_slice()))?;
        #[cfg(target_os = "linux")]
        self.check_starts_here(&mut z)?;
        // 1. everything it replaces, copied aside (for rollback), with a note of what was there
        let backup = backups_root().join(format!("backup-{}", current_version()));
        if backup.join("backup.json").exists() {           // this version's files are already kept (an update installed twice
            return self.write_files(dir, &mut z);           // must not replace the originals with the update's own copies)
        }
        let _ = std::fs::remove_dir_all(&backup);
        std::fs::create_dir_all(&backup)?;
        let mut existed = BTreeMap::new();
        for p in self.manifest.files.keys() {
            let dst = dir.join(safe_rel(p)?);
            let had = dst.exists();
            if had {
                let b = backup.join(safe_rel(p)?);
                if let Some(parent) = b.parent() { std::fs::create_dir_all(parent)?; }
                std::fs::copy(&dst, &b).with_context(|| format!("backing up {}", dst.display()))?;
            }
            existed.insert(p.clone(), had);
        }
        std::fs::write(backup.join("backup.json"), serde_json::to_vec_pretty(&serde_json::json!({
            "from_version": current_version(), "to_version": self.manifest.version, "dir": dir, "existed": existed }))?)?;
        self.write_files(dir, &mut z)
    }

    /// Linux: a program built on a newer system may not start on this one, and then Studio couldn't even undo the update.
    /// The system's program loader is asked what each program needs (as `ldd` does; the program itself isn't run).
    #[cfg(target_os = "linux")]
    fn check_starts_here(&self, z: &mut zip::ZipArchive<std::io::Cursor<&[u8]>>) -> Result<()> {
        let dir = backups_root().join("check");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;
        let r = self.manifest.files.keys().filter(|p| is_program(p)).try_for_each(|p| {
            use std::os::unix::fs::PermissionsExt;
            let f = dir.join("program");
            std::fs::write(&f, zip_entry(z, &format!("files/{p}"))?)?;
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755))?;
            if let Some(why) = missing_libraries(&f) { bail!("{p} can't start on this Linux version ({why}); nothing was changed"); }
            Ok(())
        });
        let _ = std::fs::remove_dir_all(&dir);
        r
    }

    // each new file next to its place first, then swapped in (a running program is renamed, not overwritten)
    fn write_files(&self, dir: &Path, z: &mut zip::ZipArchive<std::io::Cursor<&[u8]>>) -> Result<Vec<String>> {
        let mut done = vec![];
        for p in self.manifest.files.keys() {
            let data = zip_entry(z, &format!("files/{p}"))?;
            let dst = dir.join(safe_rel(p)?);
            if let Some(parent) = dst.parent() { std::fs::create_dir_all(parent)?; }
            let tmp = with_suffix(&dst, ".new");
            {
                let mut f = std::fs::File::create(&tmp).with_context(|| format!("writing {} (is the folder writable?)", tmp.display()))?;
                f.write_all(&data)?;
                f.sync_all()?;
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = if dst.exists() { std::fs::metadata(&dst)?.permissions().mode() } else if is_program(p) { 0o755 } else { 0o644 };
                std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(mode))?;
            }
            swap_in(&tmp, &dst)?;
            done.push(p.clone());
        }
        Ok(done)
    }
}

#[cfg(unix)]
fn is_program(p: &str) -> bool { p.ends_with(".exe") || !p.contains('.') }

/// What `program` needs and this system doesn't have (None = it can start, or it couldn't be asked).
#[cfg(target_os = "linux")]
fn missing_libraries(program: &Path) -> Option<String> {
    let o = std::process::Command::new(program).env("LD_TRACE_LOADED_OBJECTS", "1").stdin(std::process::Stdio::null()).output().ok()?;
    let text = format!("{}\n{}", String::from_utf8_lossy(&o.stderr), String::from_utf8_lossy(&o.stdout));
    let line = text.lines().find(|l| l.contains("not found"))?;
    // "...: version `GLIBC_2.43' not found (required by ...)" or "libfoo.so.1 => not found"
    Some(match line.split_once("version `").and_then(|(_, r)| r.split_once('\'')) {
        Some((v, _)) => format!("it needs {v}"),
        None => format!("it needs {}", line.split("=>").next().unwrap_or(line).trim()),
    })
}

fn with_suffix(p: &Path, s: &str) -> PathBuf {
    let mut o = p.as_os_str().to_owned();
    o.push(s);
    PathBuf::from(o)
}

/// Put `new` at `dst`: the old file (maybe a running program) moves to `dst.old` first.
fn swap_in(new: &Path, dst: &Path) -> Result<()> {
    if dst.exists() {
        let old = with_suffix(dst, ".old");
        let _ = std::fs::remove_file(&old);
        std::fs::rename(dst, &old).with_context(|| format!("moving {} aside", dst.display()))?;
        if let Err(e) = std::fs::rename(new, dst) {
            let _ = std::fs::rename(&old, dst);              // put it back as it was
            return Err(e).with_context(|| format!("putting the new {} in place", dst.display()));
        }
    } else {
        std::fs::rename(new, dst).with_context(|| format!("putting {} in place", dst.display()))?;
    }
    Ok(())
}

/// Remove the `.old` files a previous update left (they were running then; they aren't now). Call at start-up.
pub fn cleanup_old() {
    let Ok(dir) = program_dir() else { return };
    let Ok(rd) = std::fs::read_dir(&dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.extension().and_then(|x| x.to_str()) == Some("old") { let _ = std::fs::remove_file(&p); }
    }
}

/// The version the last update replaced, if its backup is kept.
pub fn rollback_available() -> Option<String> {
    newest_backup().and_then(|b| {
        let j: serde_json::Value = serde_json::from_slice(&std::fs::read(b.join("backup.json")).ok()?).ok()?;
        j["from_version"].as_str().map(String::from)
    })
}

fn newest_backup() -> Option<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(backups_root()).ok()?.flatten().map(|e| e.path())
        .filter(|p| p.join("backup.json").exists()).collect();
    v.sort_by_key(|p| std::fs::metadata(p.join("backup.json")).and_then(|m| m.modified()).ok());
    v.pop()
}

/// Put back what the last update replaced (and remove what it added).
pub fn rollback() -> Result<String> {
    let b = newest_backup().context("no earlier version is kept")?;
    let j: serde_json::Value = serde_json::from_slice(&std::fs::read(b.join("backup.json"))?)?;
    let dir = PathBuf::from(j["dir"].as_str().context("backup folder")?);
    for (p, had) in j["existed"].as_object().context("backup list")? {
        let rel = safe_rel(p)?;
        let dst = dir.join(&rel);
        if had.as_bool() == Some(true) {
            let tmp = with_suffix(&dst, ".new");
            std::fs::copy(b.join(&rel), &tmp)?;
            swap_in(&tmp, &dst)?;
        } else if dst.exists() {
            let old = with_suffix(&dst, ".old");
            let _ = std::fs::remove_file(&old);
            std::fs::rename(&dst, &old)?;
        }
    }
    let v = j["from_version"].as_str().unwrap_or("?").to_string();
    std::fs::remove_dir_all(&b)?;
    Ok(v)
}

/// Author side: sign and pack `files` (paths relative to `src`) as version `version` for `platform`.
/// The key file holds the 32-byte Ed25519 seed as hex (the same key the old Python updater made).
pub fn make(version: &str, notes: &str, platform: &str, src: &Path, files: &[String], key_file: &Path, out: &Path) -> Result<PathBuf> {
    let seed = unhex(&std::fs::read_to_string(key_file).with_context(|| format!("signing key {}", key_file.display()))?)?;
    let pair = ring::signature::Ed25519KeyPair::from_seed_unchecked(&seed).map_err(|_| anyhow::anyhow!("bad signing key"))?;
    use ring::signature::KeyPair;
    if hex(pair.public_key().as_ref()) != PUBLIC_KEY_HEX { bail!("this signing key doesn't match the public key built into the program"); }
    let mut man = Manifest { version: version.into(), notes: notes.into(), platform: platform.into(), files: BTreeMap::new() };
    let mut datas = vec![];
    for f in files {
        safe_rel(f)?;
        let d = std::fs::read(src.join(f)).with_context(|| format!("reading {}", src.join(f).display()))?;
        man.files.insert(f.clone(), sha256(&d));
        datas.push((f.clone(), d));
    }
    let man_bytes = serde_json::to_vec_pretty(&man)?;
    let sig = pair.sign(&man_bytes);
    let mut w = zip::ZipWriter::new(std::fs::File::create(out)?);
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    w.start_file("manifest.json", o)?; w.write_all(&man_bytes)?;
    w.start_file("manifest.sig", o)?; w.write_all(hex(sig.as_ref()).as_bytes())?;
    for (f, d) in datas { w.start_file(format!("files/{f}"), o)?; w.write_all(&d)?; }
    w.finish()?;
    Ok(out.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions() {
        assert_eq!(version_cmp("1.2.10", "1.2.9"), std::cmp::Ordering::Greater);
        assert_eq!(version_cmp("1.0", "1.0.0"), std::cmp::Ordering::Equal);
        assert!(safe_rel("../x").is_err() && safe_rel("/etc/x").is_err() && safe_rel("C:/x").is_err() && safe_rel("a\\b").is_err());
        assert!(safe_rel("bin/nd104.exe").is_ok());
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn this_program_starts_here() { assert_eq!(missing_libraries(&std::env::current_exe().unwrap()), None); }
}

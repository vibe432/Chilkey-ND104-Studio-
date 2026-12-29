//! New versions on GitHub: asks the project's Releases page for the newest one and downloads the update file made for
//! this computer. Nothing is installed here: [`crate::update::open`] checks the file (signature, platform, hashes) first,
//! and the user presses Install.
use anyhow::{bail, Context, Result};
use sha2::Digest;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The newest full release (never a draft or a pre-release). The repository is named by its GitHub id, which stays the
/// same when the repository is renamed or moves to another owner. A fork that makes its own releases needs its own id:
/// the "id" at https://api.github.com/repos/<owner>/<name>.
pub const LATEST_URL: &str = "https://api.github.com/repositories/1500325249/releases/latest";
const UA: &str = "nd104-studio";
/// Far above any real update file (about 20 MB): a wrong answer from the network can't fill the disk.
const MAX_SIZE: u64 = 300 << 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Asset { pub name: String, pub url: String, pub size: u64, pub sha256: Option<String> }

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    /// The release's web page.
    pub page: String,
    /// The update file for the platform asked about, if the release has one.
    pub asset: Option<Asset>,
}

impl Release {
    pub fn is_newer(&self) -> bool {
        crate::update::version_cmp(&self.version, crate::update::current_version()) == std::cmp::Ordering::Greater
    }
}

/// The newest release and its update file for this computer.
pub fn latest() -> Result<Release> { latest_from(LATEST_URL, crate::update::platform()) }

fn latest_from(url: &str, platform: &str) -> Result<Release> {
    let r = match ureq::get(url).set("User-Agent", UA).set("Accept", "application/vnd.github+json").timeout(Duration::from_secs(15)).call() {
        Ok(r) => r,
        Err(ureq::Error::Status(404, _)) => bail!("no release was found on GitHub"),
        Err(ureq::Error::Status(403 | 429, _)) => bail!("GitHub is getting too many questions from this network, try again in an hour"),
        Err(ureq::Error::Status(c, _)) => bail!("GitHub answered with error {c}"),
        Err(ureq::Error::Transport(_)) => bail!("couldn't reach GitHub (is the internet connection on?)"),
    };
    parse(&r.into_json().context("GitHub's answer")?, platform)
}

/// The endings an update file for `platform` may have: "windows-x86_64", or just "windows" as on the releases so far.
fn endings(platform: &str) -> Vec<String> {
    if platform == "other" { return vec![]; }           // no update files are made for it
    let os = platform.split('-').next().unwrap_or(platform);
    [platform, os].iter().map(|p| format!("-{p}.{}", crate::update::EXT)).collect()
}

fn parse(j: &serde_json::Value, platform: &str) -> Result<Release> {
    let version = j["tag_name"].as_str().context("the release has no version")?.trim_start_matches(['v', 'V']).to_string();
    let page = j["html_url"].as_str().context("the release has no page")?.to_string();
    if !page.starts_with("https://github.com/") { bail!("unexpected release page"); }
    let assets: Vec<Asset> = j["assets"].as_array().into_iter().flatten().filter_map(|a| Some(Asset {
        name: a["name"].as_str()?.to_string(),
        url: a["browser_download_url"].as_str()?.to_string(),
        size: a["size"].as_u64()?,
        sha256: a["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).map(|d| d.to_lowercase()),
    })).collect();
    let asset = endings(platform).iter().find_map(|e| assets.iter().find(|a| a.name.to_lowercase().ends_with(e))).cloned();
    Ok(Release { version, page, asset })
}

/// Where downloaded update files are kept (only the newest one).
pub fn downloads_dir() -> PathBuf { crate::paths::config_dir().join("updates").join("downloads") }

fn matches(file: &Path, a: &Asset) -> bool {
    let Some(want) = &a.sha256 else { return false };
    std::fs::read(file).is_ok_and(|b| b.len() as u64 == a.size && &hash_text(sha2::Sha256::digest(&b).as_slice()) == want)
}

fn hash_text(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }

/// Download `a` into `dir` (normally [`downloads_dir`]); a file that is already there and complete is used as it is.
/// It gets its real name only once it is whole. `progress` gets the percentage.
pub fn download(a: &Asset, dir: &Path, progress: &mut dyn FnMut(u8)) -> Result<PathBuf> {
    let name = Path::new(&a.name).file_name().and_then(|n| n.to_str()).filter(|n| *n == a.name && !n.contains(['\\', ':'])).context("unsafe file name")?;
    if a.size == 0 || a.size > MAX_SIZE { bail!("the update file has an unexpected size"); }
    std::fs::create_dir_all(dir).with_context(|| format!("making {}", dir.display()))?;
    let dst = dir.join(name);
    if matches(&dst, a) { return Ok(dst); }
    let part = dir.join(format!("{name}.part"));
    let got = fetch(a, &part, progress).and_then(|_| {
        // earlier downloads aren't needed any more
        for e in std::fs::read_dir(dir)?.flatten() { if e.path() != part { let _ = std::fs::remove_file(e.path()); } }
        std::fs::rename(&part, &dst).with_context(|| format!("saving {}", dst.display()))
    });
    if got.is_err() { let _ = std::fs::remove_file(&part); }
    got.map(|_| dst)
}

fn fetch(a: &Asset, part: &Path, progress: &mut dyn FnMut(u8)) -> Result<()> {
    let agent = ureq::AgentBuilder::new().user_agent(UA).timeout_connect(Duration::from_secs(15)).timeout_read(Duration::from_secs(30)).build();
    let mut r = agent.get(&a.url).call().map_err(|_| anyhow::anyhow!("couldn't download the update from GitHub"))?.into_reader().take(a.size + 1);
    let mut f = std::fs::File::create(part).with_context(|| format!("writing {}", part.display()))?;
    let (mut h, mut done, mut shown, mut buf) = (sha2::Sha256::new(), 0u64, None, vec![0u8; 1 << 16]);
    loop {
        let n = r.read(&mut buf).context("the download was interrupted")?;
        if n == 0 { break; }
        f.write_all(&buf[..n])?;
        h.update(&buf[..n]);
        done += n as u64;
        let pct = (100 * done / a.size).min(100) as u8;
        if shown != Some(pct) { shown = Some(pct); progress(pct); }
    }
    f.sync_all()?;
    if done != a.size { bail!("the download is incomplete"); }
    if a.sha256.as_ref().is_some_and(|want| *want != hash_text(h.finalize().as_slice())) { bail!("the download is damaged"); }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(names: &[&str]) -> serde_json::Value {
        serde_json::json!({ "tag_name": "v99.0.1", "html_url": "https://github.com/a/b/releases/tag/v99.0.1",
            "assets": names.iter().map(|n| serde_json::json!({ "name": n, "size": 4, "browser_download_url": format!("https://github.com/{n}") })).collect::<Vec<_>>() })
    }

    #[test]
    fn picks_the_file_for_this_system() {
        let j = release(&["ND104-Studio-99.0.1-Windows.zip", "ND104-Studio-99.0.1-linux.nd104update", "ND104-Studio-99.0.1-windows.nd104update", "SHA256SUMS.txt"]);
        let name = |p: &str| parse(&j, p).unwrap().asset.map(|a| a.name);
        assert_eq!(name("windows-x86_64").as_deref(), Some("ND104-Studio-99.0.1-windows.nd104update"));
        assert_eq!(name("linux-x86_64").as_deref(), Some("ND104-Studio-99.0.1-linux.nd104update"));
        assert_eq!(name("macos-aarch64"), None);          // no file for it in this release
        assert_eq!(name("other"), None);
        let r = parse(&j, "macos-aarch64").unwrap();
        assert!(r.version == "99.0.1" && r.is_newer());
        // the exact platform wins over the short name
        let j = release(&["x-macos.nd104update", "x-macos-x86_64.nd104update", "x-macos-aarch64.nd104update"]);
        assert_eq!(parse(&j, "macos-aarch64").unwrap().asset.unwrap().name, "x-macos-aarch64.nd104update");
        assert!(parse(&serde_json::json!({ "message": "Not Found" }), "linux-x86_64").is_err());
    }

    #[test]
    fn asks_and_downloads() {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let base = format!("http://{}", server.server_addr().to_ip().unwrap());
        let hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (b, seen) = (base.clone(), hits.clone());
        std::thread::spawn(move || for q in server.incoming_requests() {
            let _ = match q.url() {
                "/latest" => {
                    let mut j = release(&["u-linux.nd104update"]);
                    j["assets"][0]["browser_download_url"] = format!("{b}/file").into();
                    j["assets"][0]["digest"] = format!("sha256:{}", hash_text(sha2::Sha256::digest(b"good").as_slice())).into();
                    q.respond(tiny_http::Response::from_string(j.to_string()))
                }
                "/file" => { seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst); q.respond(tiny_http::Response::from_string("good")) }
                "/bad" => q.respond(tiny_http::Response::from_string("evil")),
                "/short" => q.respond(tiny_http::Response::from_string("go")),
                _ => q.respond(tiny_http::Response::from_string("").with_status_code(404)),
            };
        });
        let dir = std::env::temp_dir().join(format!("nd104-release-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("older-linux.nd104update"), "old").unwrap();
        let a = latest_from(&format!("{base}/latest"), "linux-x86_64").unwrap().asset.unwrap();
        let mut last = 0;
        let f = download(&a, &dir, &mut |p| last = p).unwrap();
        assert!(last == 100 && std::fs::read(&f).unwrap() == b"good" && !dir.join("older-linux.nd104update").exists());
        download(&a, &dir, &mut |_| ()).unwrap();         // already there: not downloaded again
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);
        std::fs::remove_file(&f).unwrap();
        for bad in ["bad", "short", "missing"] {
            assert!(download(&Asset { url: format!("{base}/{bad}"), ..a.clone() }, &dir, &mut |_| ()).is_err(), "{bad}");
        }
        assert!(download(&Asset { name: "../x-linux.nd104update".into(), ..a }, &dir, &mut |_| ()).is_err());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);   // nothing half-made is left behind
        assert!(latest_from(&format!("{base}/nothing"), "linux-x86_64").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

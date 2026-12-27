//! Spotify Web API: login with PKCE (Client ID only, no secret), token refresh, the calls ND104 uses.
//! Token file is shared with the Python version (same keys), so an existing login keeps working.
use crate::paths;
use serde_json::{json, Value};
use std::time::Duration;

pub const REDIRECT: &str = "http://127.0.0.1:8765/callback";
const SCOPES: &str = "user-read-playback-state user-modify-playback-state user-library-read user-library-modify \
                      playlist-read-private playlist-read-collaborative playlist-modify-private playlist-modify-public";
/// Spotify's DJ (it plays as this playlist on accounts that have DJ).
/// Spotify's DJ cover, once fetched from the API (Now Playing uses it for the DJ's voice segments).
pub static DJ_COVER: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
pub const DJ_URI: &str = "spotify:playlist:37i9dQZF1EYkqdzj48dyYq";
const API: &str = "https://api.spotify.com/v1";

#[derive(Debug, thiserror::Error)]
pub enum SpotifyError {
    #[error("not logged in to Spotify")]
    NotLoggedIn,
    #[error("Spotify {0}: {1}")]
    Http(u16, String),
    #[error("network: {0}")]
    Net(String),
}

fn now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() }

fn post_form(url: &str, form: &[(&str, &str)]) -> Result<Value, SpotifyError> {
    match ureq::post(url).timeout(Duration::from_secs(10)).send_form(form) {
        Ok(r) => r.into_json().map_err(|e| SpotifyError::Net(e.to_string())),
        Err(ureq::Error::Status(c, r)) => Err(SpotifyError::Http(c, r.into_string().unwrap_or_default())),
        Err(e) => Err(SpotifyError::Net(e.to_string())),
    }
}

fn save(tok: &Value) {
    let p = paths::spotify_token_file();
    let _ = paths::write_atomic(&p, tok.to_string().as_bytes());
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)); }
}

/// Open the Spotify login page in the browser and wait for the redirect back to 127.0.0.1:8765.
pub fn login(client_id: &str, timeout: Duration) -> anyhow::Result<bool> {
    use base64::Engine;
    use sha2::Digest;
    let mut rnd = [0u8; 64];
    rand::Rng::fill(&mut rand::thread_rng(), &mut rnd[..]);
    let verifier = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(rnd);
    let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(sha2::Sha256::digest(verifier.as_bytes()));
    let state: String = (0..16).map(|_| rand::Rng::sample(&mut rand::thread_rng(), rand::distributions::Alphanumeric) as char).collect();
    let mut u = url::Url::parse("https://accounts.spotify.com/authorize")?;
    u.query_pairs_mut().append_pair("client_id", client_id).append_pair("response_type", "code")
        .append_pair("redirect_uri", REDIRECT).append_pair("scope", SCOPES)
        .append_pair("code_challenge_method", "S256").append_pair("code_challenge", &challenge).append_pair("state", &state);
    let server = tiny_http::Server::http("127.0.0.1:8765").map_err(|e| anyhow::anyhow!("port 8765 busy: {e}"))?;
    open::that(u.as_str())?;
    let end = std::time::Instant::now() + timeout;
    let mut code = None;
    while code.is_none() && std::time::Instant::now() < end {
        if let Ok(Some(req)) = server.recv_timeout(Duration::from_secs(1)) {
            let full = url::Url::parse(&format!("http://127.0.0.1{}", req.url()))?;
            let q: std::collections::HashMap<_, _> = full.query_pairs().into_owned().collect();
            let ok = q.get("state") == Some(&state) && q.contains_key("code");
            if ok { code = q.get("code").cloned(); }
            let body = if ok { "<h2>ND104 is connected to Spotify. You can close this tab.</h2>" }
                       else { "<h2>Spotify login did not finish. Try again from Chilkey ND104 Studio.</h2>" };
            let _ = req.respond(tiny_http::Response::from_string(body)
                .with_header("Content-Type: text/html; charset=utf-8".parse::<tiny_http::Header>().unwrap()));
        }
    }
    let Some(code) = code else { return Ok(false) };
    let mut tok = post_form("https://accounts.spotify.com/api/token", &[("grant_type", "authorization_code"), ("code", &code),
        ("redirect_uri", REDIRECT), ("client_id", client_id), ("code_verifier", &verifier)])?;
    tok["client_id"] = json!(client_id);
    tok["expires_at"] = json!(now() + tok["expires_in"].as_f64().unwrap_or(3600.0) - 60.0);
    save(&tok);
    Ok(true)
}

#[derive(Default)]
pub struct Spotify { tok: Option<Value> }

#[derive(Clone, Debug, Default)]
pub struct Playlist { pub name: String, pub uri: String, pub image: Option<String>, pub sub: String }

#[derive(Clone, Debug, Default)]
pub struct Track { pub name: String, pub uri: String, pub image: Option<String>, pub artists: String }

impl Spotify {
    pub fn ready(&mut self) -> bool {
        if self.tok.is_none() {
            self.tok = std::fs::read_to_string(paths::spotify_token_file()).ok().and_then(|t| serde_json::from_str(&t).ok());
        }
        self.tok.is_some()
    }

    fn token(&mut self) -> Result<String, SpotifyError> {
        if !self.ready() { return Err(SpotifyError::NotLoggedIn); }
        let tok = self.tok.as_mut().unwrap();
        if now() > tok["expires_at"].as_f64().unwrap_or(0.0) {
            let new = post_form("https://accounts.spotify.com/api/token", &[("grant_type", "refresh_token"),
                ("refresh_token", tok["refresh_token"].as_str().unwrap_or("")), ("client_id", tok["client_id"].as_str().unwrap_or(""))])?;
            for (k, v) in new.as_object().cloned().unwrap_or_default() { tok[k] = v; }
            tok["expires_at"] = json!(now() + new["expires_in"].as_f64().unwrap_or(3600.0) - 60.0);
            save(tok);
        }
        Ok(tok["access_token"].as_str().unwrap_or("").to_string())
    }

    pub fn call(&mut self, method: &str, path: &str, query: &[(&str, &str)], body: Option<Value>) -> Result<Option<Value>, SpotifyError> {
        let token = self.token()?;
        let mut req = ureq::request(method, &format!("{API}{path}")).timeout(Duration::from_secs(8))
            .set("Authorization", &format!("Bearer {token}"));
        for (k, v) in query { req = req.query(k, v); }
        let res = match body {
            Some(b) => req.send_json(b),
            None if method == "PUT" || method == "POST" => req.send_string(""),
            None => req.call(),
        };
        match res {
            Ok(r) => { let t = r.into_string().unwrap_or_default(); Ok(serde_json::from_str(&t).ok()) }  // some answers are plain text
            Err(ureq::Error::Status(c, r)) => {
                let t = r.into_string().unwrap_or_default();
                let msg = serde_json::from_str::<Value>(&t).ok().and_then(|v| v["error"]["message"].as_str().map(String::from)).unwrap_or(t);
                Err(SpotifyError::Http(c, msg))
            }
            Err(e) => Err(SpotifyError::Net(e.to_string())),
        }
    }

    pub fn player(&mut self) -> Result<Option<Value>, SpotifyError> { self.call("GET", "/me/player", &[], None) }
    /// Spotify's own cover for the DJ (from the API, so it follows whatever Spotify uses).
    pub fn dj_cover(&mut self) -> Option<String> {
        let id = DJ_URI.rsplit(':').next()?;
        let v = self.call("GET", &format!("/playlists/{id}/images"), &[], None).ok()??;
        let url = v.as_array()?.first()?["url"].as_str().map(String::from)?;
        *DJ_COVER.lock().unwrap() = Some(url.clone());
        Some(url)
    }
    pub fn devices(&mut self) -> Result<Vec<Value>, SpotifyError> {
        Ok(self.call("GET", "/me/player/devices", &[], None)?.and_then(|v| v["devices"].as_array().cloned()).unwrap_or_default())
    }
    pub fn transfer(&mut self, device_id: &str) -> Result<(), SpotifyError> {
        self.call("PUT", "/me/player", &[], Some(json!({"device_ids": [device_id], "play": true}))).map(|_| ())
    }
    pub fn set_volume(&mut self, pct: u8) -> Result<(), SpotifyError> {
        self.call("PUT", "/me/player/volume", &[("volume_percent", &pct.min(100).to_string())], None).map(|_| ())
    }
    pub fn set_shuffle(&mut self, on: bool) -> Result<(), SpotifyError> {
        self.call("PUT", "/me/player/shuffle", &[("state", if on { "true" } else { "false" })], None).map(|_| ())
    }
    pub fn command(&mut self, what: &str) -> Result<(), SpotifyError> {
        let (m, p) = match what { "next" => ("POST", "/me/player/next"), "previous" => ("POST", "/me/player/previous"),
                                  "pause" => ("PUT", "/me/player/pause"), _ => ("PUT", "/me/player/play") };
        self.call(m, p, &[], None).map(|_| ())
    }
    /// Liked Songs (Spotify's /me/library endpoints; /me/tracks/contains answers 403 now).
    pub fn is_liked(&mut self, track_id: &str) -> Result<bool, SpotifyError> {
        let r = self.call("GET", "/me/library/contains", &[("uris", &format!("spotify:track:{track_id}"))], None)?;
        Ok(r.and_then(|v| v[0].as_bool()).unwrap_or(false))
    }
    pub fn set_liked(&mut self, track_id: &str, on: bool) -> Result<(), SpotifyError> {
        let uri = format!("spotify:track:{track_id}");
        match self.call(if on { "PUT" } else { "DELETE" }, "/me/library", &[("uris", &uri)], None) {
            Err(SpotifyError::Http(400 | 403 | 404, _)) => self.call(if on { "PUT" } else { "DELETE" }, "/me/tracks", &[("ids", track_id)], None).map(|_| ()),
            r => r.map(|_| ()),
        }
    }
    pub fn playlists(&mut self) -> Result<Vec<Playlist>, SpotifyError> {
        let r = self.call("GET", "/me/playlists", &[("limit", "50")], None)?.unwrap_or_default();
        Ok(r["items"].as_array().cloned().unwrap_or_default().iter().filter(|p| !p.is_null()).map(|p| {
            let total = p["tracks"]["total"].as_u64().or(p["items"]["total"].as_u64());
            Playlist { name: p["name"].as_str().unwrap_or("").into(), uri: p["uri"].as_str().unwrap_or("").into(),
                       image: pick_image(&p["images"]), sub: match total { Some(t) => format!("Playlist - {t} songs"), None => "Playlist".into() } }
        }).collect())
    }
    pub fn playlist_tracks(&mut self, uri: &str) -> Result<Vec<Track>, SpotifyError> {
        let id = uri.rsplit(':').next().unwrap_or("");
        let r = self.call("GET", &format!("/playlists/{id}/items"), &[("limit", "100")], None)?.unwrap_or_default();
        Ok(r["items"].as_array().cloned().unwrap_or_default().iter().filter_map(|it| {
            let t = if it["item"].is_object() { &it["item"] } else { &it["track"] };
            if t["uri"].as_str().is_none() || t["type"].as_str().unwrap_or("track") != "track" { return None; }
            Some(Track { name: t["name"].as_str().unwrap_or("").into(), uri: t["uri"].as_str().unwrap().into(), image: pick_image(&t["album"]["images"]),
                         artists: t["artists"].as_array().map(|a| a.iter().filter_map(|x| x["name"].as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default() })
        }).collect())
    }
    /// Search Spotify for tracks.
    pub fn search(&mut self, q: &str) -> Result<Vec<Track>, SpotifyError> {
        let r = self.call("GET", "/search", &[("q", q), ("type", "track"), ("limit", "10")], None)?.unwrap_or_default();
        Ok(r["tracks"]["items"].as_array().cloned().unwrap_or_default().iter().filter_map(|t| {
            Some(Track { name: t["name"].as_str()?.into(), uri: t["uri"].as_str()?.into(), image: pick_image(&t["album"]["images"]),
                         artists: t["artists"].as_array().map(|a| a.iter().filter_map(|x| x["name"].as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default() })
        }).collect())
    }
    /// The best match for one song (AI picks): exact title + artist first, then a looser search.
    pub fn find_song(&mut self, title: &str, artist: &str) -> Result<Option<Track>, SpotifyError> {
        let strict = format!("track:{title} artist:{artist}");
        let mut found = self.search(&strict)?;
        if found.is_empty() { found = self.search(&format!("{title} {artist}"))?; }
        Ok(found.into_iter().next())
    }
    /// Make a playlist and fill it. Needs the playlist-modify scopes (log in again once after this update).
    pub fn create_playlist(&mut self, name: &str, description: &str, uris: &[String]) -> Result<String, SpotifyError> {
        let body = json!({"name": name, "description": description, "public": false});
        let made = match self.call("POST", "/me/playlists", &[], Some(body.clone())) {
            Err(SpotifyError::Http(404 | 405, _)) => {
                let me = self.call("GET", "/me", &[], None)?.unwrap_or_default();
                let id = me["id"].as_str().unwrap_or("").to_string();
                self.call("POST", &format!("/users/{id}/playlists"), &[], Some(body))?
            }
            r => r?,
        }.unwrap_or_default();
        let id = made["id"].as_str().unwrap_or("").to_string();
        for chunk in uris.chunks(100) {
            let b = json!({"uris": chunk});
            if let Err(SpotifyError::Http(404 | 405, _)) = self.call("POST", &format!("/playlists/{id}/items"), &[], Some(b.clone())) {
                self.call("POST", &format!("/playlists/{id}/tracks"), &[], Some(b))?;
            }
        }
        Ok(made["uri"].as_str().unwrap_or("").to_string())
    }
    pub fn play_tracks(&mut self, uris: &[String]) -> Result<(), SpotifyError> {
        self.call("PUT", "/me/player/play", &[], Some(json!({"uris": uris}))).map(|_| ())
    }
    pub fn play_track(&mut self, uri: &str) -> Result<(), SpotifyError> {
        self.call("PUT", "/me/player/play", &[], Some(json!({"uris": [uri]}))).map(|_| ())
    }
    pub fn play_context(&mut self, context: &str, offset_uri: Option<&str>) -> Result<(), SpotifyError> {
        let body = match offset_uri { Some(u) => json!({"context_uri": context, "offset": {"uri": u}}), None => json!({"context_uri": context}) };
        self.call("PUT", "/me/player/play", &[], Some(body)).map(|_| ())
    }
}

/// Smallest cover that is at least 60 px.
fn pick_image(images: &Value) -> Option<String> {
    let mut v: Vec<(u64, String)> = images.as_array()?.iter().filter_map(|i| Some((i["width"].as_u64().unwrap_or(640), i["url"].as_str()?.to_string()))).collect();
    v.sort();
    v.iter().find(|(w, _)| *w >= 60).or(v.last()).map(|x| x.1.clone())
}

pub fn fetch_bytes(url: &str) -> Option<Vec<u8>> {
    let r = ureq::get(url).timeout(Duration::from_secs(8)).call().ok()?;
    let mut b = Vec::new();
    std::io::Read::read_to_end(&mut r.into_reader(), &mut b).ok()?;
    Some(b)
}

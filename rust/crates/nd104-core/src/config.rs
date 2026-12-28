//! ~/.config/nd104/config.toml, the same file the Python version and ND104 Studio use.
//! Kept as a TOML table so unknown keys survive a save; typed getters for what we read.
use crate::paths;
use toml::{Table, Value};

#[derive(Clone, Debug, Default)]
pub struct Config(pub Table);

impl Config {
    pub fn load() -> Config {
        // a file that is there but unreadable (or empty) is being written right now: try again, never fall back to
        // defaults (saving those would switch every screen back on)
        let path = paths::config_file();
        for _ in 0..10 {
            match std::fs::read_to_string(&path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Config::default(),
                Ok(t) if !t.trim().is_empty() => if let Ok(tab) = t.parse::<Table>() { return Config(tab); },
                _ => {}
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        Config::default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let text = format!("# ND104 settings (written by ND104 Studio)\n\n{}", toml::to_string(&self.0).unwrap_or_default());
        paths::write_atomic(&paths::config_file(), text.as_bytes())
    }

    pub fn get(&self, section: &str, key: &str) -> Option<&Value> {
        self.0.get(section)?.as_table()?.get(key)
    }

    pub fn set(&mut self, section: &str, key: &str, v: impl Into<Value>) {
        let t = self.0.entry(section.to_string()).or_insert_with(|| Value::Table(Table::new()));
        if let Value::Table(t) = t {
            t.insert(key.to_string(), v.into());
        }
    }

    pub fn bool(&self, s: &str, k: &str, d: bool) -> bool { self.get(s, k).and_then(Value::as_bool).unwrap_or(d) }
    pub fn int(&self, s: &str, k: &str, d: i64) -> i64 {
        self.get(s, k).and_then(|v| v.as_integer().or_else(|| v.as_float().map(|f| f as i64))).unwrap_or(d)
    }
    pub fn float(&self, s: &str, k: &str) -> Option<f64> {
        self.get(s, k).and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
    }
    pub fn str(&self, s: &str, k: &str, d: &str) -> String {
        self.get(s, k).and_then(Value::as_str).unwrap_or(d).to_string()
    }
}

/// Firmware feature options, with the same keys and defaults as ND104 Studio (Python).
pub const FEATURE_KEYS: [&str; 25] = ["clock_page", "weather_page", "forecast", "spotify", "system", "drives", "wifi",
    "pomodoro", "notes", "pet", "tank", "radar", "dvd", "image_page", "gif_page", "settings", "hide_volume",
    "app_moon", "app_crypto", "app_agenda", "app_typing", "app_clipboard", "app_dice", "app_visualizer", "app_notify"];
/// Clock page styles, in the firmware's order (bit n of NW_CLK_MASK). Option "clock_<name>" builds one in (off by
/// default: each costs firmware space); "clock_style" is the one the clock starts in. Classic is always there.
pub const CLOCK_STYLES: [&str; 31] = ["classic", "nixie", "flip", "lcd", "pixel", "candy", "neon", "doodle", "binary", "ufo", "roman", "dots", "sixties", "seventies", "eighties", "nineties", "melt", "kaleido", "opart", "blocks3d", "lava", "seasons", "space", "angel", "balloon", "neonsign", "stained", "kawaii", "catclock", "circuit", "skywriter"];
/// Styles taken out: never built in and not offered (their numbers stay, so saved choices still line up).
pub const REMOVED_STYLES: [&str; 2] = ["neon", "roman"];
pub const APP_KEYS: [&str; 8] = ["app_moon", "app_crypto", "app_agenda", "app_typing", "app_clipboard", "app_dice", "app_visualizer", "app_notify"];

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FirmwareOptions {
    pub theme: String,
    pub units: String,
    pub clock: String,
    pub features: std::collections::BTreeMap<String, bool>,
    pub order: Vec<String>,
    pub clock_style: String,
    /// keys that control the screens besides the knob (controls::ACTIONS order, keyboard key codes, 0 = none)
    pub controls: [u8; 6],
}

pub const ORDER_CODES: [(&str, u8); 23] = [("clock", 0x10), ("weather", 0x11), ("radar", 13), ("nowplaying", 1), ("system", 2), ("drives", 6),
    ("wifi", 4), ("pomodoro", 3), ("notes", 5), ("pet", 7), ("tank", 12), ("app_moon", 0x20), ("app_crypto", 0x21), ("app_agenda", 0x22),
    ("app_typing", 0x23), ("app_clipboard", 0x24), ("app_dice", 0x25), ("app_visualizer", 0x26), ("app_notify", 0x27), ("dvd", 14),
    ("image", 0x12), ("gif", 0x13), ("settings", 8)];

impl FirmwareOptions {
    pub fn from_config(c: &Config) -> FirmwareOptions {
        let mut features: std::collections::BTreeMap<String, bool> = FEATURE_KEYS.iter().map(|k| (k.to_string(), c.bool("firmware", k, true))).collect();
        for k in &CLOCK_STYLES[1..] { features.insert(format!("clock_{k}"), c.bool("firmware", &format!("clock_{k}"), false)); }
        let mut order: Vec<String> = c.get("firmware", "order").and_then(|v| v.as_array().cloned()).unwrap_or_default()
            .iter().filter_map(|v| v.as_str().map(String::from)).filter(|k| ORDER_CODES.iter().any(|o| o.0 == k)).collect();
        // a screen missing from the saved order goes next to its default neighbour (same as the Linux Studio)
        for (i, (k, _)) in ORDER_CODES.iter().enumerate() {
            if order.iter().any(|o| o == k) { continue; }
            let before = (0..i).rev().map(|j| ORDER_CODES[j].0).find(|b| order.iter().any(|o| o == b));
            let at = before.and_then(|b| order.iter().position(|o| o == b)).map(|p| p + 1).unwrap_or(0);
            order.insert(at, k.to_string());
        }
        FirmwareOptions {
            order,
            theme: c.str("firmware", "theme", "dark"),
            units: c.str("firmware", "units", "F").to_uppercase(),
            clock: c.str("firmware", "clock", "12"),
            features,
            clock_style: c.str("firmware", "clock_style", "classic"),
            controls: crate::controls::from_config(c),
        }
    }

    pub fn on(&self, k: &str) -> bool { *self.features.get(k).unwrap_or(&true) }
    pub fn any_app(&self) -> bool { APP_KEYS.iter().any(|k| self.on(k)) }

    /// The flat dict the Python builder and installed_firmware.json use.
    pub fn as_json(&self) -> serde_json::Value {
        let mut m = serde_json::Map::new();
        m.insert("theme".into(), self.theme.clone().into());
        m.insert("units".into(), self.units.clone().into());
        m.insert("clock".into(), self.clock.clone().into());
        m.insert("storage".into(), false.into());
        for (k, v) in &self.features {
            m.insert(k.clone(), (*v).into());
        }
        m.insert("apps".into(), self.any_app().into());
        m.insert("order".into(), self.order.clone().into());
        m.insert("visualizer".into(), self.on("app_visualizer").into());
        m.insert("clock_style".into(), self.clock_style.clone().into());
        m.insert("controls".into(), self.controls.to_vec().into());
        serde_json::Value::Object(m)
    }
}

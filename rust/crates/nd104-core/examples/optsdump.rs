//! Print the firmware options from the saved settings (as Studio would build them).
use nd104_core::config::{Config, FirmwareOptions};
fn main() { println!("{}", serde_json::to_string(&FirmwareOptions::from_config(&Config::load()).as_json()).unwrap()); }

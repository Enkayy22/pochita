// Persisted app config at ~/.pochita/config.json

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone)]
pub struct AppPosition {
    pub name: String,
    pub x: i32,
    pub y: i32,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub size: u32,
    pub sounds: String,           // "off" | "attention" | "all"
    pub visibility_mode: String,  // "always" | "allowlist"
    pub allowed_apps: Vec<String>, // bundle ids, used when visibility_mode == "allowlist"
    pub app_positions: HashMap<String, AppPosition>, // bundle id -> last position dragged to while that app was frontmost
}

impl Default for Config {
    fn default() -> Self {
        Config {
            x: None,
            y: None,
            size: 2,
            sounds: "attention".into(),
            visibility_mode: "always".into(),
            allowed_apps: Vec::new(),
            app_positions: HashMap::new(),
        }
    }
}

fn path() -> PathBuf {
    let dir = PathBuf::from(std::env::var("HOME").expect("HOME not set")).join(".pochita");
    std::fs::create_dir_all(&dir).ok();
    dir.join("config.json")
}

impl Config {
    pub fn load() -> Self {
        std::fs::read_to_string(path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(self) {
            std::fs::write(path(), json + "\n").ok();
        }
    }
}

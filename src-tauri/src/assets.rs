// Default sprites/sounds, embedded into the binary at compile time so
// "reset to default" and first-run seeding work identically in dev and in a
// bundled .app — no fragile resource-dir resolution needed.

use std::path::PathBuf;

pub const SPRITE_NAMES: &[&str] = &[
    "idle", "working", "done", "dig", "sniff", "rev", "tilt", "attention",
    "dizzy", "eat", "sleep", "wake", "curious", "excited", "shy",
];

pub const SOUND_NAMES: &[&str] = &["bark", "yip"];

pub const MANIFEST_DEFAULT: &str = include_str!("../../ui/sprites/manifest.json");

macro_rules! sprite_bytes {
    ($name:literal) => {
        include_bytes!(concat!("../../ui/sprites/", $name, ".png")).as_slice()
    };
}

macro_rules! sound_bytes {
    ($name:literal) => {
        include_bytes!(concat!("../../ui/sounds/", $name, ".wav")).as_slice()
    };
}

pub fn embedded_sprite(name: &str) -> Option<&'static [u8]> {
    Some(match name {
        "idle" => sprite_bytes!("idle"),
        "working" => sprite_bytes!("working"),
        "done" => sprite_bytes!("done"),
        "dig" => sprite_bytes!("dig"),
        "sniff" => sprite_bytes!("sniff"),
        "rev" => sprite_bytes!("rev"),
        "tilt" => sprite_bytes!("tilt"),
        "attention" => sprite_bytes!("attention"),
        "dizzy" => sprite_bytes!("dizzy"),
        "eat" => sprite_bytes!("eat"),
        "sleep" => sprite_bytes!("sleep"),
        "wake" => sprite_bytes!("wake"),
        "curious" => sprite_bytes!("curious"),
        "excited" => sprite_bytes!("excited"),
        "shy" => sprite_bytes!("shy"),
        _ => return None,
    })
}

pub fn embedded_sound(name: &str) -> Option<&'static [u8]> {
    Some(match name {
        "bark" => sound_bytes!("bark"),
        "yip" => sound_bytes!("yip"),
        _ => return None,
    })
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").expect("HOME not set"))
}

pub fn sprites_dir() -> PathBuf {
    let dir = home().join(".pochita").join("sprites");
    std::fs::create_dir_all(&dir).ok();
    dir
}

pub fn sounds_dir() -> PathBuf {
    let dir = home().join(".pochita").join("sounds");
    std::fs::create_dir_all(&dir).ok();
    dir
}

/// Populate ~/.pochita/sprites and ~/.pochita/sounds from the embedded
/// defaults, but only for files that don't already exist — never clobbers
/// something the user has customized via the settings webapp.
pub fn seed_if_missing() {
    let sprites = sprites_dir();
    let manifest_path = sprites.join("manifest.json");
    if !manifest_path.exists() {
        std::fs::write(&manifest_path, MANIFEST_DEFAULT).ok();
    }
    for name in SPRITE_NAMES {
        let path = sprites.join(format!("{name}.png"));
        if !path.exists() {
            if let Some(bytes) = embedded_sprite(name) {
                std::fs::write(path, bytes).ok();
            }
        }
    }

    let sounds = sounds_dir();
    for name in SOUND_NAMES {
        let path = sounds.join(format!("{name}.wav"));
        if !path.exists() {
            if let Some(bytes) = embedded_sound(name) {
                std::fs::write(path, bytes).ok();
            }
        }
    }
}

pub fn restore_default_sprite(name: &str) -> std::io::Result<()> {
    let bytes = embedded_sprite(name)
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "unknown state"))?;
    std::fs::write(sprites_dir().join(format!("{name}.png")), bytes)?;

    // also restore that state's manifest entry (frames/fps/loop) from defaults
    let default_manifest: serde_json::Value = serde_json::from_str(MANIFEST_DEFAULT).unwrap();
    let manifest_path = sprites_dir().join("manifest.json");
    let mut manifest: serde_json::Value = std::fs::read_to_string(&manifest_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| default_manifest.clone());
    if let Some(entry) = default_manifest.get(name) {
        manifest[name] = entry.clone();
    }
    std::fs::write(&manifest_path, serde_json::to_string_pretty(&manifest)?)?;
    Ok(())
}

pub fn restore_default_sound(name: &str) -> std::io::Result<()> {
    let bytes = embedded_sound(name)
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "unknown sound"))?;
    std::fs::write(sounds_dir().join(format!("{name}.wav")), bytes)
}

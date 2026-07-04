// Unix socket listener: hooks (via the pochita CLI) write one JSON line per event.
// {"event": "prompt", "session_id": "abc", "tool": "Edit", "error": false}

use std::io::{BufRead, BufReader};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde::Deserialize;

use crate::state::Pet;

#[derive(Deserialize)]
struct Event {
    event: String,
    #[serde(default)]
    session_id: Option<String>,
    #[serde(default)]
    tool: Option<String>,
    #[serde(default)]
    error: bool,
}

pub fn socket_path() -> PathBuf {
    let dir = dirs_home().join(".pochita");
    std::fs::create_dir_all(&dir).ok();
    dir.join("pochita.sock")
}

fn dirs_home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").expect("HOME not set"))
}

pub fn listen(pet: Arc<Mutex<Pet>>) {
    let path = socket_path();
    std::fs::remove_file(&path).ok(); // stale socket from a previous run
    let listener = UnixListener::bind(&path).expect("failed to bind pochita socket");

    for stream in listener.incoming().flatten() {
        let pet = pet.clone();
        std::thread::spawn(move || {
            let reader = BufReader::new(stream);
            for line in reader.lines().map_while(Result::ok) {
                if let Ok(ev) = serde_json::from_str::<Event>(&line) {
                    let sid = ev.session_id.as_deref().unwrap_or("default");
                    pet.lock().unwrap().apply(sid, &ev.event, ev.tool.as_deref(), ev.error);
                }
            }
        });
    }
}

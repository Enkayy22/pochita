// Per-session state map. The rendered state is the highest-priority state
// across all live Claude Code sessions.

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// attention > dizzy > eat > working-flavors > done > wake > sleep > idle
fn priority(state: &str) -> u8 {
    match state {
        "attention" => 7,
        "dizzy" => 6,
        "eat" => 5,
        "working" | "dig" | "sniff" | "rev" | "tilt" => 4,
        "done" => 3,
        "wake" => 2,
        "sleep" => 1,
        _ => 0, // idle
    }
}

struct Session {
    state: String,
    /// state to fall back to when `expires` passes (transient states only)
    fallback: Option<(&'static str, Instant)>,
    last_event: Instant,
    ending: bool,
}

pub struct Pet {
    sessions: HashMap<String, Session>,
}

const WORKING_STALE: Duration = Duration::from_secs(5 * 60);
const SESSION_STALE: Duration = Duration::from_secs(30 * 60);

impl Pet {
    pub fn new() -> Self {
        Pet { sessions: HashMap::new() }
    }

    /// Apply an event from a hook. `tool` is the tool name for tool events.
    pub fn apply(&mut self, session_id: &str, event: &str, tool: Option<&str>, is_error: bool) {
        let now = Instant::now();
        let transient = |s: &'static str, fb: &'static str, secs: u64| {
            (s.to_string(), Some((fb, now + Duration::from_secs(secs))))
        };

        let (state, fallback) = match event {
            "prompt" => ("working".to_string(), None),
            "tool" => (flavor(tool.unwrap_or("")).to_string(), None),
            "tool-done" if is_error => transient("dizzy", "working", 3),
            "tool-done" => ("working".to_string(), None),
            "attention" => ("attention".to_string(), None), // sticky until next event
            "stop" => transient("done", "idle", 3),
            "compact" => transient("eat", "working", 3),
            "session-start" => transient("wake", "idle", 1),
            "session-end" => transient("sleep", "idle", 4),
            _ => return,
        };

        let ending = event == "session-end";
        self.sessions.insert(
            session_id.to_string(),
            Session { state, fallback, last_event: now, ending },
        );
    }

    /// Advance timers; returns the state the pet should render right now.
    pub fn tick(&mut self) -> String {
        let now = Instant::now();
        for s in self.sessions.values_mut() {
            if let Some((fb, at)) = s.fallback {
                if now >= at {
                    s.state = fb.to_string();
                    s.fallback = None;
                }
            }
            // a session stuck in "working" with no events is stale
            if priority(&s.state) == 4 && now - s.last_event > WORKING_STALE {
                s.state = "idle".to_string();
            }
        }
        self.sessions.retain(|_, s| {
            let done_ending = s.ending && s.fallback.is_none();
            !done_ending && now - s.last_event < SESSION_STALE
        });

        self.sessions
            .values()
            .map(|s| s.state.as_str())
            .max_by_key(|s| priority(s))
            .unwrap_or("idle")
            .to_string()
    }
}

fn flavor(tool: &str) -> &'static str {
    match tool {
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => "dig",
        "Read" | "Grep" | "Glob" | "LS" => "sniff",
        "Bash" | "BashOutput" => "rev",
        "WebSearch" | "WebFetch" => "tilt",
        _ => "working",
    }
}

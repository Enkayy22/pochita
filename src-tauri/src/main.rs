#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod assets;
mod config;
mod frontmost;
mod server;
mod socket;
mod state;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::menu::{CheckMenuItem, Menu, MenuItem, Submenu};
use tauri::tray::TrayIconBuilder;
use tauri::{Emitter, LogicalSize, Manager, PhysicalPosition, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

use config::Config;

// kCGEventFlagMaskAlternate — is the Option key held anywhere on the system?
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventSourceFlagsState(state_id: i32) -> u64;
}
const COMBINED_SESSION_STATE: i32 = 0;
const ALT_MASK: u64 = 0x0008_0000;

fn option_key_held() -> bool {
    unsafe { CGEventSourceFlagsState(COMBINED_SESSION_STATE) & ALT_MASK != 0 }
}

// Is (x, y) — the window's top-left — within any currently connected
// monitor's bounds? Used to guard against restoring/jumping to a position
// left over from a display that's since been unplugged or swapped.
fn fits_on_any_monitor(window: &tauri::WebviewWindow, x: i32, y: i32) -> bool {
    let win_size = window.outer_size().unwrap_or(tauri::PhysicalSize::new(128, 128));
    window.available_monitors().map(|monitors| {
        monitors.iter().any(|m| {
            let p = m.position();
            let s = m.size();
            x + win_size.width as i32 > p.x && x < p.x + s.width as i32
                && y + win_size.height as i32 > p.y && y < p.y + s.height as i32
        })
    }).unwrap_or(false)
}

// Clamps (x, y) onto the primary monitor if it doesn't fit on any connected
// monitor as-is.
fn safe_position(window: &tauri::WebviewWindow, x: i32, y: i32) -> (i32, i32) {
    if fits_on_any_monitor(window, x, y) {
        return (x, y);
    }
    let win_size = window.outer_size().unwrap_or(tauri::PhysicalSize::new(128, 128));
    if let Ok(Some(m)) = window.primary_monitor() {
        let p = m.position();
        let s = m.size();
        let max_x = (p.x + s.width as i32 - win_size.width as i32).max(p.x);
        let max_y = (p.y + s.height as i32 - win_size.height as i32).max(p.y);
        return (x.clamp(p.x, max_x), y.clamp(p.y, max_y));
    }
    (x, y)
}

#[link(name = "objc")]
extern "C" {
    fn object_setClass(
        obj: *mut objc2::runtime::AnyObject,
        cls: *const objc2::runtime::AnyClass,
    ) -> *const objc2::runtime::AnyClass;
}

// Make the window an overlay that survives fullscreen Spaces. A plain NSWindow
// is not allowed into another app's fullscreen Space no matter its level; a
// non-activating NSPanel is. Swap the class (NSPanel adds no ivars, so this is
// safe), add the non-activating panel style, then set spaces behavior + level.
// Must run on the main thread.
fn apply_overlay_behavior(window: &tauri::WebviewWindow) {
    if let Ok(ptr) = window.ns_window() {
        unsafe {
            use objc2::msg_send;
            use objc2::runtime::{AnyClass, AnyObject};
            let ns_window = ptr as *mut AnyObject;
            let panel_class = AnyClass::get(c"NSPanel").unwrap();
            object_setClass(ns_window, panel_class);

            // styleMask |= NSWindowStyleMaskNonactivatingPanel (1 << 7)
            let mask: usize = msg_send![&*ns_window, styleMask];
            let _: () = msg_send![&*ns_window, setStyleMask: mask | (1 << 7)];
            let _: () = msg_send![&*ns_window, setFloatingPanel: true];
            let _: () = msg_send![&*ns_window, setBecomesKeyOnlyIfNeeded: true];
            // NSPanel defaults to hiding itself when the owning app deactivates.
            // Pochita is an accessory app that never becomes "active", so this
            // would otherwise make the panel disappear right after it appears.
            let _: () = msg_send![&*ns_window, setHidesOnDeactivate: false];

            // canJoinAllSpaces | stationary | ignoresCycle | fullScreenAuxiliary
            let behavior: usize = (1 << 0) | (1 << 4) | (1 << 6) | (1 << 8);
            let _: () = msg_send![&*ns_window, setCollectionBehavior: behavior];
            let _: () = msg_send![&*ns_window, setLevel: 101isize];
        }
    }
}

// Occasional cosmetic mood — only ever shown while nothing else is happening,
// so it never competes with the real state machine in state.rs. Uses the
// system clock's nanosecond jitter as a cheap random source (no `rand` dep).
const FIDGETS: [&str; 3] = ["curious", "excited", "shy"];

struct FidgetTimer {
    next_at: Instant,
    active: Option<(&'static str, Instant)>,
}

fn jitter_nanos() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0) as u64
}

fn jitter_secs(min: u64, max: u64) -> Duration {
    Duration::from_secs(min + jitter_nanos() % (max - min + 1))
}

impl FidgetTimer {
    fn new() -> Self {
        FidgetTimer { next_at: Instant::now() + jitter_secs(10, 25), active: None }
    }

    fn step(&mut self, base_state: &str) -> String {
        let now = Instant::now();
        if base_state != "idle" {
            self.active = None;
            self.next_at = now + jitter_secs(10, 25);
            return base_state.to_string();
        }
        if let Some((s, until)) = self.active {
            if now < until {
                return s.to_string();
            }
            self.active = None;
            self.next_at = now + jitter_secs(10, 25);
        }
        if now >= self.next_at {
            let pick = FIDGETS[jitter_nanos() as usize % FIDGETS.len()];
            self.active = Some((pick, now + Duration::from_millis(2400)));
            return pick.to_string();
        }
        "idle".to_string()
    }
}

fn main() {
    let cfg = Arc::new(Mutex::new(Config::load()));

    tauri::Builder::default()
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, None))
        .setup({
            let cfg = cfg.clone();
            move |app| {
                // Accessory app: no Dock icon, never steals focus — required for
                // overlay windows to coexist with fullscreen Spaces.
                app.set_activation_policy(tauri::ActivationPolicy::Accessory);

                let window = app.get_webview_window("main").unwrap();
                let own_id = app.config().identifier.clone();
                // Last app NSWorkspace reported frontmost that wasn't Pochita
                // herself — an Option-drag briefly makes her own non-activating
                // panel "frontmost" per NSWorkspace, so live-querying frontmost
                // *during* a drag would misattribute the saved position to her
                // own bundle id. Populated only by the poller below, which
                // explicitly filters that out.
                let last_external_app: Arc<Mutex<Option<frontmost::AppInfo>>> = Arc::new(Mutex::new(None));

                apply_overlay_behavior(&window);
                // One-time initial nudge to the front. Deliberately not repeated in
                // the periodic reassertion loop below — that used to fight with
                // window.hide()/show() (tray toggle, allowlist visibility) by
                // force-showing the window every 2s regardless of intended state.
                if let Ok(ptr) = window.ns_window() {
                    unsafe {
                        use objc2::msg_send;
                        use objc2::runtime::AnyObject;
                        let ns_window = ptr as *mut AnyObject;
                        let _: () = msg_send![&*ns_window, orderFrontRegardless];
                    }
                }
                // AppKit can reset level/behavior on Space changes — re-assert.
                {
                    let handle = app.handle().clone();
                    std::thread::spawn(move || loop {
                        std::thread::sleep(Duration::from_secs(2));
                        let handle2 = handle.clone();
                        handle.run_on_main_thread(move || {
                            if let Some(w) = handle2.get_webview_window("main") {
                                apply_overlay_behavior(&w);
                            }
                        }).ok();
                    });
                }

                // ── restore size + position ──
                {
                    let c = cfg.lock().unwrap();
                    window.set_size(LogicalSize::new(64.0 * c.size as f64, 64.0 * c.size as f64))?;
                    let saved = frontmost::frontmost_bundle_id()
                        .filter(|id| id != &own_id)
                        .and_then(|id| c.app_positions.get(&id))
                        .map(|p| (p.x, p.y))
                        .or_else(|| match (c.x, c.y) { (Some(x), Some(y)) => Some((x, y)), _ => None });
                    drop(c);
                    if let Some((x, y)) = saved {
                        let (x, y) = safe_position(&window, x, y);
                        window.set_position(PhysicalPosition::new(x, y))?;
                    }
                }

                // ── persist position on move, keyed to the last known
                //    non-Pochita frontmost app (see last_external_app above —
                //    a live frontmost query here would be unreliable mid-drag).
                //    Only user-initiated drags (Option held) count — the
                //    periodic apply_overlay_behavior reassertion above can
                //    itself trigger spurious Moved events, which must not
                //    overwrite a saved position. ──
                {
                    let cfg = cfg.clone();
                    let last_external_app = last_external_app.clone();
                    window.on_window_event(move |event| {
                        if let WindowEvent::Moved(pos) = event {
                            if !option_key_held() {
                                return;
                            }
                            let mut c = cfg.lock().unwrap();
                            c.x = Some(pos.x);
                            c.y = Some(pos.y);
                            if let Some(app) = last_external_app.lock().unwrap().clone() {
                                c.app_positions.insert(
                                    app.bundle_id,
                                    config::AppPosition { name: app.name, x: pos.x, y: pos.y },
                                );
                            }
                            c.save();
                        }
                    });
                }

                // ── click-through unless Option is held ──
                window.set_ignore_cursor_events(true).ok();
                {
                    let window = window.clone();
                    std::thread::spawn(move || {
                        let mut ignoring = true;
                        loop {
                            std::thread::sleep(Duration::from_millis(100));
                            let should_ignore = !option_key_held();
                            if should_ignore != ignoring {
                                ignoring = should_ignore;
                                window.set_ignore_cursor_events(should_ignore).ok();
                            }
                        }
                    });
                }

                // ── push sound config to the renderer once it loads ──
                {
                    let handle = app.handle().clone();
                    let sounds = cfg.lock().unwrap().sounds.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(1500));
                        handle
                            .emit_to("main", "pochita://config", serde_json::json!({ "sounds": sounds }))
                            .ok();
                    });
                }

                // ── settings webapp server ──
                {
                    let handle = app.handle().clone();
                    let cfg = cfg.clone();
                    std::thread::spawn(move || server::start(handle, cfg));
                }

                // ── per-app visibility + per-app position: show/hide based on
                //    the frontmost app when in allowlist mode (otherwise leave
                //    the tray toggle / "always" mode's default-visible in
                //    charge), and jump to that app's saved position, if any,
                //    whenever the frontmost app changes ──
                {
                    let window = window.clone();
                    let cfg = cfg.clone();
                    let own_id = own_id.clone();
                    let last_external_app = last_external_app.clone();
                    std::thread::spawn(move || {
                        let mut last_frontmost: Option<String> = None;
                        loop {
                            std::thread::sleep(Duration::from_millis(150));
                            let frontmost_app = frontmost::frontmost_app();
                            let frontmost_id = frontmost_app.as_ref().map(|a| a.bundle_id.clone());
                            // Dragging/clicking Pochita's own window can briefly make
                            // her own process "frontmost" — that should never count as
                            // "not allowed", hide her out from under the user's cursor,
                            // be treated as an app switch, or become the app a saved
                            // position gets attributed to (see last_external_app).
                            if frontmost_id.as_deref() == Some(own_id.as_str()) {
                                continue;
                            }
                            *last_external_app.lock().unwrap() = frontmost_app;

                            let c = cfg.lock().unwrap();
                            let should_show = c.visibility_mode == "allowlist"
                                && frontmost_id.as_ref().map(|id| c.allowed_apps.contains(id)).unwrap_or(false);
                            let visibility_managed = c.visibility_mode == "allowlist";
                            let switched = frontmost_id != last_frontmost;
                            let reposition = if switched {
                                frontmost_id.as_ref().and_then(|id| c.app_positions.get(id).cloned())
                            } else {
                                None
                            };
                            drop(c);

                            if visibility_managed {
                                match (should_show, window.is_visible().unwrap_or(true)) {
                                    (true, false) => { window.show().ok(); }
                                    (false, true) => { window.hide().ok(); }
                                    _ => {}
                                }
                            }
                            if let Some(p) = reposition {
                                let (x, y) = safe_position(&window, p.x, p.y);
                                window.set_position(PhysicalPosition::new(x, y)).ok();
                            } else if let Ok(pos) = window.outer_position() {
                                // No app switch this tick, but a display could have
                                // been unplugged/rearranged underneath her — snap
                                // back on screen without waiting for the next switch.
                                if !fits_on_any_monitor(&window, pos.x, pos.y) {
                                    let (x, y) = safe_position(&window, pos.x, pos.y);
                                    window.set_position(PhysicalPosition::new(x, y)).ok();
                                }
                            }
                            if switched {
                                last_frontmost = frontmost_id;
                            }
                        }
                    });
                }

                // ── pet state machine: socket in, winning state out ──
                let pet = Arc::new(Mutex::new(state::Pet::new()));
                {
                    let pet = pet.clone();
                    std::thread::spawn(move || socket::listen(pet));
                }
                {
                    let handle = app.handle().clone();
                    std::thread::spawn(move || {
                        let mut last = String::new();
                        let mut fidget = FidgetTimer::new();
                        loop {
                            std::thread::sleep(Duration::from_millis(250));
                            let base = pet.lock().unwrap().tick();
                            let s = fidget.step(&base);
                            if s != last {
                                last = s.clone();
                                handle
                                    .emit_to("main", "pochita://state", serde_json::json!({ "state": s }))
                                    .ok();
                            }
                        }
                    });
                }

                // ── tray menu ──
                let c = cfg.lock().unwrap().clone();
                let toggle = MenuItem::with_id(app, "toggle", "Hide Pochita", true, None::<&str>)?;
                let size_items: Vec<CheckMenuItem<_>> = [1u32, 2, 3]
                    .iter()
                    .map(|s| {
                        CheckMenuItem::with_id(app, format!("size-{s}"), format!("{s}×"), true, c.size == *s, None::<&str>)
                    })
                    .collect::<Result<_, _>>()?;
                let size_refs: Vec<&dyn tauri::menu::IsMenuItem<_>> =
                    size_items.iter().map(|i| i as &dyn tauri::menu::IsMenuItem<_>).collect();
                let size_menu = Submenu::with_items(app, "Size", true, &size_refs)?;

                let sound_items: Vec<CheckMenuItem<_>> = [("off", "Off"), ("attention", "Attention only"), ("all", "All")]
                    .iter()
                    .map(|(id, label)| {
                        CheckMenuItem::with_id(app, format!("sounds-{id}"), *label, true, c.sounds == *id, None::<&str>)
                    })
                    .collect::<Result<_, _>>()?;
                let sound_refs: Vec<&dyn tauri::menu::IsMenuItem<_>> =
                    sound_items.iter().map(|i| i as &dyn tauri::menu::IsMenuItem<_>).collect();
                let sound_menu = Submenu::with_items(app, "Sounds", true, &sound_refs)?;

                let autostart = CheckMenuItem::with_id(
                    app, "autostart", "Launch at Login", true,
                    app.autolaunch().is_enabled().unwrap_or(false),
                    None::<&str>,
                )?;
                let settings = MenuItem::with_id(app, "settings", "Open Settings…", true, None::<&str>)?;
                let quit = MenuItem::with_id(app, "quit", "Quit Pochita", true, None::<&str>)?;
                let menu = Menu::with_items(app, &[&toggle, &size_menu, &sound_menu, &autostart, &settings, &quit])?;

                let tray_cfg = cfg.clone();
                TrayIconBuilder::new()
                    .icon(app.default_window_icon().unwrap().clone())
                    .menu(&menu)
                    .show_menu_on_left_click(true)
                    .on_menu_event(move |app, event| {
                        let id = event.id().as_ref();
                        let window = app.get_webview_window("main").unwrap();
                        match id {
                            "toggle" => {
                                if window.is_visible().unwrap_or(true) {
                                    window.hide().ok();
                                    toggle.set_text("Show Pochita").ok();
                                } else {
                                    window.show().ok();
                                    toggle.set_text("Hide Pochita").ok();
                                }
                            }
                            "quit" => app.exit(0),
                            "settings" => {
                                std::process::Command::new("open")
                                    .arg(format!("http://127.0.0.1:{}", server::PORT))
                                    .spawn()
                                    .ok();
                            }
                            "autostart" => {
                                let al = app.autolaunch();
                                let enabled = al.is_enabled().unwrap_or(false);
                                if enabled { al.disable().ok(); } else { al.enable().ok(); }
                                autostart.set_checked(!enabled).ok();
                            }
                            _ if id.starts_with("size-") => {
                                let size: u32 = id[5..].parse().unwrap_or(2);
                                window.set_size(LogicalSize::new(64.0 * size as f64, 64.0 * size as f64)).ok();
                                for (i, item) in size_items.iter().enumerate() {
                                    item.set_checked(i as u32 + 1 == size).ok();
                                }
                                let mut c = tray_cfg.lock().unwrap();
                                c.size = size;
                                c.save();
                            }
                            _ if id.starts_with("sounds-") => {
                                let mode = &id[7..];
                                for (item, mid) in sound_items.iter().zip(["off", "attention", "all"]) {
                                    item.set_checked(mid == mode).ok();
                                }
                                app.emit_to("main", "pochita://config", serde_json::json!({ "sounds": mode })).ok();
                                let mut c = tray_cfg.lock().unwrap();
                                c.sounds = mode.to_string();
                                c.save();
                            }
                            _ => {}
                        }
                    })
                    .build(app)?;

                Ok(())
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running pochita");
}

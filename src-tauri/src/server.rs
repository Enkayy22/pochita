// Local HTTP server: serves the management webapp, exposes /api/* for it,
// and serves the live (mutable) sprites/sounds that the pet window fetches
// from at runtime — see ui/renderer.js. Fixed port range so the tray's
// "Open Settings" item and the pet window's fetch URLs can be hardcoded.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Emitter, LogicalSize, Manager};
use tauri_plugin_autostart::ManagerExt;
use tiny_http::{Header, Method, Response, Server};

use crate::assets;
use crate::config::Config;
use crate::frontmost;

pub const PORT: u16 = 47820;

fn cors_header() -> Header {
    Header::from_bytes(&b"Access-Control-Allow-Origin"[..], &b"*"[..]).unwrap()
}

fn content_type(ct: &str) -> Header {
    Header::from_bytes(&b"Content-Type"[..], ct.as_bytes()).unwrap()
}

fn parse_query(url: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    if let Some(idx) = url.find('?') {
        for pair in url[idx + 1..].split('&') {
            if let Some((k, v)) = pair.split_once('=') {
                map.insert(k.to_string(), v.to_string());
            }
        }
    }
    map
}

fn path_only(url: &str) -> &str {
    url.split('?').next().unwrap_or(url)
}

/// Reads width/height straight out of the PNG signature + IHDR chunk —
/// enough to validate uploads without a full decoder (mirrors the
/// hand-rolled PNG writer in scripts/gen-placeholder-sprites.js).
fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || &bytes[0..8] != b"\x89PNG\r\n\x1a\n" || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    Some((w, h))
}

fn text_response(request: tiny_http::Request, code: u16, ct: &str, body: String) {
    let response = Response::from_string(body)
        .with_status_code(code)
        .with_header(content_type(ct))
        .with_header(cors_header());
    request.respond(response).ok();
}

fn json_response(request: tiny_http::Request, code: u16, value: serde_json::Value) {
    text_response(request, code, "application/json", value.to_string());
}

fn bytes_response(request: tiny_http::Request, ct: &str, bytes: Vec<u8>) {
    let response = Response::from_data(bytes)
        .with_header(content_type(ct))
        .with_header(cors_header());
    request.respond(response).ok();
}

fn file_response(request: tiny_http::Request, path: std::path::PathBuf, ct: &str) {
    match std::fs::read(&path) {
        Ok(bytes) => bytes_response(request, ct, bytes),
        Err(_) => text_response(request, 404, "text/plain", "not found".into()),
    }
}

fn read_body(request: &mut tiny_http::Request) -> Vec<u8> {
    let mut body = Vec::new();
    request.as_reader().read_to_end(&mut body).ok();
    body
}

fn update_manifest_entry(state: &str, frames: u32, fps: u32, loop_: bool, file: &str) {
    let manifest_path = assets::sprites_dir().join("manifest.json");
    let mut manifest: serde_json::Value = std::fs::read_to_string(&manifest_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    manifest[state] = serde_json::json!({ "file": file, "frames": frames, "fps": fps, "loop": loop_ });
    std::fs::write(&manifest_path, serde_json::to_string_pretty(&manifest).unwrap()).ok();
}

pub fn start(app: AppHandle, cfg: Arc<Mutex<Config>>) {
    assets::seed_if_missing();

    let server = match Server::http(("127.0.0.1", PORT)) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("pochita: could not bind settings server to port {PORT}: {e}");
            return;
        }
    };

    for mut request in server.incoming_requests() {
        let method = request.method().clone();
        let url = request.url().to_string();
        let path = path_only(&url).to_string();
        let query = parse_query(&url);

        match (&method, path.as_str()) {
            (Method::Get, "/") => text_response(request, 200, "text/html", include_str!("../../management/index.html").into()),
            (Method::Get, "/app.js") => text_response(request, 200, "application/javascript", include_str!("../../management/app.js").into()),
            (Method::Get, "/styles.css") => text_response(request, 200, "text/css", include_str!("../../management/styles.css").into()),

            (Method::Get, "/sprites/manifest.json") => {
                file_response(request, assets::sprites_dir().join("manifest.json"), "application/json")
            }
            (Method::Get, p) if p.starts_with("/sprites/") => {
                let file = &p["/sprites/".len()..];
                file_response(request, assets::sprites_dir().join(file), "image/png")
            }
            (Method::Get, p) if p.starts_with("/sounds/") => {
                let file = &p["/sounds/".len()..];
                file_response(request, assets::sounds_dir().join(file), "audio/wav")
            }

            (Method::Get, "/api/config") => {
                let c = cfg.lock().unwrap().clone();
                let autostart = app.autolaunch().is_enabled().unwrap_or(false);
                let app_positions: Vec<_> = c.app_positions.iter()
                    .map(|(bundle_id, p)| serde_json::json!({
                        "bundle_id": bundle_id, "name": p.name, "x": p.x, "y": p.y,
                    }))
                    .collect();
                json_response(request, 200, serde_json::json!({
                    "size": c.size, "sounds": c.sounds,
                    "visibility_mode": c.visibility_mode, "allowed_apps": c.allowed_apps,
                    "app_positions": app_positions,
                    "autostart": autostart,
                }));
            }
            (Method::Post, "/api/config") => {
                let body = read_body(&mut request);
                let patch: serde_json::Value = match serde_json::from_slice(&body) {
                    Ok(v) => v,
                    Err(e) => { text_response(request, 400, "text/plain", e.to_string()); continue; }
                };
                let mut c = cfg.lock().unwrap();
                if let Some(size) = patch.get("size").and_then(|v| v.as_u64()) {
                    c.size = size as u32;
                    if let Some(w) = app.get_webview_window("main") {
                        w.set_size(LogicalSize::new(64.0 * c.size as f64, 64.0 * c.size as f64)).ok();
                    }
                }
                if let Some(sounds) = patch.get("sounds").and_then(|v| v.as_str()) {
                    c.sounds = sounds.to_string();
                    app.emit_to("main", "pochita://config", serde_json::json!({ "sounds": c.sounds })).ok();
                }
                if let Some(mode) = patch.get("visibility_mode").and_then(|v| v.as_str()) {
                    c.visibility_mode = mode.to_string();
                }
                if let Some(apps) = patch.get("allowed_apps").and_then(|v| v.as_array()) {
                    c.allowed_apps = apps.iter().filter_map(|v| v.as_str().map(String::from)).collect();
                }
                if let Some(autostart) = patch.get("autostart").and_then(|v| v.as_bool()) {
                    let al = app.autolaunch();
                    if autostart { al.enable().ok(); } else { al.disable().ok(); }
                }
                c.save();
                json_response(request, 200, serde_json::json!({ "ok": true }));
            }

            (Method::Post, p) if p.starts_with("/api/app-positions/") && p.ends_with("/reset") => {
                let bundle_id = &p["/api/app-positions/".len()..p.len() - "/reset".len()];
                let mut c = cfg.lock().unwrap();
                c.app_positions.remove(bundle_id);
                c.save();
                json_response(request, 200, serde_json::json!({ "ok": true }));
            }

            (Method::Get, "/api/apps") => {
                let apps: Vec<_> = frontmost::running_apps()
                    .into_iter()
                    .map(|a| serde_json::json!({ "bundle_id": a.bundle_id, "name": a.name }))
                    .collect();
                json_response(request, 200, serde_json::json!(apps));
            }
            (Method::Get, "/api/status") => {
                let visible = app.get_webview_window("main").and_then(|w| w.is_visible().ok()).unwrap_or(false);
                json_response(request, 200, serde_json::json!({
                    "visible": visible,
                    "frontmost_bundle_id": frontmost::frontmost_bundle_id(),
                }));
            }

            (Method::Post, p) if p.starts_with("/api/sprites/") && p.ends_with("/reset") => {
                let state = &p["/api/sprites/".len()..p.len() - "/reset".len()];
                match assets::restore_default_sprite(state) {
                    Ok(()) => {
                        app.emit_to("main", "pochita://sprites-reload", ()).ok();
                        json_response(request, 200, serde_json::json!({ "ok": true }));
                    }
                    Err(e) => text_response(request, 400, "text/plain", e.to_string()),
                }
            }
            (Method::Post, p) if p.starts_with("/api/sprites/") => {
                let state = p["/api/sprites/".len()..].to_string();
                let frames: u32 = query.get("frames").and_then(|v| v.parse().ok()).unwrap_or(4);
                let fps: u32 = query.get("fps").and_then(|v| v.parse().ok()).unwrap_or(6);
                let loop_ = query.get("loop").map(|v| v == "true").unwrap_or(true);
                let body = read_body(&mut request);
                match png_dimensions(&body) {
                    Some((w, h)) if w == frames * 64 && h == 64 => {
                        let file = format!("{state}.png");
                        std::fs::write(assets::sprites_dir().join(&file), &body).ok();
                        update_manifest_entry(&state, frames, fps, loop_, &file);
                        app.emit_to("main", "pochita://sprites-reload", ()).ok();
                        json_response(request, 200, serde_json::json!({ "ok": true }));
                    }
                    Some((w, h)) => text_response(request, 400, "text/plain",
                        format!("expected {}x64px ({} frames \u{d7} 64px), got {w}x{h}px", frames * 64, frames)),
                    None => text_response(request, 400, "text/plain", "not a valid PNG".into()),
                }
            }

            (Method::Post, p) if p.starts_with("/api/sounds/") && p.ends_with("/reset") => {
                let name = &p["/api/sounds/".len()..p.len() - "/reset".len()];
                match assets::restore_default_sound(name) {
                    Ok(()) => {
                        app.emit_to("main", "pochita://sounds-reload", ()).ok();
                        json_response(request, 200, serde_json::json!({ "ok": true }));
                    }
                    Err(e) => text_response(request, 400, "text/plain", e.to_string()),
                }
            }
            (Method::Post, p) if p.starts_with("/api/sounds/") => {
                let name = p["/api/sounds/".len()..].to_string();
                let body = read_body(&mut request);
                std::fs::write(assets::sounds_dir().join(format!("{name}.wav")), &body).ok();
                app.emit_to("main", "pochita://sounds-reload", ()).ok();
                json_response(request, 200, serde_json::json!({ "ok": true }));
            }

            _ => text_response(request, 404, "text/plain", "not found".into()),
        }
    }
}

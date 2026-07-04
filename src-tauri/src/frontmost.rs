// Which app is focused, and which regular (Dock-visible) apps are running.
// Implemented via raw Objective-C messaging — matching the NSPanel hack in
// main.rs — rather than the typed objc2-app-kit crate, since these are three
// simple NSWorkspace queries and pulling in that crate's few hundred compiled
// features isn't worth it. Crucially, NSWorkspace queries need no
// Accessibility permission, unlike AppleScript/System Events.

use std::ffi::CStr;
use std::os::raw::c_char;

use objc2::msg_send;
use objc2::runtime::AnyObject;

fn ns_string_to_string(ptr: *mut AnyObject) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    unsafe {
        let c_str: *const c_char = msg_send![ptr, UTF8String];
        if c_str.is_null() {
            return None;
        }
        Some(CStr::from_ptr(c_str).to_string_lossy().into_owned())
    }
}

fn workspace() -> *mut AnyObject {
    unsafe {
        let cls = objc2::runtime::AnyClass::get(c"NSWorkspace").unwrap();
        msg_send![cls, sharedWorkspace]
    }
}

pub fn frontmost_bundle_id() -> Option<String> {
    unsafe {
        let app: *mut AnyObject = msg_send![workspace(), frontmostApplication];
        if app.is_null() {
            return None;
        }
        let bundle_id: *mut AnyObject = msg_send![app, bundleIdentifier];
        ns_string_to_string(bundle_id)
    }
}

#[derive(Clone)]
pub struct AppInfo {
    pub bundle_id: String,
    pub name: String,
}

/// Bundle id + display name of the frontmost app in one call — used when
/// recording where Pochita was dragged to, so the name can be persisted
/// alongside the id even if the app later isn't running.
pub fn frontmost_app() -> Option<AppInfo> {
    unsafe {
        let app: *mut AnyObject = msg_send![workspace(), frontmostApplication];
        if app.is_null() {
            return None;
        }
        let bundle_id = ns_string_to_string(msg_send![app, bundleIdentifier]);
        let name = ns_string_to_string(msg_send![app, localizedName]);
        match (bundle_id, name) {
            (Some(bundle_id), Some(name)) => Some(AppInfo { bundle_id, name }),
            _ => None,
        }
    }
}

/// Regular (Dock-visible) running apps only — skips background/agent processes.
pub fn running_apps() -> Vec<AppInfo> {
    unsafe {
        let apps: *mut AnyObject = msg_send![workspace(), runningApplications];
        if apps.is_null() {
            return vec![];
        }
        let count: usize = msg_send![apps, count];
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let app: *mut AnyObject = msg_send![apps, objectAtIndex: i];
            let policy: isize = msg_send![app, activationPolicy];
            if policy != 0 {
                continue; // NSApplicationActivationPolicyRegular == 0
            }
            let bundle_id = ns_string_to_string(msg_send![app, bundleIdentifier]);
            let name = ns_string_to_string(msg_send![app, localizedName]);
            if let (Some(bundle_id), Some(name)) = (bundle_id, name) {
                out.push(AppInfo { bundle_id, name });
            }
        }
        out
    }
}

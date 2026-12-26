use super::ViewportRect;
use std::process::Child;
use vela_core::models::DockMode;

pub fn supports_native_glass() -> bool {
    false
}
pub fn apply_window_material(_window_handle: isize, _material: &str, _dark: bool) -> bool {
    false
}
pub fn apply_dark_titlebar(_window_handle: isize, _dark: bool) {}
pub fn apply_rounded_corners(_window_handle: isize) {}
pub fn set_window_bg_color(_window_handle: isize, _r: u8, _g: u8, _b: u8) {}

pub struct ProcessGuard {
    pids: std::sync::Mutex<Vec<u32>>,
}

impl ProcessGuard {
    pub fn new() -> Option<Self> {
        Some(Self {
            pids: std::sync::Mutex::new(Vec::new()),
        })
    }

    pub fn attach(&self, child: &Child) {
        if let Ok(mut g) = self.pids.lock() {
            g.push(child.id());
        }
    }

    pub fn pids(&self) -> Vec<u32> {
        self.pids.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

impl Drop for ProcessGuard {
    fn drop(&mut self) {
        if let Ok(g) = self.pids.lock() {
            for &pid in g.iter() {
                unsafe {
                    let _ = libc::kill(-(pid as i32), libc::SIGTERM);
                    let _ = libc::kill(pid as i32, libc::SIGTERM);
                }
            }
        }
    }
}

#[derive(Default)]
pub struct FirefoxDock {
    attached: bool,
}

impl FirefoxDock {
    pub fn hwnd(&self) -> Option<isize> {
        None
    }

    pub fn is_embedded(&self) -> bool {
        false
    }

    pub fn reset(&mut self) {
        self.attached = false;
    }

    pub fn try_find_and_attach(
        &mut self,
        _root_pids: &[u32],
        _parent_handle: isize,
        rect: ViewportRect,
        _mode: DockMode,
        visible: bool,
    ) -> bool {
        self.attached = true;
        self.sync_bounds(_parent_handle, rect, visible);
        true
    }

    pub fn sync_bounds(&self, _parent_handle: isize, rect: ViewportRect, visible: bool) {
        if !visible {
            return;
        }
        // Best-effort macOS window bounds sync via System Events when Firefox Core is active
        let script = format!(
            "tell application \"System Events\" to if exists process \"firefox\" then set bounds of window 1 of process \"firefox\" to {{{}, {}, {}, {}}}",
            rect.x,
            rect.y,
            rect.x + rect.width,
            rect.y + rect.height
        );
        let _ = std::process::Command::new("osascript").args(["-e", &script]).spawn();
    }

    pub fn set_visible(&self, _visible: bool) {}
}

pub fn webview_try_suspend(_webview: &wry::WebView) {}
pub fn webview_resume(_webview: &wry::WebView) {}
pub fn webview_set_low_memory(_webview: &wry::WebView, _low: bool) {}
pub fn webview_browser_pid(_webview: &wry::WebView) -> Option<u32> {
    None
}

pub fn webview_add_extension(_webview: &wry::WebView, _folder_path: &str) -> Result<(), String> {
    Err("Unpacked Chrome extensions are not yet supported on macOS (WKWebView).".to_string())
}

pub fn copy_text_native(text: &str) -> bool {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let Ok(mut child) = Command::new("/usr/bin/pbcopy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take()
        && stdin.write_all(text.as_bytes()).is_err()
    {
        let _ = child.wait();
        return false;
    }
    child.wait().is_ok_and(|s| s.success())
}

pub fn webview_audio_state(_webview: &wry::WebView) -> (bool, bool) {
    (false, false)
}

pub fn webview_set_muted(webview: &wry::WebView, muted: bool) {
    let flag = if muted { "true" } else { "false" };
    let script = format!("document.querySelectorAll('audio,video').forEach(m=>{{m.muted={flag};}});");
    let _ = webview.evaluate_script(&script);
}
pub fn webview_attach_accelerators(
    _webview: &wry::WebView,
    _fullscreen_flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
    _custom_shortcuts: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, String>>>,
    _on_shortcut: impl Fn(&str) + 'static,
) {
}
pub fn webview_open_devtools(webview: &wry::WebView) {
    webview.open_devtools();
}
pub fn webview_attach_fullscreen_handler(_webview: &wry::WebView, _on_change: impl Fn(bool) + 'static) {}
pub fn webview_print(webview: &wry::WebView) {
    let _ = webview.evaluate_script("window.print()");
}
pub fn webview_attach_context_menu(
    _webview: &wry::WebView,
    _spaces: Vec<(String, String)>,
    _on_action: impl Fn(super::ContextMenuAction) + Clone + 'static,
) {
}
pub fn register_default_browser(_exe_path: &std::path::Path, open_os_settings: bool) -> Result<String, String> {
    if open_os_settings {
        std::process::Command::new("open")
            .arg("x-apple.systempreferences:com.apple.Desktop-Settings.extension")
            .spawn()
            .map_err(|e| format!("Failed to open System Settings: {e}"))?;
        return Ok("Opened System Settings > Desktop & Dock to set Vela Browser as default.".to_string());
    }
    Ok("Set Vela Browser as default in System Settings > Desktop & Dock.".to_string())
}
pub fn is_default_browser_registered() -> bool {
    false
}
pub fn focus_window_native(_hwnd_raw: isize) {}
pub fn show_window_no_activate(_hwnd_raw: isize, _x: i32, _y: i32, _w: i32, _h: i32) {}
pub fn hide_window_native(_hwnd_raw: isize) {}
pub fn set_window_owner(_child_hwnd_raw: isize, _owner_hwnd_raw: isize) {}
pub fn is_window_foreground(_hwnd_raw: isize) -> bool {
    false
}
pub fn webview_attach_permission_handler(
    _webview: &wry::WebView,
    _perms: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<(String, String), String>>>,
) {
}
pub fn webview_capture_png(
    _webview: &wry::WebView,
    _dest_path: std::path::PathBuf,
    on_done: impl FnOnce(Result<std::path::PathBuf, String>) + 'static,
) {
    on_done(Err("Native WKWebView PNG capture is unavailable on macOS; Firefox Core supports cross-platform BiDi PNG capture.".to_string()));
}

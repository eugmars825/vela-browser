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
        // Best-effort X11 geometry sync when running on X11 with wmctrl installed
        let _ = std::process::Command::new("wmctrl")
            .args([
                "-r",
                "Mozilla Firefox",
                "-e",
                &format!("0,{},{},{},{}", rect.x, rect.y, rect.width, rect.height),
            ])
            .spawn();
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
    Err("Unpacked Chrome extensions are not yet supported on Linux (WebKitGTK).".to_string())
}

pub fn webview_add_extension_with_cb(
    webview: &wry::WebView,
    folder_path: &str,
    on_done: impl FnOnce(Result<(), String>) + 'static,
) {
    on_done(webview_add_extension(webview, folder_path));
}

pub fn active_network_adblock_rule_count(blocker: &vela_core::TrackerBlocker) -> usize {
    if blocker.is_enabled() {
        blocker.domain_count().min(4300)
    } else {
        0
    }
}

pub fn sync_network_adblock_rules(
    blocker: &vela_core::TrackerBlocker,
    on_ready: impl Fn(usize) + Send + Sync + 'static,
) {
    on_ready(active_network_adblock_rule_count(blocker));
}

pub fn apply_wk_content_rules_to_webview(_webview: &wry::WebView, _enabled: bool) {}

/// Linux fallback. wry's WebKitGTK backend gives no handle to remove one document-start user
/// script, so the shield is evaluated into the current document instead of being registered
/// at document start. Callers re-apply it on every commit; the script is a private closure
/// with no globals, so a repeated evaluation only stacks identical hooks. An inactive script
/// (bare marker) is never evaluated, and `reload_after` reloads so paused pages come back clean.
pub fn webview_set_shield_script(webview: &wry::WebView, tab_id: &str, script: &str, reload_after: bool) {
    let _ = tab_id;
    if reload_after {
        let _ = webview.reload();
        return;
    }
    if script.trim() != vela_core::adblock::SHIELD_SCRIPT_MARKER {
        let _ = webview.evaluate_script(script);
    }
}

pub fn unregister_shield_script(tab_id: &str) {
    super::forget_shield_script(tab_id);
}

/// No header hook on WebKitGTK through wry; `take_expected_download_bytes` stays `None`,
/// so Linux downloads are verified as non-empty only.
pub fn webview_attach_download_metadata_handler(_webview: &wry::WebView) {}

pub fn webview_attach_navigation_error_handler(
    _webview: &wry::WebView,
    _on_fail: impl Fn(String, String) + 'static,
) {
}

pub fn unregister_navigation_error_handler(_webview: &wry::WebView) {}

pub fn webview_attach_adblock_handler(
    _webview: &wry::WebView,
    _blocker: std::sync::Arc<vela_core::TrackerBlocker>,
    _page_url: std::sync::Arc<std::sync::Mutex<String>>,
    _on_blocked: impl Fn() + 'static,
) {
}

pub fn webview_export_pdf(
    _webview: &wry::WebView,
    _dest_path: std::path::PathBuf,
    on_done: impl FnOnce(Result<std::path::PathBuf, String>) + 'static,
) {
    on_done(Err("Direct PDF export falls back to Print dialog on Linux.".to_string()));
}

pub fn copy_text_native(text: &str) -> bool {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let candidates: &[(&str, &[&str])] = &[
        ("wl-copy", &[]),
        ("xclip", &["-selection", "clipboard"]),
        ("xsel", &["--clipboard", "--input"]),
    ];
    for (bin, args) in candidates {
        let Ok(mut child) = Command::new(bin)
            .args(*args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            continue;
        };
        let wrote_ok = child
            .stdin
            .take()
            .is_some_and(|mut stdin| stdin.write_all(text.as_bytes()).is_ok());
        if child.wait().is_ok_and(|s| wrote_ok && s.success()) {
            return true;
        }
    }
    false
}

pub fn read_text_native() -> Option<String> {
    let candidates: &[(&str, &[&str])] = &[
        ("wl-paste", &["--no-newline"]),
        ("xclip", &["-o", "-selection", "clipboard"]),
        ("xsel", &["--clipboard", "--output"]),
    ];
    for (bin, args) in candidates {
        let Ok(out) = std::process::Command::new(bin).args(*args).output() else {
            continue;
        };
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).to_string();
            if !s.is_empty() {
                return Some(s);
            }
        }
    }
    None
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
    if webview.print().is_err() {
        let _ = webview.evaluate_script("window.print()");
    }
}
pub fn webview_attach_context_menu(
    _webview: &wry::WebView,
    _spaces: Vec<(String, String)>,
    _firefox_available: bool,
    _on_action: impl Fn(super::ContextMenuAction) + Clone + 'static,
) {
}
pub fn register_default_browser(_exe_path: &std::path::Path, open_os_settings: bool) -> Result<String, String> {
    if open_os_settings {
        let out = std::process::Command::new("xdg-settings")
            .args(["set", "default-web-browser", "vela-browser.desktop"])
            .output()
            .map_err(|e| format!("Failed to run xdg-settings: {e}"))?;
        if out.status.success() {
            return Ok("Registered Vela Browser as default via xdg-settings.".to_string());
        }
        let stderr = String::from_utf8_lossy(&out.stderr);
        let detail = stderr.trim();
        if detail.is_empty() {
            return Err("xdg-settings exited with a non-zero status while setting default browser.".to_string());
        }
        return Err(format!("xdg-settings failed: {detail}"));
    }
    Ok("Set Vela Browser via xdg-settings set default-web-browser vela-browser.desktop.".to_string())
}
pub fn is_default_browser_registered() -> bool {
    std::process::Command::new("xdg-settings")
        .args(["get", "default-web-browser"])
        .output()
        .is_ok_and(|out| {
            out.status.success()
                && String::from_utf8_lossy(&out.stdout).contains("vela-browser.desktop")
        })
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
    on_done(Err("Native WebKitGTK PNG capture is unavailable on Linux; Firefox Core supports cross-platform BiDi PNG capture.".to_string()));
}

pub fn pick_path_native(folder: bool, title: &str) -> Option<String> {
    let mut z_args = vec!["--file-selection".to_string(), format!("--title={title}")];
    if folder {
        z_args.push("--directory".to_string());
    }
    if let Ok(out) = std::process::Command::new("zenity").args(&z_args).output()
        && out.status.success()
    {
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !s.is_empty() {
            return Some(s);
        }
    }
    let kd_flag = if folder { "--getexistingdirectory" } else { "--getopenfilename" };
    let out = std::process::Command::new("kdialog")
        .args([kd_flag, ".", "--title", title])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

pub fn save_path_native(
    default_name: &str,
    default_dir: Option<&std::path::Path>,
    title: &str,
) -> Option<String> {
    let init = default_dir
        .map(|d| d.join(default_name).to_string_lossy().to_string())
        .unwrap_or_else(|| default_name.to_string());
    if let Ok(out) = std::process::Command::new("zenity")
        .args(["--file-selection", "--save", "--confirm-overwrite", &format!("--title={title}"), &format!("--filename={init}")])
        .output()
        && out.status.success()
    {
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !s.is_empty() {
            return Some(s);
        }
    }
    let out = std::process::Command::new("kdialog")
        .args(["--getsavefilename", &init, "--title", title])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

pub fn copy_image_file_native(path: &std::path::Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else { return false; };
    use std::io::Write;
    use std::process::{Command, Stdio};
    for (bin, args) in [
        ("wl-copy", &["--type", "image/png"][..]),
        ("xclip", &["-selection", "clipboard", "-t", "image/png"][..]),
    ] {
        if let Ok(mut child) = Command::new(bin)
            .args(args)
            .stdin(Stdio::piped())
            .spawn()
        {
            let ok = child.stdin.take().is_some_and(|mut s| s.write_all(&bytes).is_ok());
            if child.wait().is_ok_and(|st| ok && st.success()) {
                return true;
            }
        }
    }
    false
}

pub fn open_external_url(url: &str) -> bool {
    std::process::Command::new("xdg-open")
        .arg(url)
        .spawn()
        .is_ok()
}

pub fn ensure_healthy_webview2_runtime() -> Result<Option<std::path::PathBuf>, String> {
    Ok(None)
}

pub fn show_webview2_fatal_error(detail: &str) {
    eprintln!("Vela startup error: {detail}");
}

pub fn vault_os_auth_capability() -> (bool, &'static str) {
    (false, "unavailable")
}

pub fn prompt_vault_os_auth(
    _reason: &str,
    on_done: impl FnOnce(Result<(), String>) + Send + 'static,
) {
    on_done(Err("OS biometric prompt is not available on Linux.".to_string()));
}

pub fn run_macos_api_probe() {
    println!("{{\"platform\":\"linux\",\"note\":\"macOS API probe only runs on macOS\"}}");
}

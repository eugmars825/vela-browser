#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
pub use self::windows::*;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use self::macos::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use self::linux::*;

#[derive(Debug, Clone, Copy, Default)]
pub struct ViewportRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Hash of the shield script last registered per tab, so repeated commits with an unchanged
/// shield state do not churn the platform's document-start script list.
static SHIELD_SCRIPT_HASHES: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, u64>>> =
    std::sync::OnceLock::new();

fn shield_script_hashes() -> &'static std::sync::Mutex<std::collections::HashMap<String, u64>> {
    SHIELD_SCRIPT_HASHES.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/// Returns true (and records the new script) when `script` differs from the one last
/// registered for `tab_id`.
#[cfg_attr(target_os = "linux", allow(dead_code))]
pub(crate) fn shield_script_needs_update(tab_id: &str, script: &str) -> bool {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    script.hash(&mut h);
    let digest = h.finish();
    match shield_script_hashes().lock() {
        Ok(mut g) => g.insert(tab_id.to_string(), digest) != Some(digest),
        Err(_) => true,
    }
}

/// Drops the recorded shield script for a tab whose webview is gone or being rebuilt.
pub(crate) fn forget_shield_script(tab_id: &str) {
    if let Ok(mut g) = shield_script_hashes().lock() {
        g.remove(tab_id);
    }
}

/// Expected download sizes captured from response headers, keyed by exact URL.
/// Entries expire after 60 s; the newest entry for a URL wins and is consumed on read.
type ExpectedBytesQueue = std::collections::VecDeque<(String, Option<u64>, std::time::Instant)>;
static EXPECTED_DOWNLOAD_BYTES: std::sync::OnceLock<std::sync::Mutex<ExpectedBytesQueue>> = std::sync::OnceLock::new();
const EXPECTED_BYTES_TTL: std::time::Duration = std::time::Duration::from_secs(60);
const EXPECTED_BYTES_CAP: usize = 256;

fn expected_download_bytes() -> &'static std::sync::Mutex<ExpectedBytesQueue> {
    EXPECTED_DOWNLOAD_BYTES.get_or_init(|| std::sync::Mutex::new(std::collections::VecDeque::new()))
}

/// Records the expected size for a response (`None` = unknown or compressed) so a later
/// download of the same URL can verify its file. Called by the platform header hooks.
#[cfg_attr(target_os = "linux", allow(dead_code))]
pub(crate) fn record_expected_download_bytes(url: &str, expected: Option<u64>) {
    if url.is_empty() {
        return;
    }
    if let Ok(mut q) = expected_download_bytes().lock() {
        q.retain(|(_, _, at)| at.elapsed() <= EXPECTED_BYTES_TTL);
        q.push_back((url.to_string(), expected, std::time::Instant::now()));
        while q.len() > EXPECTED_BYTES_CAP {
            q.pop_front();
        }
    }
}

/// Consumes the newest expected size recorded for exactly `url` within the last 60 s.
/// Always `None` on Linux, where no header hook exists.
pub fn take_expected_download_bytes(url: &str) -> Option<u64> {
    let mut q = expected_download_bytes().lock().ok()?;
    q.retain(|(_, _, at)| at.elapsed() <= EXPECTED_BYTES_TTL);
    let i = q.iter().rposition(|(u, _, _)| u == url)?;
    q.remove(i).and_then(|(_, expected, _)| expected)
}

#[derive(Debug, Clone)]
pub enum ContextMenuAction {
    OpenLinkInFirefox(String),
    OpenLinkInPeek(String),
    OpenLinkInSplit(String),
    CopyCleanLink(String),
    OpenLinkInSpace { url: String, space_id: String },
    ClipSelectionToNote { selection: String, page_url: String },
}

pub fn os_display_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "Windows"
    } else if cfg!(target_os = "macos") {
        "macOS"
    } else if cfg!(target_os = "linux") {
        "Linux"
    } else {
        "Desktop"
    }
}

pub fn modifier_key_label() -> &'static str {
    if cfg!(target_os = "macos") {
        "⌘"
    } else {
        "Ctrl"
    }
}

pub(crate) fn build_nav_error_html(failing_url: &str, detail: &str, font_stack: &str) -> String {
    let esc_html = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    let safe_url = esc_html(failing_url);
    let safe_detail = esc_html(detail);
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Unable to load page</title>\
<style>html,body{{margin:0;width:100%;min-height:100vh;display:flex;align-items:center;justify-content:center;background:#0a0a0a;color:#f6f1e7;color-scheme:dark;font:15px/1.5 {font_stack};}}\
main{{max-width:520px;padding:32px;border:1px solid rgba(246,241,231,0.14);border-radius:14px;background:#171614;}}\
h1{{margin:0 0 8px;font-size:22px;}}p{{margin:6px 0;color:#c9c1b4;word-break:break-word;}}\
a{{display:inline-block;margin-top:16px;padding:9px 16px;border-radius:8px;background:#ff4b0a;color:#0a0a0a;text-decoration:none;font-weight:700;}}</style></head>\
<body><main><h1>Can't open this page</h1><p>{safe_url}</p><p>{safe_detail}</p>\
<a href=\"{safe_url}\">Try Again</a></main></body></html>"
    )
}

#[cfg(test)]
mod tests {
    use super::build_nav_error_html;

    #[test]
    fn nav_error_html_uses_dust_slant_dark_backdrop_and_aa_button_ink() {
        let html = build_nav_error_html(
            "https://example.invalid/?a=1&b=2",
            "Host \"not\" found <dns>",
            "system-ui,sans-serif",
        );
        assert!(html.contains("html,body{margin:0;width:100%;min-height:100vh;"));
        assert!(html.contains("background:#0a0a0a;"));
        assert!(html.contains("color-scheme:dark;"));
        assert!(html.contains("background:#171614;"));
        assert!(html.contains("background:#ff4b0a;color:#0a0a0a;"));
        assert!(html.contains("https://example.invalid/?a=1&amp;b=2"));
        assert!(html.contains("Host &quot;not&quot; found &lt;dns&gt;"));
    }
}

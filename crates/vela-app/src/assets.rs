use crate::platform;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::borrow::Cow;
use std::sync::{Arc, Mutex};
use tao::window::Window;
use vela_core::models::CustomTheme;
use wry::{Rect, WebView, WebViewBuilder};

// All WebViews sharing a WebContext on Windows must pass identical browser args and extension settings.
#[cfg(target_os = "windows")]
pub(crate) const SHARED_BROWSER_ARGS: &str = "--renderer-process-limit=2 --js-flags=--max-old-space-size=128 --disable-gpu-shader-disk-cache --gpu-program-cache-size-kb=1024 --disable-background-networking --disable-sync --disable-component-update --disable-domain-reliability --disable-breakpad --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,Translate,OptimizationHints,MediaRouter,SkiaGraphite";

pub(crate) const TOPBAR_H: i32 = 38;
pub(crate) const INSET: i32 = 6;
pub(crate) const NOTES_W: i32 = 320;
#[cfg(target_os = "macos")]
pub(crate) const MINI_SIDEBAR_W: i32 = 48;
#[cfg(not(target_os = "macos"))]
pub(crate) const MINI_SIDEBAR_W: i32 = 64;

const SIDEBAR_HTML: &str = include_str!("../wwwroot/sidebar.html");
const TOPBAR_HTML: &str = include_str!("../wwwroot/topbar.html");
const NOTES_HTML: &str = include_str!("../wwwroot/notes.html");
const PEEK_HTML: &str = include_str!("../wwwroot/peek.html");
const MINI_HTML: &str = include_str!("../wwwroot/mini.html");
const COMMANDBAR_HTML: &str = include_str!("../wwwroot/commandbar.html");
const OVERLAY_HTML: &str = include_str!("../wwwroot/overlay.html");
const TOKENS_CSS: &str = include_str!("../wwwroot/styles/tokens.css");
const SHELL_CSS: &str = include_str!("../wwwroot/styles/shell.css");
const ICONS_JS: &str = include_str!("../wwwroot/js/icons.js");
const IPC_JS: &str = include_str!("../wwwroot/js/ipc.js");
const GLASS_SELECT_JS: &str = include_str!("../wwwroot/js/glass-select.js");
const SIDEBAR_JS: &str = include_str!("../wwwroot/js/sidebar.js");
const TOPBAR_JS: &str = include_str!("../wwwroot/js/topbar.js");
const NOTES_JS: &str = include_str!("../wwwroot/js/notes.js");
const PEEK_JS: &str = include_str!("../wwwroot/js/peek.js");
const MINI_JS: &str = include_str!("../wwwroot/js/mini.js");
const COMMANDBAR_JS: &str = include_str!("../wwwroot/js/commandbar.js");
const OVERLAY_JS: &str = include_str!("../wwwroot/js/overlay.js");

pub(crate) const PRIVATE_SPACE_ID: &str = "space-private";

#[cfg(target_os = "windows")]
pub(crate) fn sanitize_space_profile(space_id: &str) -> String {
    let mut s: String = space_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    if s.is_empty() {
        s = "vela_space".to_string();
    }
    if !s.starts_with("vela_") {
        format!("vela_{s}")
    } else {
        s
    }
}

pub(crate) fn is_safe_zap_selector(sel: &str) -> bool {
    let s = sel.trim();
    if s.is_empty() || s.len() > 180 {
        return false;
    }
    !s.contains('{') && !s.contains('}') && !s.contains(';') && !s.contains('<') && !s.contains('>')
}

pub(crate) fn window_raw_handle_isize(window: &Window) -> isize {
    match window.window_handle() {
        Ok(h) => match h.as_raw() {
            RawWindowHandle::Win32(w) => w.hwnd.get(),
            RawWindowHandle::AppKit(a) => a.ns_view.as_ptr() as isize,
            _ => 0,
        },
        Err(_) => 0,
    }
}

pub(crate) fn parse_hex_rgb(hex: &str) -> (u8, u8, u8) {
    let h = hex.trim().trim_start_matches('#');
    if h.len() == 6
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&h[0..2], 16),
            u8::from_str_radix(&h[2..4], 16),
            u8::from_str_radix(&h[4..6], 16),
        )
    {
        return (r, g, b);
    }
    (10, 10, 10)
}

#[derive(Debug, Clone)]
pub(crate) struct AppearanceSnapshot {
    pub(crate) theme: String,
    pub(crate) material: String,
    pub(crate) native_glass: bool,
}

pub(crate) fn is_glass_theme(theme: &str) -> bool {
    matches!(theme, "glass-dark" | "glass-light" | "dark" | "light")
        || (cfg!(target_os = "macos") && theme == "night-sky")
}

pub(crate) fn normalize_theme_id(theme: &str) -> &str {
    match theme {
        "dark" => "glass-dark",
        "light" => "glass-light",
        other => other,
    }
}

pub(crate) fn normalize_material_id(material: &str) -> &'static str {
    match material {
        "mica-alt" => "mica-alt",
        "acrylic" => "acrylic",
        "solid" => "solid",
        _ => "mica",
    }
}

pub(crate) fn effective_material(theme: &str, material: &str) -> &'static str {
    if is_glass_theme(theme) {
        normalize_material_id(material)
    } else {
        "solid"
    }
}

pub(crate) fn theme_is_dark(theme: &str, custom_themes: &[CustomTheme]) -> bool {
    if let Some(id) = theme.strip_prefix("custom:")
        && let Some(ct) = custom_themes.iter().find(|t| t.id == id)
    {
        return ct.is_dark;
    }
    !matches!(theme, "glass-light" | "warm-paper" | "light")
}

pub(crate) fn theme_fallback_rgb(theme: &str, custom_themes: &[CustomTheme]) -> (u8, u8, u8) {
    if let Some(id) = theme.strip_prefix("custom:")
        && let Some(ct) = custom_themes.iter().find(|t| t.id == id)
    {
        return parse_hex_rgb(&ct.canvas);
    }
    match theme {
        "glass-dark" | "dark" => (18, 18, 21),
        "glass-light" | "light" => (243, 244, 246),
        "dust-slant" => (10, 10, 10),
        "night-sky" => (16, 19, 28),
        "warm-paper" => (247, 244, 238),
        _ => (10, 10, 10),
    }
}

fn sanitize_html_attr(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':' | '.'))
        .collect()
}

fn hydrate_html(html: String, snap: &AppearanceSnapshot) -> String {
    let Some(start) = html.find("<html") else {
        return html;
    };
    let Some(rel_end) = html[start..].find('>') else {
        return html;
    };
    let end = start + rel_end;
    let theme = sanitize_html_attr(normalize_theme_id(&snap.theme));
    let material = sanitize_html_attr(normalize_material_id(&snap.material));
    let native = if snap.native_glass { "true" } else { "false" };
    let os = if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        "desktop"
    };
    let replacement = format!(
        "<html lang=\"en\" data-theme=\"{theme}\" data-material=\"{material}\" data-native-glass=\"{native}\" data-os=\"{os}\""
    );
    let mut out = String::with_capacity(html.len() + 64);
    out.push_str(&html[..start]);
    out.push_str(&replacement);
    out.push_str(&html[end..]);
    out
}

pub(crate) fn serve_vela_asset(req_path: &str) -> (String, &'static str) {
    let path = req_path.split('?').next().unwrap_or("/");
    match path {
        "/" | "/sidebar.html" => (SIDEBAR_HTML.to_string(), "text/html; charset=utf-8"),
        "/topbar.html" => (TOPBAR_HTML.to_string(), "text/html; charset=utf-8"),
        "/notes.html" => (NOTES_HTML.to_string(), "text/html; charset=utf-8"),
        "/peek.html" => (PEEK_HTML.to_string(), "text/html; charset=utf-8"),
        "/mini.html" => (MINI_HTML.to_string(), "text/html; charset=utf-8"),
        "/commandbar.html" => (COMMANDBAR_HTML.to_string(), "text/html; charset=utf-8"),
        "/overlay.html" => (OVERLAY_HTML.to_string(), "text/html; charset=utf-8"),
        "/styles/tokens.css" => (TOKENS_CSS.to_string(), "text/css; charset=utf-8"),
        "/styles/shell.css" => (SHELL_CSS.to_string(), "text/css; charset=utf-8"),
        "/js/icons.js" => (ICONS_JS.to_string(), "application/javascript; charset=utf-8"),
        "/js/ipc.js" => (IPC_JS.to_string(), "application/javascript; charset=utf-8"),
        "/js/glass-select.js" => (GLASS_SELECT_JS.to_string(), "application/javascript; charset=utf-8"),
        "/js/sidebar.js" => (SIDEBAR_JS.to_string(), "application/javascript; charset=utf-8"),
        "/js/topbar.js" => (TOPBAR_JS.to_string(), "application/javascript; charset=utf-8"),
        "/js/notes.js" => (NOTES_JS.to_string(), "application/javascript; charset=utf-8"),
        "/js/peek.js" => (PEEK_JS.to_string(), "application/javascript; charset=utf-8"),
        "/js/mini.js" => (MINI_JS.to_string(), "application/javascript; charset=utf-8"),
        "/js/commandbar.js" => (COMMANDBAR_JS.to_string(), "application/javascript; charset=utf-8"),
        "/js/overlay.js" => (OVERLAY_JS.to_string(), "application/javascript; charset=utf-8"),
        _ => ("Not Found".to_string(), "text/plain"),
    }
}

pub(crate) fn make_protocol_handler(
    appearance: Arc<Mutex<AppearanceSnapshot>>,
) -> impl Fn(&str, http::Request<Vec<u8>>) -> http::Response<Cow<'static, [u8]>> + Send + Sync + 'static {
    move |_id: &str, req: http::Request<Vec<u8>>| {
        let (raw_body, mime) = serve_vela_asset(req.uri().path());
        let body = if mime.starts_with("text/html") {
            let snap = appearance.lock().ok().map(|g| g.clone());
            if let Some(s) = snap {
                hydrate_html(raw_body, &s)
            } else {
                raw_body
            }
        } else {
            raw_body
        };
        http::Response::builder()
            .header("Content-Type", mime)
            .header("Cache-Control", "no-store")
            .body(Cow::Owned(body.into_bytes()))
            .unwrap()
    }
}

pub(crate) fn build_styled_webview<'a>(
    mut builder: WebViewBuilder<'a>,
    window: &'a Window,
    #[cfg(target_os = "linux")] gtk_fixed: &'a gtk::Fixed,
    bounds: Rect,
    bg_rgba: Option<(u8, u8, u8, u8)>,
) -> wry::Result<WebView> {
    builder = builder.with_bounds(bounds);
    if let Some(rgba) = bg_rgba {
        builder = builder.with_background_color(rgba);
    }
    #[cfg(target_os = "windows")]
    {
        use wry::WebViewBuilderExtWindows;
        builder = builder
            .with_additional_browser_args(SHARED_BROWSER_ARGS)
            .with_browser_extensions_enabled(true);
        return builder.build_as_child(window);
    }
    #[cfg(target_os = "macos")]
    {
        let _ = window;
        if bg_rgba.is_some() {
            builder = builder.with_transparent(true);
        }
        return builder.build_as_child(window);
    }
    #[cfg(target_os = "linux")]
    {
        let _ = window;
        use wry::WebViewBuilderExtUnix;
        return builder.build_gtk(gtk_fixed);
    }
}

pub(crate) fn copy_to_clipboard(text: &str) {
    #[cfg(target_os = "windows")]
    {
        if platform::copy_text_native(text) {
            return;
        }
        let escaped = text.replace('\'', "''");
        let _ = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &format!("Set-Clipboard -Value '{escaped}'")])
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(mut child) = std::process::Command::new("pbcopy")
            .stdin(std::process::Stdio::piped())
            .spawn()
            && let Some(mut stdin) = child.stdin.take()
        {
            use std::io::Write;
            let _ = stdin.write_all(text.as_bytes());
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(mut child) = std::process::Command::new("xclip")
            .args(["-selection", "clipboard"])
            .stdin(std::process::Stdio::piped())
            .spawn()
            && let Some(mut stdin) = child.stdin.take()
        {
            use std::io::Write;
            let _ = stdin.write_all(text.as_bytes());
        }
    }
}

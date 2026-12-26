#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod automation;
mod engines;
mod platform;

use automation::{AutomationRequest, McpServerHandle, SharedTelemetry, start_mcp_server};
use chrono::Utc;
use dpi::{LogicalPosition, LogicalSize};
use engines::FirefoxCoreHost;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use serde_json::{Value, json};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{ResizeDirection, Window, WindowBuilder};
use tokio::runtime::Runtime;
use uuid::Uuid;
use vela_core::extensions::{
    build_userscript_injection, install_chrome_unpacked, install_firefox_xpi,
    install_from_chrome_store, install_from_firefox_amo,
};
use vela_core::models::*;
use vela_core::{
    MigrationOrchestrator, ProcessMemoryInspector, RamGovernor, RamGovernorAction, TrackerBlocker,
    VelaDatabase, detect_chromium_binary, detect_firefox_binary,
};
use vela_core::adblock::normalize_host;
use vela_core::db::match_domain_route;
use wry::{Rect, WebContext, WebView, WebViewBuilder};

// All WebViews sharing a WebContext on Windows must pass identical browser args and extension settings.
#[cfg(target_os = "windows")]
const SHARED_BROWSER_ARGS: &str = "--renderer-process-limit=2 --js-flags=--max-old-space-size=128 --disable-gpu-shader-disk-cache --gpu-program-cache-size-kb=1024 --disable-background-networking --disable-sync --disable-component-update --disable-domain-reliability --disable-breakpad --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,Translate,OptimizationHints,MediaRouter,SkiaGraphite";

const TOPBAR_H: i32 = 38;
const INSET: i32 = 6;
const NOTES_W: i32 = 320;
const MINI_SIDEBAR_W: i32 = 64;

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
const SIDEBAR_JS: &str = include_str!("../wwwroot/js/sidebar.js");
const TOPBAR_JS: &str = include_str!("../wwwroot/js/topbar.js");
const NOTES_JS: &str = include_str!("../wwwroot/js/notes.js");
const PEEK_JS: &str = include_str!("../wwwroot/js/peek.js");
const MINI_JS: &str = include_str!("../wwwroot/js/mini.js");
const COMMANDBAR_JS: &str = include_str!("../wwwroot/js/commandbar.js");
const OVERLAY_JS: &str = include_str!("../wwwroot/js/overlay.js");

const PRIVATE_SPACE_ID: &str = "space-private";

#[cfg(target_os = "windows")]
fn sanitize_space_profile(space_id: &str) -> String {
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

fn is_safe_zap_selector(sel: &str) -> bool {
    let s = sel.trim();
    if s.is_empty() || s.len() > 180 {
        return false;
    }
    !s.contains('{') && !s.contains('}') && !s.contains(';') && !s.contains('<') && !s.contains('>')
}

#[derive(Debug, Clone)]
enum UserEvent {
    Ipc { #[allow(dead_code)] source: String, raw: String },
    TabTitle { tab_id: String, title: String },
    TabNavigated { tab_id: String, url: String },
    OpenUrlInNewTab(String),
    PeekUrl { url: String, engine: CoreEngine },
    ClipNoteCaptured { tab_id: String, title: String, url: String, excerpt: String },
    DistilledNoteReady { space_id: String, tab_id: Option<String>, title: String, content: String },
    ScrollSync { tab_id: String, ratio: f64 },
    Shortcut(String),
    DownloadStarted { url: String, filename: String, path: String },
    DownloadCompleted { url: String, path: Option<String>, success: bool },
    ZapSelectorCaptured { tab_id: String, selector: String },
    FirefoxChannelMsg { #[allow(dead_code)] channel: String, payload: String },
    ExternalOpen { urls: Vec<String>, mini_url: Option<String> },
    HtmlFullscreenChanged { #[allow(dead_code)] tab_id: String, fullscreen: bool },
    WebContextMenu(platform::ContextMenuAction),
    FindCount { #[allow(dead_code)] tab_id: String, current: u32, total: u32 },
    LoginFormDetected { tab_id: String, origin: String },
    LoginSubmitted { tab_id: String, origin: String, username: String, password: String },
    ParitySample { metrics: ParityPaneMetrics },
    PageCaptured { path: String, title: String, url: String, attach_to_note: bool, ok: bool, error: Option<String> },
    PageBroken { tab_id: String, url: String, errors: u32 },
    LinkToRight { url: String },
    TrackerBlocked { page_host: String, tracker_host: String },
    UpdateCheckFinished(vela_core::updater::UpdateCheckResult),
    DockRetry,
    StartupTrim,
    Automation(AutomationRequest),
    Tick,
    Quit,
}

impl From<AutomationRequest> for UserEvent {
    fn from(r: AutomationRequest) -> Self {
        UserEvent::Automation(r)
    }
}

struct CliArgs {
    data_dir: PathBuf,
    automation_port: Option<u16>,
    mini_url: Option<String>,
    open_urls: Vec<String>,
    no_single_instance: bool,
}

fn parse_cli_target_url(arg: &str) -> Option<String> {
    let trimmed = arg.trim();
    if trimmed.is_empty() || trimmed.starts_with('-') {
        return None;
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") || trimmed.starts_with("file://") {
        return Some(trimmed.to_string());
    }
    let path = PathBuf::from(trimmed);
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());
    if path.is_file() && matches!(ext.as_deref(), Some("html" | "htm" | "pdf" | "svg")) {
        return url::Url::from_file_path(&path).ok().map(|u| u.to_string());
    }
    None
}

fn parse_cli() -> CliArgs {
    let mut data_dir = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("VelaBrowser");
    let mut automation_port = None;
    let mut mini_url = None;
    let mut open_urls = Vec::new();
    let mut no_single_instance = false;
    let args: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--data-dir" => {
                if let Some(p) = args.get(i + 1) {
                    data_dir = PathBuf::from(p);
                    i += 1;
                }
            }
            "--automation-port" => {
                if let Some(p) = args.get(i + 1)
                    && let Ok(port) = p.parse::<u16>()
                {
                    automation_port = Some(port);
                    i += 1;
                }
            }
            "--mini" => {
                if let Some(u) = args.get(i + 1) {
                    mini_url = Some(u.clone());
                    i += 1;
                }
            }
            "--new-instance" => {
                no_single_instance = true;
            }
            other => {
                if let Some(url) = parse_cli_target_url(other) {
                    open_urls.push(url);
                }
            }
        }
        i += 1;
    }
    CliArgs {
        data_dir,
        automation_port,
        mini_url,
        open_urls,
        no_single_instance,
    }
}

fn try_forward_to_existing_instance(data_dir: &std::path::Path, urls: &[String], mini_url: &Option<String>) -> bool {
    use std::io::{BufRead, BufReader, Write};
    use std::net::{SocketAddr, TcpStream};
    let port_file = data_dir.join("instance.port");
    let Ok(raw) = std::fs::read_to_string(&port_file) else {
        return false;
    };
    let mut parts = raw.trim().split_whitespace();
    let (Some(port_s), Some(token)) = (parts.next(), parts.next()) else {
        return false;
    };
    let Ok(port) = port_s.parse::<u16>() else {
        return false;
    };
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(300)) else {
        let _ = std::fs::remove_file(&port_file);
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(1200)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(1200)));
    let payload = json!({
        "token": token,
        "urls": urls,
        "mini_url": mini_url,
    });
    if writeln!(stream, "{payload}").is_err() {
        return false;
    }
    let _ = stream.flush();
    let mut resp = String::new();
    let mut reader = BufReader::new(stream);
    reader.read_line(&mut resp).is_ok() && resp.trim() == "OK"
}

fn start_single_instance_listener(data_dir: &std::path::Path, proxy: EventLoopProxy<UserEvent>) -> Option<PathBuf> {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    let _ = std::fs::create_dir_all(data_dir);
    let listener = TcpListener::bind("127.0.0.1:0").ok()?;
    let port = listener.local_addr().ok()?.port();
    let token = Uuid::new_v4().simple().to_string();
    let port_file = data_dir.join("instance.port");
    if std::fs::write(&port_file, format!("{port} {token}")).is_err() {
        return None;
    }
    std::thread::spawn(move || {
        for incoming in listener.incoming() {
            let Ok(mut stream) = incoming else {
                break;
            };
            let _ = stream.set_read_timeout(Some(Duration::from_millis(1500)));
            let mut line = String::new();
            let read_ok = {
                let mut reader = BufReader::new(&stream);
                reader.read_line(&mut line).is_ok()
            };
            if !read_ok {
                continue;
            }
            if let Ok(v) = serde_json::from_str::<Value>(&line)
                && v.get("token").and_then(|t| t.as_str()) == Some(token.as_str())
            {
                let urls: Vec<String> = v
                    .get("urls")
                    .and_then(|a| a.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|x| x.as_str())
                            .filter_map(parse_cli_target_url)
                            .collect()
                    })
                    .unwrap_or_default();
                let mini_url = v
                    .get("mini_url")
                    .and_then(|x| x.as_str())
                    .map(|s| s.to_string());
                let _ = proxy.send_event(UserEvent::ExternalOpen { urls, mini_url });
                let _ = writeln!(stream, "OK");
                let _ = stream.flush();
            }
        }
    });
    Some(port_file)
}

fn window_raw_handle_isize(window: &Window) -> isize {
    match window.window_handle() {
        Ok(h) => match h.as_raw() {
            RawWindowHandle::Win32(w) => w.hwnd.get(),
            _ => 0,
        },
        Err(_) => 0,
    }
}

fn parse_hex_rgb(hex: &str) -> (u8, u8, u8) {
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

fn serve_vela_asset(req_path: &str) -> (String, &'static str) {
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

fn make_protocol_handler() -> impl Fn(&str, http::Request<Vec<u8>>) -> http::Response<Cow<'static, [u8]>> + Send + Sync + 'static {
    |_id: &str, req: http::Request<Vec<u8>>| {
        let (body, mime) = serve_vela_asset(req.uri().path());
        http::Response::builder()
            .header("Content-Type", mime)
            .header("Cache-Control", "no-store")
            .body(Cow::Owned(body.into_bytes()))
            .unwrap()
    }
}

fn build_styled_webview<'a>(
    mut builder: WebViewBuilder<'a>,
    window: &'a Window,
    #[cfg(target_os = "linux")] gtk_fixed: &'a gtk::Fixed,
    bounds: Rect,
) -> wry::Result<WebView> {
    builder = builder.with_bounds(bounds);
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
        return builder.build_as_child(window);
    }
    #[cfg(target_os = "linux")]
    {
        let _ = window;
        use wry::WebViewBuilderExtUnix;
        return builder.build_gtk(gtk_fixed);
    }
}

fn copy_to_clipboard(text: &str) {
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

struct FloatWindow {
    window: Window,
    bar_wv: WebView,
    content_wv: WebView,
    url: String,
    engine: CoreEngine,
}

struct VelaState {
    data_dir: PathBuf,
    db: VelaDatabase,
    blocker: Arc<TrackerBlocker>,
    firefox: FirefoxCoreHost,
    web_context: WebContext,
    sidebar_wv: WebView,
    topbar_wv: WebView,
    notes_wv: Option<WebView>,
    overlay_wv: Option<WebView>,
    cmd_panel: Option<(Window, WebView)>,
    peek_win: Option<FloatWindow>,
    mini_win: Option<FloatWindow>,
    chrome_tabs: HashMap<String, WebView>,
    chrome_pids: HashSet<u32>,
    spaces: Vec<Space>,
    folders: Vec<Folder>,
    tabs: Vec<Tab>,
    active_space_id: String,
    active_tab_id: Option<String>,
    split: SplitViewState,
    settings: RamSettings,
    ram: RamSnapshot,
    ram_peak_mb: f64,
    sidebar_width: i32,
    sidebar_collapsed: bool,
    notes_open: bool,
    overlay_view: Option<String>,
    onboarding_completed: bool,
    cmd_visible: bool,
    cmd_opened_at: Option<std::time::Instant>,
    last_cleared_today: Vec<Tab>,
    closed_tabs_stack: Vec<Tab>,
    telemetry: SharedTelemetry,
    proxy: EventLoopProxy<UserEvent>,
    firefox_available: bool,
    firefox_path: Option<String>,
    chrome_available: bool,
    last_ff_poll_ms: i64,
    last_archive_ms: i64,
    custom_themes: Vec<CustomTheme>,
    active_folder_color: Option<String>,
    space_last_tab: HashMap<String, String>,
    domain_routes: Vec<DomainRouteRule>,
    site_prefs: Vec<SitePrefs>,
    muted_tab_ids: HashSet<String>,
    downloads: Vec<DownloadEntry>,
    zap_armed_tab_id: Option<String>,
    clip_armed_tab_id: Option<String>,
    clip_mode: String,
    is_fullscreen: bool,
    html_fullscreen: bool,
    fullscreen_flag: Arc<AtomicBool>,
    custom_shortcuts: Arc<Mutex<HashMap<String, String>>>,
    perm_cache: Arc<Mutex<HashMap<(String, String), String>>>,
    pending_autofill: Option<PendingAutofill>,
    pending_save_login: Option<(PendingSaveLoginMeta, String, std::time::Instant)>,
    parity_report: Option<ParityReport>,
    focus_mode: bool,
    pending_auto_heal: Option<PendingAutoHeal>,
    omni_popup_open: bool,
    last_geom_save: std::time::Instant,
    instance_port_file: Option<PathBuf>,
    prev_non_private_space_id: String,
    mcp_handle: Option<McpServerHandle>,
}

impl VelaState {
    fn mark_onboarding_completed(&mut self) {
        if !self.onboarding_completed {
            self.onboarding_completed = true;
            let _ = self.db.set_setting_raw("onboarding_completed", "true");
        }
    }

    fn default_idle_overlay(&self) -> String {
        if self.onboarding_completed {
            "home".to_string()
        } else {
            "welcome".to_string()
        }
    }

    fn push_overlay_js(&self, event: &str, data: Value) {
        if let Some(ref ov) = self.overlay_wv {
            self.push_js(ov, event, data);
        }
    }

    fn ensure_overlay_wv(
        &mut self,
        window: &Window,
        #[cfg(target_os = "linux")] gtk_fixed: &gtk::Fixed,
    ) {
        if self.overlay_wv.is_some() {
            return;
        }
        let scale = window.scale_factor();
        let phys = window.inner_size();
        let win_w = (phys.width as f64 / scale).max(400.0) as i32;
        let win_h = (phys.height as f64 / scale).max(320.0) as i32;
        let fs_active = (self.is_fullscreen || self.html_fullscreen || self.focus_mode) && self.overlay_view.is_none();
        if fs_active {
            let _ = self.sidebar_wv.set_visible(false);
            let _ = self.topbar_wv.set_visible(false);
            if let Some(ref nw) = self.notes_wv {
                let _ = nw.set_visible(false);
            }
            if let Some(ref ov) = self.overlay_wv {
                let _ = ov.set_visible(false);
            }
            let (primary_id, secondary_id) = if self.split.active {
                (
                    self.split.primary_tab_id.clone().or_else(|| self.active_tab_id.clone()),
                    self.split.secondary_tab_id.clone(),
                )
            } else {
                (self.active_tab_id.clone(), None)
            };
            let mut visible_chrome: HashMap<String, (i32, i32, i32, i32)> = HashMap::new();
            let mut visible_ff: Option<(i32, i32, i32, i32)> = None;
            if let Some(ref pid) = primary_id {
                if let Some(ref sid) = secondary_id {
                    let lw = ((win_w as f64) * self.split.split_ratio.clamp(0.25, 0.75)) as i32;
                    for (tid, rx, rw) in [(pid, 0, lw), (sid, lw, win_w - lw)] {
                        if let Some(t) = self.tabs.iter().find(|x| &x.id == tid) {
                            match t.engine {
                                CoreEngine::Chrome => { visible_chrome.insert(tid.clone(), (rx, 0, rw, win_h)); }
                                CoreEngine::Firefox => { visible_ff = Some((rx, 0, rw, win_h)); }
                            }
                        }
                    }
                } else if let Some(t) = self.tabs.iter().find(|x| &x.id == pid) {
                    match t.engine {
                        CoreEngine::Chrome => { visible_chrome.insert(pid.clone(), (0, 0, win_w, win_h)); }
                        CoreEngine::Firefox => { visible_ff = Some((0, 0, win_w, win_h)); }
                    }
                }
            }
            for (tid, wv) in &self.chrome_tabs {
                if let Some(&(rx, ry, rw, rh)) = visible_chrome.get(tid) {
                    let _ = wv.set_bounds(Rect {
                        position: LogicalPosition::new(rx, ry).into(),
                        size: LogicalSize::new(rw.max(50), rh.max(50)).into(),
                    });
                    let _ = wv.set_visible(true);
                } else {
                    let _ = wv.set_visible(false);
                }
            }
            let parent_raw = window_raw_handle_isize(window);
            if let Some((rx, ry, rw, rh)) = visible_ff {
                let phys_rect = platform::ViewportRect {
                    x: (rx as f64 * scale) as i32,
                    y: (ry as f64 * scale) as i32,
                    width: (rw as f64 * scale) as i32,
                    height: (rh as f64 * scale) as i32,
                };
                let _ = self.firefox.sync_dock(parent_raw, phys_rect, true, self.settings.dock_mode);
            } else {
                let _ = self.firefox.sync_dock(parent_raw, self.current_viewport_rect(window), false, self.settings.dock_mode);
            }
            return;
        }
        let sb_w = if self.sidebar_collapsed {
            MINI_SIDEBAR_W
        } else {
            self.sidebar_width.clamp(200, 360)
        };
        let proxy_ov = self.proxy.clone();
        let builder = WebViewBuilder::new_with_web_context(&mut self.web_context)
            .with_custom_protocol("vela".into(), make_protocol_handler())
            .with_url("vela://localhost/overlay.html")
            .with_visible(true)
            .with_ipc_handler(move |req| {
                let _ = proxy_ov.send_event(UserEvent::Ipc { source: "overlay".into(), raw: req.body().clone() });
            });
        if let Ok(wv) = build_styled_webview(
            builder,
            window,
            #[cfg(target_os = "linux")]
            gtk_fixed,
            Rect {
                position: LogicalPosition::new(sb_w, TOPBAR_H).into(),
                size: LogicalSize::new((win_w - sb_w).max(200), (win_h - TOPBAR_H).max(100)).into(),
            },
        ) {
            let p_sc = self.proxy.clone();
            platform::webview_attach_accelerators(
                &wv,
                self.fullscreen_flag.clone(),
                self.custom_shortcuts.clone(),
                move |cmd| {
                    let _ = p_sc.send_event(UserEvent::Shortcut(cmd.to_string()));
                },
            );
            self.overlay_wv = Some(wv);
        }
    }

    fn persist_tab(&self, tab: &Tab) {
        if tab.space_id != PRIVATE_SPACE_ID {
            let _ = self.db.upsert_tab(tab);
        }
    }

    fn collect_cookies_for_tab(&self, tab_id: &str, url: &str, engine: CoreEngine) -> Vec<PortableCookie> {
        let mut cookies_to_carry: Vec<PortableCookie> = Vec::new();
        if let Ok(parsed) = url::Url::parse(url)
            && let Some(domain) = parsed.host_str()
        {
            match engine {
                CoreEngine::Chrome => {
                    if let Some(wv) = self.chrome_tabs.get(tab_id)
                        && let Ok(list) = wv.cookies_for_url(url)
                    {
                        for c in list {
                            cookies_to_carry.push(PortableCookie {
                                name: c.name().to_string(),
                                value: c.value().to_string(),
                                domain: c.domain().unwrap_or(domain).to_string(),
                                path: c.path().unwrap_or("/").to_string(),
                                expires_unix: None,
                                is_secure: c.secure().unwrap_or(false),
                                is_http_only: c.http_only().unwrap_or(false),
                                same_site: "lax".to_string(),
                            });
                        }
                    }
                }
                CoreEngine::Firefox => {
                    cookies_to_carry = self.firefox.export_cookies(Some(domain));
                }
            }
        }
        cookies_to_carry
    }

    fn apply_cookies_to_tab(&mut self, tab_id: &str, engine: CoreEngine, cookies: &[PortableCookie], window: &Window) {
        if cookies.is_empty() {
            return;
        }
        match engine {
            CoreEngine::Firefox => {
                let dock_ctx = Some(self.firefox_dock_ctx(window));
                let _ = self.firefox.ensure_started(dock_ctx);
                self.firefox.import_cookies(cookies);
            }
            CoreEngine::Chrome => {
                if let Some(wv) = self.chrome_tabs.get(tab_id) {
                    for pc in cookies.iter().take(100) {
                        let ck = cookie::Cookie::build((pc.name.clone(), pc.value.clone()))
                            .path(if pc.path.is_empty() { "/".to_string() } else { pc.path.clone() })
                            .domain(pc.domain.clone())
                            .secure(pc.is_secure)
                            .http_only(pc.is_http_only)
                            .build();
                        let _ = wv.set_cookie(&ck);
                    }
                }
            }
        }
    }

    fn eval_on_tab(&self, tab_id: &str, js: &str) {
        if let Some(t) = self.tabs.iter().find(|x| x.id == tab_id) {
            match t.engine {
                CoreEngine::Chrome => {
                    if let Some(wv) = self.chrome_tabs.get(tab_id) {
                        let _ = wv.evaluate_script(js);
                    }
                }
                CoreEngine::Firefox => {
                    let _ = self.firefox.eval_tab_script(tab_id, js);
                }
            }
        }
    }

    fn close_private_space(
        &mut self,
        window: &Window,
        #[cfg(target_os = "linux")] gtk_fixed: &gtk::Fixed,
    ) {
        let priv_ids: Vec<String> = self
            .tabs
            .iter()
            .filter(|t| t.space_id == PRIVATE_SPACE_ID)
            .map(|t| t.id.clone())
            .collect();
        for tid in &priv_ids {
            self.chrome_tabs.remove(tid);
            self.firefox.close_tab(tid);
        }
        self.tabs.retain(|t| t.space_id != PRIVATE_SPACE_ID);
        self.spaces.retain(|s| s.id != PRIVATE_SPACE_ID);
        self.firefox.remove_space_container(PRIVATE_SPACE_ID);
        if self.split.active
            && (self.split.primary_tab_id.as_ref().is_some_and(|id| priv_ids.contains(id))
                || self.split.secondary_tab_id.as_ref().is_some_and(|id| priv_ids.contains(id)))
        {
            self.split.active = false;
            self.split.secondary_tab_id = None;
        }
        let restore_sp = if self.spaces.iter().any(|s| s.id == self.prev_non_private_space_id) {
            self.prev_non_private_space_id.clone()
        } else {
            self.spaces
                .first()
                .map(|s| s.id.clone())
                .unwrap_or_else(|| "space-personal".to_string())
        };
        self.active_space_id = restore_sp.clone();
        if let Some(tid) = self
            .tabs
            .iter()
            .find(|t| t.space_id == restore_sp)
            .map(|t| t.id.clone())
        {
            let _ = self.activate_tab(&tid, window, #[cfg(target_os = "linux")] gtk_fixed);
        } else {
            self.active_tab_id = None;
            let v = self.default_idle_overlay();
            self.overlay_view = Some(v.clone());
            self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
            if v == "home" {
                self.push_home_data();
            }
            self.push_overlay_js("view", json!({ "view": v, "snapshot": self.snapshot_json(window) }));
        }
        self.broadcast_state(window);
        self.push_js(&self.sidebar_wv, "toast", json!({ "message": "Private Space closed & cleared" }));
    }

    fn handle_shortcut(
        &mut self,
        cmd: &str,
        window: &Window,
        elwt: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
        #[cfg(target_os = "linux")] gtk_fixed: &gtk::Fixed,
    ) {
        let action_msg = match cmd {
            "focus_url" => ("focus_url_bar", json!({})),
            "new_tab" => ("new_tab_focus", json!({})),
            "reopen_closed" => ("reopen_closed_tab", json!({})),
            "close_tab" => ("close_active_tab", json!({})),
            "command_bar" => ("open_command_bar", json!({})),
            "open_find" => ("open_find", json!({})),
            "toggle_bookmark" => ("toggle_bookmark", json!({})),
            "reload" => ("nav_reload", json!({})),
            "reader_mode" => ("toggle_reader_mode", json!({})),
            "capture_page" => ("capture_page", json!({})),
            "focus_mode" => ("toggle_focus_mode", json!({})),
            "switch_engine" => ("switch_engine", json!({})),
            "devtools" => ("open_devtools", json!({})),
            "toggle_notes" => ("toggle_notes", json!({})),
            "toggle_sidebar" => ("toggle_sidebar", json!({})),
            "toggle_fullscreen" => ("toggle_fullscreen", json!({})),
            "exit_fullscreen" => ("set_fullscreen", json!({ "active": false })),
            "new_window" => ("new_window", json!({})),
            "print_page" => ("print_page", json!({})),
            "toggle_private_space" => ("toggle_private_space", json!({})),
            "copy_url" => ("copy_active_url", json!({})),
            "all_tabs" => ("open_overlay", json!({ "view": "tabs" })),
            "nav_back" => ("nav_back", json!({})),
            "nav_forward" => ("nav_forward", json!({})),
            "open_mini" => ("open_mini_window", json!({})),
            "tab_next" | "tab_prev" => {
                let sp_tabs: Vec<String> = self
                    .tabs
                    .iter()
                    .filter(|t| t.space_id == self.active_space_id)
                    .map(|t| t.id.clone())
                    .collect();
                if !sp_tabs.is_empty() {
                    let cur = self
                        .active_tab_id
                        .as_ref()
                        .and_then(|id| sp_tabs.iter().position(|x| x == id))
                        .unwrap_or(0);
                    let next = if cmd == "tab_next" {
                        (cur + 1) % sp_tabs.len()
                    } else {
                        (cur + sp_tabs.len() - 1) % sp_tabs.len()
                    };
                    let _ = self.activate_tab(&sp_tabs[next], window, #[cfg(target_os = "linux")] gtk_fixed);
                }
                return;
            }
            "zoom_in" | "zoom_out" | "zoom_reset" => {
                if let Some(tid) = self.active_tab_id.clone()
                    && let Some(t) = self.tabs.iter().find(|x| x.id == tid)
                {
                    let host = normalize_host(&t.url);
                    if !host.is_empty() {
                        let prefs = self.site_prefs_for_host(&host);
                        let next_z = match cmd {
                            "zoom_in" => (prefs.zoom_pct + 10).min(200),
                            "zoom_out" => prefs.zoom_pct.saturating_sub(10).max(50),
                            _ => 100,
                        };
                        let _ = self.handle_action(
                            "update_site_prefs",
                            &json!({ "host": host, "zoom_pct": next_z }),
                            window,
                            elwt,
                            #[cfg(target_os = "linux")]
                            gtk_fixed,
                        );
                    }
                }
                return;
            }
            other if other.starts_with("tab_") => {
                if let Ok(n) = other[4..].parse::<usize>()
                    && n >= 1
                {
                    let sp_tabs: Vec<String> = self
                        .tabs
                        .iter()
                        .filter(|t| t.space_id == self.active_space_id)
                        .map(|t| t.id.clone())
                        .collect();
                    let target_idx = if n == 9 { sp_tabs.len().saturating_sub(1) } else { n - 1 };
                    if let Some(tid) = sp_tabs.get(target_idx).cloned() {
                        let _ = self.activate_tab(&tid, window, #[cfg(target_os = "linux")] gtk_fixed);
                    }
                }
                return;
            }
            _ => return,
        };
        let _ = self.handle_action(
            action_msg.0,
            &action_msg.1,
            window,
            elwt,
            #[cfg(target_os = "linux")]
            gtk_fixed,
        );
    }

    fn push_home_data(&self) {
        let hist = self.db.list_history("", 12).unwrap_or_default();
        let bms = self.db.list_bookmarks("", 12).unwrap_or_default();
        self.push_overlay_js("history_data", json!({ "items": hist }));
        self.push_overlay_js("bookmarks_data", json!({ "items": bms }));
    }

    fn active_custom_theme(&self) -> Option<CustomTheme> {
        let id = self.settings.theme.strip_prefix("custom:")?;
        self.custom_themes.iter().find(|t| t.id == id).cloned()
    }

    fn apply_theme_to_window(&self, window: &Window) {
        let (r, g, b) = if let Some(ct) = self.active_custom_theme() {
            parse_hex_rgb(&ct.canvas)
        } else {
            match self.settings.theme.as_str() {
                "warm-paper" | "light" => (234, 239, 245),
                "night-sky" => (16, 19, 28),
                _ => (10, 10, 10),
            }
        };
        let raw = window_raw_handle_isize(window);
        platform::set_window_bg_color(raw, r, g, b);
        platform::apply_dark_titlebar(raw, self.settings.theme != "warm-paper" && self.settings.theme != "light");
    }

    fn snapshot(&self, window: &Window) -> BrowserSnapshot {
        BrowserSnapshot {
            spaces: self.spaces.clone(),
            folders: self.folders.clone(),
            tabs: self.tabs.clone(),
            active_space_id: self.active_space_id.clone(),
            active_tab_id: self.active_tab_id.clone(),
            split: self.split.clone(),
            settings: self.settings.clone(),
            ram: self.ram.clone(),
            firefox_available: self.firefox_available,
            firefox_path: self.firefox_path.clone(),
            chrome_available: self.chrome_available,
            can_undo_migration: self.db.has_migration_backup(),
            os_name: platform::os_display_name().to_string(),
            mod_key: platform::modifier_key_label().to_string(),
            adblock_allowlist: self.blocker.allowlist(),
            search_engines: self.db.list_search_engines().unwrap_or_default(),
            archived_count: self.db.archived_count().unwrap_or(0),
            notes_open: self.notes_open,
            peek_open: self.peek_win.is_some(),
            mini_open: self.mini_win.is_some(),
            is_maximized: window.is_maximized(),
            sidebar_mini: self.sidebar_collapsed,
            active_overlay: self.overlay_view.clone(),
            onboarding_completed: self.onboarding_completed,
            active_folder_color: self.active_folder_color.clone(),
            custom_themes: self.custom_themes.clone(),
            active_custom_theme: self.active_custom_theme(),
            domain_routes: self.domain_routes.clone(),
            site_prefs: self.site_prefs.clone(),
            filter_rule_count: self.blocker.domain_count(),
            mcp_running: self.mcp_handle.is_some(),
            muted_tab_ids: self.muted_tab_ids.iter().cloned().collect(),
            downloads: self.downloads.clone(),
            active_bookmarked: self
                .active_tab_id
                .as_ref()
                .and_then(|id| self.tabs.iter().find(|t| &t.id == id))
                .and_then(|t| self.db.is_bookmarked(&t.url).ok())
                .unwrap_or(false),
            ram_peak_mb: self.ram_peak_mb,
            extensions: self.db.list_extensions().unwrap_or_default(),
            is_private_space: self.active_space_id == PRIVATE_SPACE_ID,
            is_fullscreen: self.is_fullscreen || self.html_fullscreen,
            default_browser_registered: platform::is_default_browser_registered(),
            distiller_has_key: self.db.has_distiller_api_key(),
            sidebar_width: self.sidebar_width,
            site_permissions: self.db.list_permissions(None).unwrap_or_default(),
            pending_autofill: self.pending_autofill.clone(),
            pending_save_login: self.pending_save_login.as_ref().map(|(m, _, _)| m.clone()),
            parity_report: self.parity_report.clone(),
            active_zoom_pct: if self.overlay_view.is_some() {
                100
            } else {
                self.active_tab_id
                    .as_ref()
                    .and_then(|id| self.tabs.iter().find(|t| &t.id == id))
                    .map(|t| {
                        let host = normalize_host(&t.url);
                        self.site_prefs
                            .iter()
                            .find(|p| p.host == host)
                            .map(|p| p.zoom_pct)
                            .unwrap_or(100)
                    })
                    .unwrap_or(100)
            },
            closed_tabs_count: self.closed_tabs_stack.len(),
            snapshots: self.db.list_snapshots().unwrap_or_default(),
            focus_mode: self.focus_mode,
            pending_auto_heal: self.pending_auto_heal.clone(),
            blocked_by_site: self.blocker.blocked_hosts_snapshot(),
        }
    }

    fn persist_window_geometry(&mut self, window: &Window) {
        let is_max = window.is_maximized();
        self.settings.window_maximized = is_max;
        self.settings.sidebar_width = self.sidebar_width.clamp(200, 360);
        self.settings.sidebar_collapsed = self.sidebar_collapsed;
        if !is_max && !self.is_fullscreen && !self.html_fullscreen {
            let scale = window.scale_factor();
            let sz = window.inner_size().to_logical::<f64>(scale);
            if sz.width >= 400.0 && sz.height >= 360.0 {
                self.settings.window_width = sz.width.round() as u32;
                self.settings.window_height = sz.height.round() as u32;
            }
            if let Ok(pos) = window.outer_position() {
                let lpos = pos.to_logical::<f64>(scale);
                self.settings.window_x = Some(lpos.x.round() as i32);
                self.settings.window_y = Some(lpos.y.round() as i32);
            }
        }
        let _ = self.db.save_settings(&self.settings);
    }

    fn snapshot_json(&self, window: &Window) -> Value {
        let mut val = serde_json::to_value(self.snapshot(window)).unwrap_or_else(|_| json!({}));
        if let Some(obj) = val.as_object_mut() {
            obj.insert("app_version".to_string(), json!(env!("CARGO_PKG_VERSION")));
        }
        val
    }

    fn push_js(&self, wv: &WebView, event: &str, data: Value) {
        let payload = json!({ "event": event, "data": data });
        let escaped = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string());
        let _ = wv.evaluate_script(&format!("window.__velaReceive && window.__velaReceive({escaped});"));
    }

    fn broadcast_state(&self, window: &Window) {
        let snap = self.snapshot(window);
        let mut val = serde_json::to_value(&snap).unwrap_or_else(|_| json!({}));
        if let Some(obj) = val.as_object_mut() {
            obj.insert("app_version".to_string(), json!(env!("CARGO_PKG_VERSION")));
        }
        self.push_js(&self.sidebar_wv, "state", val.clone());
        self.push_js(&self.topbar_wv, "state", val.clone());
        if let Some(ref nw) = self.notes_wv
            && self.notes_open
        {
            self.push_js(nw, "state", val.clone());
        }
        if self.overlay_view.is_some() {
            self.push_overlay_js("state", val);
        }
        if let Some(ref pk) = self.peek_win {
            self.push_js(
                &pk.bar_wv,
                "peek_info",
                json!({
                    "url": pk.url,
                    "engine": pk.engine.as_str(),
                    "theme": self.settings.theme,
                    "custom_theme": self.active_custom_theme()
                }),
            );
        }
        if let Some(ref mn) = self.mini_win {
            let sp_name = self
                .spaces
                .iter()
                .find(|s| s.id == self.active_space_id)
                .map(|s| s.name.clone())
                .unwrap_or_else(|| "Space".to_string());
            self.push_js(
                &mn.bar_wv,
                "mini_info",
                json!({
                    "url": mn.url,
                    "engine": mn.engine.as_str(),
                    "space_name": sp_name,
                    "theme": self.settings.theme,
                    "custom_theme": self.active_custom_theme()
                }),
            );
        }
        if let Ok(mut g) = self.telemetry.snapshot.lock() {
            *g = Some(snap);
        }
        if let Ok(mut g) = self.telemetry.ram.lock() {
            *g = self.ram.clone();
        }
        if let Ok(mut g) = self.telemetry.firefox_docked.lock() {
            *g = self.firefox.is_embedded();
        }
        if let Ok(mut g) = self.telemetry.firefox_hwnd.lock() {
            *g = self.firefox.dock_hwnd();
        }
        if let Ok(mut g) = self.telemetry.chrome_webviews.lock() {
            *g = self.chrome_tabs.len();
        }
    }

    fn poll_chrome_audio(&mut self) {
        for (tid, wv) in &self.chrome_tabs {
            let (playing, muted) = platform::webview_audio_state(wv);
            if let Some(t) = self.tabs.iter_mut().find(|x| &x.id == tid) {
                t.is_playing_audio = playing;
            }
            if muted {
                self.muted_tab_ids.insert(tid.clone());
            } else {
                self.muted_tab_ids.remove(tid);
            }
        }
    }

    fn refresh_ram(&mut self) {
        let chrome_roots: Vec<u32> = self.chrome_pids.iter().copied().collect();
        let ff_roots = self.firefox.root_pids();
        let ff_running = self.firefox.is_running();
        self.ram = ProcessMemoryInspector::sample(
            std::process::id(),
            &chrome_roots,
            &ff_roots,
            &self.tabs,
            self.blocker.blocked_count(),
            ff_running,
        );
        if self.ram.total_ram_mb > self.ram_peak_mb {
            self.ram_peak_mb = self.ram.total_ram_mb;
        }
        if let Ok(mut g) = self.telemetry.ram.lock() {
            *g = self.ram.clone();
        }
    }

    fn current_viewport_rect(&self, window: &Window) -> platform::ViewportRect {
        let scale = window.scale_factor();
        let phys = window.inner_size();
        let win_w = (phys.width as f64 / scale).max(640.0) as i32;
        let win_h = (phys.height as f64 / scale).max(420.0) as i32;
        if (self.is_fullscreen || self.html_fullscreen) && self.overlay_view.is_none() {
            return platform::ViewportRect {
                x: 0,
                y: 0,
                width: (win_w as f64 * scale) as i32,
                height: (win_h as f64 * scale) as i32,
            };
        }
        let sb_w = if self.sidebar_collapsed {
            MINI_SIDEBAR_W
        } else {
            self.sidebar_width.clamp(200, 360)
        };
        let right_x = sb_w;
        let right_w = (win_w - sb_w).max(200);
        let notes_slot = if self.notes_open && self.notes_wv.is_some() {
            NOTES_W.min(right_w / 2)
        } else {
            0
        };
        let content_x = right_x + INSET;
        let content_y = TOPBAR_H;
        let content_w = (right_w - INSET * 2 - if notes_slot > 0 { notes_slot + INSET } else { 0 }).max(180);
        let content_h = (win_h - TOPBAR_H - INSET).max(100);
        platform::ViewportRect {
            x: (content_x as f64 * scale) as i32,
            y: (content_y as f64 * scale) as i32,
            width: (content_w as f64 * scale) as i32,
            height: (content_h as f64 * scale) as i32,
        }
    }

    fn firefox_dock_ctx(&self, window: &Window) -> (isize, platform::ViewportRect, bool, DockMode) {
        (
            window_raw_handle_isize(window),
            self.current_viewport_rect(window),
            self.overlay_view.is_none(),
            self.settings.dock_mode,
        )
    }

    fn layout_viewports(
        &mut self,
        window: &Window,
        #[cfg(target_os = "linux")] _gtk_fixed: &gtk::Fixed,
    ) {
        let scale = window.scale_factor();
        let phys = window.inner_size();
        let win_w = (phys.width as f64 / scale).max(400.0) as i32;
        let win_h = (phys.height as f64 / scale).max(320.0) as i32;
        let fs_active = (self.is_fullscreen || self.html_fullscreen || self.focus_mode) && self.overlay_view.is_none();
        if fs_active {
            let _ = self.sidebar_wv.set_visible(false);
            let _ = self.topbar_wv.set_visible(false);
            if let Some(ref nw) = self.notes_wv {
                let _ = nw.set_visible(false);
            }
            if let Some(ref ov) = self.overlay_wv {
                let _ = ov.set_visible(false);
            }
            let (primary_id, secondary_id) = if self.split.active {
                (
                    self.split.primary_tab_id.clone().or_else(|| self.active_tab_id.clone()),
                    self.split.secondary_tab_id.clone(),
                )
            } else {
                (self.active_tab_id.clone(), None)
            };
            let mut visible_chrome: HashMap<String, (i32, i32, i32, i32)> = HashMap::new();
            let mut visible_ff: Option<(i32, i32, i32, i32)> = None;
            if let Some(ref pid) = primary_id {
                if let Some(ref sid) = secondary_id {
                    let lw = ((win_w as f64) * self.split.split_ratio.clamp(0.25, 0.75)) as i32;
                    for (tid, rx, rw) in [(pid, 0, lw), (sid, lw, win_w - lw)] {
                        if let Some(t) = self.tabs.iter().find(|x| &x.id == tid) {
                            match t.engine {
                                CoreEngine::Chrome => { visible_chrome.insert(tid.clone(), (rx, 0, rw, win_h)); }
                                CoreEngine::Firefox => { visible_ff = Some((rx, 0, rw, win_h)); }
                            }
                        }
                    }
                } else if let Some(t) = self.tabs.iter().find(|x| &x.id == pid) {
                    match t.engine {
                        CoreEngine::Chrome => { visible_chrome.insert(pid.clone(), (0, 0, win_w, win_h)); }
                        CoreEngine::Firefox => { visible_ff = Some((0, 0, win_w, win_h)); }
                    }
                }
            }
            for (tid, wv) in &self.chrome_tabs {
                if let Some(&(rx, ry, rw, rh)) = visible_chrome.get(tid) {
                    let _ = wv.set_bounds(Rect {
                        position: LogicalPosition::new(rx, ry).into(),
                        size: LogicalSize::new(rw.max(50), rh.max(50)).into(),
                    });
                    let _ = wv.set_visible(true);
                } else {
                    let _ = wv.set_visible(false);
                }
            }
            let parent_raw = window_raw_handle_isize(window);
            if let Some((rx, ry, rw, rh)) = visible_ff {
                let phys_rect = platform::ViewportRect {
                    x: (rx as f64 * scale) as i32,
                    y: (ry as f64 * scale) as i32,
                    width: (rw as f64 * scale) as i32,
                    height: (rh as f64 * scale) as i32,
                };
                let _ = self.firefox.sync_dock(parent_raw, phys_rect, true, self.settings.dock_mode);
            } else {
                let _ = self.firefox.sync_dock(parent_raw, self.current_viewport_rect(window), false, self.settings.dock_mode);
            }
            return;
        }
        let sb_w = if self.sidebar_collapsed {
            MINI_SIDEBAR_W
        } else {
            self.sidebar_width.clamp(200, 360)
        };
        let right_x = sb_w;
        let right_w = (win_w - sb_w).max(200);

        // Sidebar is always pinned; the toggle button switches between full and 64px mini rail.
        let _ = self.sidebar_wv.set_visible(true);
        let _ = self.sidebar_wv.set_bounds(Rect {
            position: LogicalPosition::new(0, 0).into(),
            size: LogicalSize::new(sb_w, win_h).into(),
        });

        let _ = self.topbar_wv.set_visible(true);
        let _ = self.topbar_wv.set_bounds(Rect {
            position: LogicalPosition::new(right_x, 0).into(),
            size: LogicalSize::new(right_w, TOPBAR_H).into(),
        });

        let overlay_open = self.overlay_view.is_some();
        if overlay_open {
            self.ensure_overlay_wv(window, #[cfg(target_os = "linux")] _gtk_fixed);
            if let Some(ref ov) = self.overlay_wv {
                let _ = ov.set_visible(true);
                let _ = ov.set_bounds(Rect {
                    position: LogicalPosition::new(right_x, TOPBAR_H).into(),
                    size: LogicalSize::new(right_w, (win_h - TOPBAR_H).max(100)).into(),
                });
            }
            for wv in self.chrome_tabs.values() {
                let _ = wv.set_visible(false);
            }
            if let Some(ref nw) = self.notes_wv {
                let _ = nw.set_visible(false);
            }
            let (parent_raw, vp_rect, _, mode) = self.firefox_dock_ctx(window);
            let _ = self.firefox.sync_dock(parent_raw, vp_rect, false, mode);
            return;
        } else if self.overlay_wv.is_some() {
            // Destroy idle overlay WebView2 to reclaim renderer RAM during active browsing.
            self.overlay_wv = None;
        }

        let notes_slot = if self.notes_open && self.notes_wv.is_some() {
            NOTES_W.min(right_w / 2)
        } else {
            0
        };
        if let Some(ref nw) = self.notes_wv {
            let _ = nw.set_visible(self.notes_open);
            if self.notes_open {
                let _ = nw.set_bounds(Rect {
                    position: LogicalPosition::new(win_w - notes_slot - INSET, TOPBAR_H).into(),
                    size: LogicalSize::new(notes_slot, (win_h - TOPBAR_H - INSET).max(100)).into(),
                });
            }
        }

        let content_x = right_x + INSET;
        let content_y = TOPBAR_H;
        let content_w = (right_w - INSET * 2 - if notes_slot > 0 { notes_slot + INSET } else { 0 }).max(180);
        let content_h = (win_h - TOPBAR_H - INSET).max(100);

        let (primary_id, secondary_id) = if self.split.active {
            (
                self.split.primary_tab_id.clone().or_else(|| self.active_tab_id.clone()),
                self.split.secondary_tab_id.clone(),
            )
        } else {
            (self.active_tab_id.clone(), None)
        };

        let mut visible_chrome: HashMap<String, (i32, i32, i32, i32)> = HashMap::new();
        let mut visible_ff: Option<(i32, i32, i32, i32)> = None;

        let assign = |tid: &str,
                      rx: i32,
                      ry: i32,
                      rw: i32,
                      rh: i32,
                      tabs: &[Tab],
                      vc: &mut HashMap<String, (i32, i32, i32, i32)>,
                      vff: &mut Option<(i32, i32, i32, i32)>| {
            if let Some(t) = tabs.iter().find(|x| x.id == tid) {
                match t.engine {
                    CoreEngine::Chrome => {
                        vc.insert(tid.to_string(), (rx, ry, rw, rh));
                    }
                    CoreEngine::Firefox => {
                        *vff = Some((rx, ry, rw, rh));
                    }
                }
            }
        };

        if let Some(ref pid) = primary_id {
            if let Some(ref sid) = secondary_id {
                let left_w = ((content_w as f64) * self.split.split_ratio.clamp(0.25, 0.75)) as i32;
                let gap = 3;
                assign(pid, content_x, content_y, left_w - gap, content_h, &self.tabs, &mut visible_chrome, &mut visible_ff);
                assign(sid, content_x + left_w + gap, content_y, content_w - left_w - gap, content_h, &self.tabs, &mut visible_chrome, &mut visible_ff);
            } else {
                assign(pid, content_x, content_y, content_w, content_h, &self.tabs, &mut visible_chrome, &mut visible_ff);
            }
        }

        for (tid, wv) in &self.chrome_tabs {
            if let Some(&(rx, ry, rw, rh)) = visible_chrome.get(tid) {
                let _ = wv.set_bounds(Rect {
                    position: LogicalPosition::new(rx, ry).into(),
                    size: LogicalSize::new(rw.max(50), rh.max(50)).into(),
                });
                let _ = wv.set_visible(true);
            } else {
                let _ = wv.set_visible(false);
            }
        }

        let parent_raw = window_raw_handle_isize(window);
        if let Some((rx, ry, rw, rh)) = visible_ff {
            let phys_rect = platform::ViewportRect {
                x: (rx as f64 * scale) as i32,
                y: (ry as f64 * scale) as i32,
                width: (rw as f64 * scale) as i32,
                height: (rh as f64 * scale) as i32,
            };
            let _ = self
                .firefox
                .sync_dock(parent_raw, phys_rect, true, self.settings.dock_mode);
        } else {
            let vp_rect = self.current_viewport_rect(window);
            let _ = self
                .firefox
                .sync_dock(parent_raw, vp_rect, false, self.settings.dock_mode);
        }
    }

    fn schedule_firefox_dock_retries(&self) {
        let p = self.proxy.clone();
        std::thread::spawn(move || {
            for _ in 0..70 {
                std::thread::sleep(Duration::from_millis(50));
                if p.send_event(UserEvent::DockRetry).is_err() {
                    break;
                }
            }
        });
    }

    fn close_tab_by_id(
        &mut self,
        tid: &str,
        window: &Window,
        #[cfg(target_os = "linux")] gtk_fixed: &gtk::Fixed,
    ) {
        let Some(idx) = self.tabs.iter().position(|t| t.id == tid) else {
            return;
        };
        let removed = self.tabs.remove(idx);
        if removed.engine == CoreEngine::Chrome {
            self.chrome_tabs.remove(tid);
        } else {
            self.firefox.close_tab(tid);
        }
        let is_private = removed.space_id == PRIVATE_SPACE_ID;
        if !is_private {
            let _ = self.db.delete_tab(tid);
            self.closed_tabs_stack.push(removed.clone());
            if self.closed_tabs_stack.len() > 25 {
                self.closed_tabs_stack.remove(0);
            }
        }
        self.space_last_tab.retain(|_, v| v != tid);

        if self.split.active
            && (self.split.primary_tab_id.as_deref() == Some(tid)
                || self.split.secondary_tab_id.as_deref() == Some(tid))
        {
            self.split.active = false;
            self.split.secondary_tab_id = None;
        }

        let was_active = self.active_tab_id.as_deref() == Some(tid);
        if was_active {
            let next_id = self
                .tabs
                .iter()
                .find(|t| t.space_id == self.active_space_id)
                .or_else(|| self.tabs.first())
                .map(|t| t.id.clone());
            if let Some(nid) = next_id {
                let _ = self.activate_tab(&nid, window, #[cfg(target_os = "linux")] gtk_fixed);
            } else {
                self.active_tab_id = None;
                let v = self.default_idle_overlay();
                self.overlay_view = Some(v.clone());
                if v == "home" {
                    self.push_home_data();
                }
                self.push_overlay_js( "view", json!({ "view": v, "snapshot": self.snapshot_json(window) }));
                self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                        self.refresh_ram();
                self.broadcast_state(window);
            }
        } else {
            self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                    self.refresh_ram();
            self.broadcast_state(window);
        }
        self.push_js(
            &self.sidebar_wv,
            "toast",
            json!({ "message": "Closed tab", "undo_action": "reopen_closed_tab" }),
        );
    }

    fn build_combined_init_script(&self, target_url: &str) -> String {
        let host = normalize_host(target_url);
        let prefs = self
            .site_prefs
            .iter()
            .find(|p| p.host == host)
            .cloned()
            .unwrap_or_else(|| SitePrefs {
                host: host.clone(),
                ..Default::default()
            });
        let mut s = TrackerBlocker::site_prefs_injection_snippet(&prefs);
        if !prefs.compat_mode {
            s.push('\n');
            s.push_str(&self.blocker.block_script_snippet());
            let reject_on = self.settings.cookie_reject_enabled && prefs.cookie_reject;
            let reject_js = self.blocker.cookie_autoconsent_snippet(reject_on);
            if !reject_js.is_empty() {
                s.push('\n');
                s.push_str(&reject_js);
            }
        }
        if let Ok(scripts) = self.db.list_user_scripts() {
            let extra = build_userscript_injection(&scripts);
            if !extra.is_empty() {
                s.push('\n');
                s.push_str(&extra);
            }
        }
        s.push_str(
            r#"
(function(){
  if (window.__velaHooksInstalled) return;
  window.__velaHooksInstalled = true;
  document.addEventListener("click", (e) => {
    if (!e.shiftKey || e.button !== 0 || e.ctrlKey || e.metaKey || e.altKey) return;
    const a = e.target && e.target.closest ? e.target.closest("a[href]") : null;
    if (a && /^https?:\/\//i.test(a.href) && window.ipc && typeof window.ipc.postMessage === "function") {
      e.preventDefault();
      e.stopPropagation();
      try { window.ipc.postMessage(JSON.stringify({ vela_internal: "peek_link", url: a.href })); } catch {}
    }
  }, true);
  window.__velaSyncEnabled = false;
  window.__velaSyncIgnore = false;
  window.__velaSyncScroll = (on) => { window.__velaSyncEnabled = Boolean(on); };
  let scrollTimer = 0;
  window.addEventListener("scroll", () => {
    if (!window.__velaSyncEnabled || window.__velaSyncIgnore) return;
    if (scrollTimer) return;
    scrollTimer = setTimeout(() => {
      scrollTimer = 0;
      const max = Math.max(1, (document.documentElement.scrollHeight || 0) - window.innerHeight);
      const ratio = Math.min(1, Math.max(0, window.scrollY / max));
      if (window.ipc && typeof window.ipc.postMessage === "function") {
        try { window.ipc.postMessage(JSON.stringify({ vela_internal: "sync_scroll", ratio })); } catch {}
      }
    }, 45);
  }, { passive: true });
  window.__velaErrCount = 0;
  window.__velaBrokenSent = false;
  const onRuntimeErr = () => {
    window.__velaErrCount++;
    if (window.__velaErrCount >= 3 && !window.__velaBrokenSent && window.ipc && typeof window.ipc.postMessage === "function") {
      window.__velaBrokenSent = true;
      try { window.ipc.postMessage(JSON.stringify({ vela_internal: "page_broken", url: location.href, errors: window.__velaErrCount })); } catch {}
    }
  };
  window.addEventListener("error", onRuntimeErr);
  window.addEventListener("unhandledrejection", onRuntimeErr);
  window.__velaLinkToRight = false;
  window.__velaSetLinkToRight = (on) => { window.__velaLinkToRight = Boolean(on); };
  document.addEventListener("click", (e) => {
    if (!window.__velaLinkToRight || e.button !== 0 || e.shiftKey || e.ctrlKey || e.metaKey || e.altKey) return;
    const a = e.target && e.target.closest ? e.target.closest("a[href]") : null;
    if (a && /^https?:\/\//i.test(a.href) && window.ipc && typeof window.ipc.postMessage === "function") {
      e.preventDefault();
      e.stopPropagation();
      try { window.ipc.postMessage(JSON.stringify({ vela_internal: "link_to_right", url: a.href })); } catch {}
    }
  }, true);
  const ensureHoverPill = () => {
    let el = document.getElementById("vela-hover-url");
    if (!el && document.documentElement) {
      el = document.createElement("div");
      el.id = "vela-hover-url";
      el.style.cssText = "position:fixed;left:8px;bottom:8px;z-index:2147483645;max-width:52vw;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;padding:4px 9px;border-radius:6px;background:rgba(15,15,15,0.9);color:#f6f1e7;font:600 11px/1.2 system-ui,sans-serif;pointer-events:none;opacity:0;transition:opacity 100ms;";
      document.documentElement.appendChild(el);
    }
    return el;
  };
  document.addEventListener("mouseover", (e) => {
    const a = e.target && e.target.closest ? e.target.closest("a[href]") : null;
    const el = ensureHoverPill();
    if (!el) return;
    if (a && /^https?:\/\//i.test(a.href)) { el.textContent = a.href; el.style.opacity = "1"; }
    else el.style.opacity = "0";
  }, { passive: true });
  document.addEventListener("mouseout", (e) => {
    if (e.target && e.target.closest && e.target.closest("a[href]")) {
      const el = document.getElementById("vela-hover-url");
      if (el) el.style.opacity = "0";
    }
  }, { passive: true });
  const reportLogin = () => {
    if (document.querySelector('input[type="password"]') && window.ipc && typeof window.ipc.postMessage === "function") {
      try { window.ipc.postMessage(JSON.stringify({ vela_internal: "login_form", origin: location.href })); } catch {}
    }
  };
  setTimeout(reportLogin, 600);
  document.addEventListener("submit", (e) => {
    const f = e.target;
    if (!f || !f.querySelector || !window.ipc || typeof window.ipc.postMessage !== "function") return;
    const pw = f.querySelector('input[type="password"]');
    if (!pw || !pw.value) return;
    const u = f.querySelector('input[type="email"],input[name*="user" i],input[name*="mail" i],input[type="text"]');
    try { window.ipc.postMessage(JSON.stringify({ vela_internal: "login_submit", origin: location.href, username: (u && u.value) || "", password: pw.value })); } catch {}
  }, true);
})();
"#,
        );
        s
    }

    fn site_prefs_for_host(&self, host: &str) -> SitePrefs {
        let norm = normalize_host(host);
        self.site_prefs
            .iter()
            .find(|p| p.host == norm)
            .cloned()
            .unwrap_or_else(|| SitePrefs {
                host: norm,
                ..Default::default()
            })
    }

    fn apply_live_site_prefs(&self, tab_id: &str, prefs: &SitePrefs) {
        let snippet = TrackerBlocker::site_prefs_injection_snippet(prefs);
        let mut js = String::new();
        if prefs.zoom_pct == 100 {
            js.push_str("try { (document.documentElement || document.body).style.zoom = ''; } catch {}\n");
        }
        if !prefs.dark_page || prefs.compat_mode {
            js.push_str("try { document.getElementById('vela-dark-page')?.remove(); } catch {}\n");
        }
        if prefs.zapped_selectors.is_empty() || prefs.compat_mode {
            js.push_str("try { document.getElementById('vela-zaps')?.remove(); } catch {}\n");
        }
        if prefs.compat_mode {
            js.push_str("try { document.getElementById('vela-boost')?.remove(); } catch {}\n");
        }
        js.push_str(&snippet);
        self.eval_on_tab(tab_id, &js);
    }

    fn ensure_tab_loaded(
        &mut self,
        tab_id: &str,
        window: &Window,
        #[cfg(target_os = "linux")] gtk_fixed: &gtk::Fixed,
    ) -> Result<(), String> {
        let Some(idx) = self.tabs.iter().position(|t| t.id == tab_id) else {
            return Err("tab not found".to_string());
        };
        let url = self.tabs[idx].url.clone();
        let engine = self.tabs[idx].engine;
        let space_id = self.tabs[idx].space_id.clone();
        let is_private = space_id == PRIVATE_SPACE_ID;
        let now = Utc::now().timestamp_millis();

        match engine {
            CoreEngine::Chrome => {
                if let Some(wv) = self.chrome_tabs.get(tab_id) {
                    if self.tabs[idx].sleep_state == TabSleepState::Suspended {
                        platform::webview_resume(wv);
                        platform::webview_set_low_memory(wv, false);
                    }
                    self.tabs[idx].sleep_state = TabSleepState::Active;
                    self.tabs[idx].last_active_ms = now;
                    if !is_private {
                        let _ = self.db.upsert_tab(&self.tabs[idx]);
                    }
                    return Ok(());
                }
                let tid_title = tab_id.to_string();
                let tid_nav = tab_id.to_string();
                let tid_ipc = tab_id.to_string();
                let proxy_t = self.proxy.clone();
                let proxy_n = self.proxy.clone();
                let proxy_nw = self.proxy.clone();
                let proxy_dl_s = self.proxy.clone();
                let proxy_dl_c = self.proxy.clone();
                let proxy_ipc = self.proxy.clone();
                let dl_base = dirs::download_dir().unwrap_or_else(|| self.data_dir.join("downloads"));
                let blocker = Arc::clone(&self.blocker);
                let init_js = self.build_combined_init_script(&url);
                let target = if url.is_empty() { "about:blank".to_string() } else { url.clone() };

                let mut builder = WebViewBuilder::new_with_web_context(&mut self.web_context)
                    .with_url(&target)
                    .with_initialization_script(&init_js)
                    .with_document_title_changed_handler(move |title| {
                        let _ = proxy_t.send_event(UserEvent::TabTitle { tab_id: tid_title.clone(), title });
                    })
                    .with_navigation_handler(move |next_url| {
                        if blocker.should_block(&next_url, None) {
                            return false;
                        }
                        let _ = proxy_n.send_event(UserEvent::TabNavigated { tab_id: tid_nav.clone(), url: next_url });
                        true
                    })
                    .with_new_window_req_handler(move |new_url, _features| {
                        if !new_url.is_empty() && new_url != "about:blank" {
                            let _ = proxy_nw.send_event(UserEvent::OpenUrlInNewTab(new_url));
                        }
                        wry::NewWindowResponse::Deny
                    })
                    .with_download_started_handler(move |dl_url, dl_path| {
                        let _ = std::fs::create_dir_all(&dl_base);
                        let fname = dl_path
                            .file_name()
                            .map(|f| f.to_string_lossy().to_string())
                            .or_else(|| {
                                url::Url::parse(&dl_url)
                                    .ok()
                                    .and_then(|u| u.path_segments()?.next_back().map(|s| s.to_string()))
                                    .filter(|s| !s.is_empty())
                            })
                            .unwrap_or_else(|| format!("download-{}", Utc::now().timestamp()));
                        let dest = dl_base.join(&fname);
                        *dl_path = dest.clone();
                        let _ = proxy_dl_s.send_event(UserEvent::DownloadStarted {
                            url: dl_url,
                            filename: fname,
                            path: dest.to_string_lossy().to_string(),
                        });
                        true
                    })
                    .with_download_completed_handler(move |dl_url, dl_path, success| {
                        let _ = proxy_dl_c.send_event(UserEvent::DownloadCompleted {
                            url: dl_url,
                            path: dl_path.map(|p| p.to_string_lossy().to_string()),
                            success,
                        });
                    })
                    .with_ipc_handler(move |req| {
                        if let Ok(v) = serde_json::from_str::<Value>(req.body()) {
                            match v.get("vela_internal").and_then(|x| x.as_str()).unwrap_or("") {
                                "zap_selector" => {
                                    if let Some(sel) = v.get("selector").and_then(|x| x.as_str()) {
                                        let _ = proxy_ipc.send_event(UserEvent::ZapSelectorCaptured {
                                            tab_id: tid_ipc.clone(),
                                            selector: sel.to_string(),
                                        });
                                    }
                                }
                                "peek_link" => {
                                    if let Some(u) = v.get("url").and_then(|x| x.as_str())
                                        && (u.starts_with("https://") || u.starts_with("http://"))
                                        && u.len() <= 2048
                                    {
                                        let _ = proxy_ipc.send_event(UserEvent::PeekUrl {
                                            url: u.to_string(),
                                            engine: CoreEngine::Chrome,
                                        });
                                    }
                                }
                                "clip_note" => {
                                    let title = v.get("title").and_then(|x| x.as_str()).unwrap_or("Clipped Page").to_string();
                                    let url = v.get("url").and_then(|x| x.as_str()).unwrap_or("").to_string();
                                    let excerpt = v.get("excerpt").and_then(|x| x.as_str()).unwrap_or("").chars().take(3000).collect();
                                    let _ = proxy_ipc.send_event(UserEvent::ClipNoteCaptured {
                                        tab_id: tid_ipc.clone(),
                                        title,
                                        url,
                                        excerpt,
                                    });
                                }
                                "sync_scroll" => {
                                    if let Some(ratio) = v.get("ratio").and_then(|x| x.as_f64()) {
                                        let _ = proxy_ipc.send_event(UserEvent::ScrollSync {
                                            tab_id: tid_ipc.clone(),
                                            ratio: ratio.clamp(0.0, 1.0),
                                        });
                                    }
                                }
                                "find_count" => {
                                    let current = v.get("current").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                                    let total = v.get("total").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                                    let _ = proxy_ipc.send_event(UserEvent::FindCount {
                                        tab_id: tid_ipc.clone(),
                                        current,
                                        total,
                                    });
                                }
                                "login_form" => {
                                    let origin = v.get("origin").and_then(|x| x.as_str()).unwrap_or("").to_string();
                                    let _ = proxy_ipc.send_event(UserEvent::LoginFormDetected {
                                        tab_id: tid_ipc.clone(),
                                        origin,
                                    });
                                }
                                "login_submit" => {
                                    let origin = v.get("origin").and_then(|x| x.as_str()).unwrap_or("").to_string();
                                    let username = v.get("username").and_then(|x| x.as_str()).unwrap_or("").to_string();
                                    let password = v.get("password").and_then(|x| x.as_str()).unwrap_or("").to_string();
                                    if !password.is_empty() {
                                        let _ = proxy_ipc.send_event(UserEvent::LoginSubmitted {
                                            tab_id: tid_ipc.clone(),
                                            origin,
                                            username,
                                            password,
                                        });
                                    }
                                }
                                "parity" => {
                                    if let Ok(metrics) = serde_json::from_value::<ParityPaneMetrics>(v.clone()) {
                                        let _ = proxy_ipc.send_event(UserEvent::ParitySample { metrics });
                                    }
                                }
                                "page_broken" => {
                                    let url = v.get("url").and_then(|x| x.as_str()).unwrap_or("").to_string();
                                    let errors = v.get("errors").and_then(|x| x.as_u64()).unwrap_or(3) as u32;
                                    let _ = proxy_ipc.send_event(UserEvent::PageBroken { tab_id: tid_ipc.clone(), url, errors });
                                }
                                "link_to_right" => {
                                    if let Some(url) = v.get("url").and_then(|x| x.as_str()) {
                                        let _ = proxy_ipc.send_event(UserEvent::LinkToRight { url: url.to_string() });
                                    }
                                }
                                "tracker_blocked" => {
                                    let ph = v.get("page_host").and_then(|x| x.as_str()).unwrap_or("").to_string();
                                    let th = v.get("tracker_host").and_then(|x| x.as_str()).unwrap_or("").to_string();
                                    if !ph.is_empty() && !th.is_empty() {
                                        let _ = proxy_ipc.send_event(UserEvent::TrackerBlocked { page_host: ph, tracker_host: th });
                                    }
                                }
                                _ => {}
                            }
                        }
                    });

                // Per-Space Session Containers + ephemeral InPrivate Space (same WebContext, 0 extra browser processes)
                if is_private {
                    builder = builder.with_incognito(true);
                } else if space_id != "space-personal" {
                    #[cfg(target_os = "windows")]
                    {
                        use wry::WebViewBuilderExtWindows;
                        builder = builder.with_profile_name(sanitize_space_profile(&space_id));
                    }
                }

                let wv = build_styled_webview(
                    builder,
                    window,
                    #[cfg(target_os = "linux")]
                    gtk_fixed,
                    Rect {
                        position: LogicalPosition::new(262, TOPBAR_H).into(),
                        size: LogicalSize::new(900, 700).into(),
                    },
                )
                .map_err(|e| format!("Chrome Core WebView error: {e}"))?;

                let p_sc = self.proxy.clone();
                platform::webview_attach_accelerators(
                    &wv,
                    self.fullscreen_flag.clone(),
                    self.custom_shortcuts.clone(),
                    move |cmd| {
                        let _ = p_sc.send_event(UserEvent::Shortcut(cmd.to_string()));
                    },
                );
                platform::webview_attach_permission_handler(&wv, self.perm_cache.clone());

                let p_fs = self.proxy.clone();
                let tid_fs = tab_id.to_string();
                platform::webview_attach_fullscreen_handler(&wv, move |fs| {
                    let _ = p_fs.send_event(UserEvent::HtmlFullscreenChanged {
                        tab_id: tid_fs.clone(),
                        fullscreen: fs,
                    });
                });

                let p_cm = self.proxy.clone();
                let cm_spaces: Vec<(String, String)> = self
                    .spaces
                    .iter()
                    .filter(|s| s.id != PRIVATE_SPACE_ID)
                    .take(2)
                    .map(|s| (s.id.clone(), s.name.clone()))
                    .collect();
                platform::webview_attach_context_menu(&wv, cm_spaces, move |action| {
                    let _ = p_cm.send_event(UserEvent::WebContextMenu(action));
                });

                if let Some(pid) = platform::webview_browser_pid(&wv) {
                    self.chrome_pids.insert(pid);
                }
                if !is_private
                    && let Ok(exts) = self.db.list_extensions()
                {
                    for ext in exts {
                        if ext.enabled && ext.kind == "chrome_unpacked"
                            && let Some(ref p) = ext.install_path
                        {
                            let _ = platform::webview_add_extension(&wv, p);
                        }
                    }
                }
                self.chrome_tabs.insert(tab_id.to_string(), wv);
            }
            CoreEngine::Firefox => {
                if self.tabs[idx].sleep_state == TabSleepState::Active && self.firefox.has_tab(tab_id) {
                    self.tabs[idx].last_active_ms = now;
                    return Ok(());
                }
                let dock_ctx = Some(self.firefox_dock_ctx(window));
                self.firefox.open_or_navigate(tab_id, &url, &space_id, dock_ctx)?;
                let prefs = self.site_prefs_for_host(&normalize_host(&url));
                self.apply_live_site_prefs(tab_id, &prefs);
                self.schedule_firefox_dock_retries();
            }
        }

        self.tabs[idx].sleep_state = TabSleepState::Active;
        self.tabs[idx].last_active_ms = now;
        if !is_private {
            let _ = self.db.upsert_tab(&self.tabs[idx]);
            let _ = self.db.record_visit(&url, &self.tabs[idx].title, None, None);
        }
        Ok(())
    }

    fn activate_tab(
        &mut self,
        tab_id: &str,
        window: &Window,
        #[cfg(target_os = "linux")] gtk_fixed: &gtk::Fixed,
    ) -> Result<(), String> {
        if self.overlay_view.take().is_some() {
            self.overlay_wv = None;
        }
        self.mark_onboarding_completed();
        self.ensure_tab_loaded(tab_id, window, #[cfg(target_os = "linux")] gtk_fixed)?;
        self.active_tab_id = Some(tab_id.to_string());
        if self.split.active {
            self.split.primary_tab_id = Some(tab_id.to_string());
        }
        if let Some(t) = self.tabs.iter().find(|x| x.id == tab_id) {
            self.active_space_id = t.space_id.clone();
            self.space_last_tab.insert(t.space_id.clone(), tab_id.to_string());
            if t.engine == CoreEngine::Firefox {
                self.firefox.activate_tab(tab_id);
            }
        }
        self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                self.refresh_ram();
        self.broadcast_state(window);
        Ok(())
    }

    fn is_focus_blocked(&self, url: &str) -> bool {
        if !self.focus_mode {
            return false;
        }
        let host = normalize_host(url);
        if host.is_empty() {
            return false;
        }
        self.settings.focus_blocked_domains.iter().any(|d| {
            let nd = normalize_host(d);
            !nd.is_empty() && (host == nd || host.ends_with(&format!(".{nd}")))
        })
    }

    fn sync_link_to_right_flags(&self) {
        let on = self.split.active && self.split.link_to_right;
        let primary = self.split.primary_tab_id.as_deref();
        for t in &self.tabs {
            let flag = on && Some(t.id.as_str()) == primary;
            let js = format!("try {{ window.__velaSetLinkToRight && window.__velaSetLinkToRight({flag}); }} catch {{}}");
            self.eval_on_tab(&t.id, &js);
        }
    }

    fn create_tab(
        &mut self,
        url: &str,
        engine: Option<CoreEngine>,
        group: TabGroupKind,
        window: &Window,
        #[cfg(target_os = "linux")] gtk_fixed: &gtk::Fixed,
    ) -> Result<String, String> {
        let engines = self.db.list_search_engines().unwrap_or_default();
        let resolved = if url.is_empty() {
            "about:blank".to_string()
        } else {
            vela_core::db::resolve_omnibox_input(url, &engines)
        };
        if self.is_focus_blocked(&resolved) {
            let h = normalize_host(&resolved);
            self.push_js(
                &self.sidebar_wv,
                "toast",
                json!({ "message": format!("Blocked by Focus Mode: {h} (Ctrl+Shift+F to exit)") }),
            );
            return Err(format!("Blocked by Focus Mode: {h}"));
        }
        let mut target_space = self.active_space_id.clone();
        let eng = if let Some(explicit) = engine {
            explicit
        } else if let Some(rule) = match_domain_route(&resolved, &self.domain_routes).cloned() {
            if let Some(ref sp_id) = rule.space_id
                && self.spaces.iter().any(|s| &s.id == sp_id)
            {
                target_space = sp_id.clone();
                self.active_space_id = sp_id.clone();
            }
            let label = if rule.engine == CoreEngine::Firefox { "Firefox Core" } else { "Chrome Core" };
            self.push_js(
                &self.sidebar_wv,
                "toast",
                json!({ "message": format!("Routed to {label} ({})", rule.pattern) }),
            );
            rule.engine
        } else {
            self.settings.default_engine
        };
        let id = format!("tab-{}", Uuid::new_v4());
        let now = Utc::now().timestamp_millis();
        let tab = Tab {
            id: id.clone(),
            space_id: target_space,
            folder_id: None,
            group_kind: group,
            title: if resolved == "about:blank" { "New Tab".to_string() } else { resolved.clone() },
            url: resolved,
            favicon_url: None,
            engine: eng,
            sleep_state: TabSleepState::Hibernated,
            is_playing_audio: false,
            is_pinned_audio: false,
            scroll_y: 0.0,
            last_active_ms: now,
            sort_order: self.tabs.len() as i64,
        };
                let is_priv = tab.space_id == PRIVATE_SPACE_ID;
        if !is_priv {
            let _ = self.db.upsert_tab(&tab);
        }
        self.tabs.push(tab);
        self.activate_tab(&id, window, #[cfg(target_os = "linux")] gtk_fixed)?;
        Ok(id)
    }

    fn switch_tab_engine(
        &mut self,
        tab_id: &str,
        target_engine: CoreEngine,
        carry_cookies: bool,
        window: &Window,
        #[cfg(target_os = "linux")] gtk_fixed: &gtk::Fixed,
    ) -> Result<(), String> {
        let Some(idx) = self.tabs.iter().position(|t| t.id == tab_id) else {
            return Err("tab not found".to_string());
        };
        let old_engine = self.tabs[idx].engine;
        if old_engine == target_engine {
            return Ok(());
        }
        let url = self.tabs[idx].url.clone();

        let mut cookies_to_carry: Vec<PortableCookie> = Vec::new();
        if carry_cookies && let Ok(parsed) = url::Url::parse(&url) && let Some(domain) = parsed.host_str() {
            match old_engine {
                CoreEngine::Chrome => {
                    if let Some(wv) = self.chrome_tabs.get(tab_id)
                        && let Ok(list) = wv.cookies_for_url(&url)
                    {
                        for c in list {
                            cookies_to_carry.push(PortableCookie {
                                name: c.name().to_string(),
                                value: c.value().to_string(),
                                domain: c.domain().unwrap_or(domain).to_string(),
                                path: c.path().unwrap_or("/").to_string(),
                                expires_unix: None,
                                is_secure: c.secure().unwrap_or(false),
                                is_http_only: c.http_only().unwrap_or(false),
                                same_site: "lax".to_string(),
                            });
                        }
                    }
                }
                CoreEngine::Firefox => {
                    cookies_to_carry = self.firefox.export_cookies(Some(domain));
                }
            }
        }

        match old_engine {
            CoreEngine::Chrome => { self.chrome_tabs.remove(tab_id); }
            CoreEngine::Firefox => { self.firefox.close_tab(tab_id); }
        }
        self.tabs[idx].engine = target_engine;
        self.tabs[idx].sleep_state = TabSleepState::Hibernated;
        self.persist_tab(&self.tabs[idx]);

        if target_engine == CoreEngine::Firefox && !cookies_to_carry.is_empty() {
            self.apply_cookies_to_tab(tab_id, CoreEngine::Firefox, &cookies_to_carry, window);
        }

        self.activate_tab(tab_id, window, #[cfg(target_os = "linux")] gtk_fixed)?;

        if target_engine == CoreEngine::Chrome && !cookies_to_carry.is_empty() {
            self.apply_cookies_to_tab(tab_id, CoreEngine::Chrome, &cookies_to_carry, window);
        }
        Ok(())
    }

    fn hibernate_tab(&mut self, tab_id: &str) {
        let Some(idx) = self.tabs.iter().position(|t| t.id == tab_id) else {
            return;
        };
        match self.tabs[idx].engine {
            CoreEngine::Chrome => { self.chrome_tabs.remove(tab_id); }
            CoreEngine::Firefox => { self.firefox.close_tab(tab_id); }
        }
        self.tabs[idx].sleep_state = TabSleepState::Hibernated;
        self.persist_tab(&self.tabs[idx]);
    }

    fn suspend_tab(&mut self, tab_id: &str, low_mem_only: bool) {
        let Some(idx) = self.tabs.iter().position(|t| t.id == tab_id) else {
            return;
        };
        if self.tabs[idx].engine == CoreEngine::Chrome
            && let Some(wv) = self.chrome_tabs.get(tab_id)
        {
            // Never mix TrySuspend and LowMemoryTarget concurrently on the same tab.
            if low_mem_only {
                platform::webview_set_low_memory(wv, true);
            } else {
                platform::webview_try_suspend(wv);
            }
            self.tabs[idx].sleep_state = TabSleepState::Suspended;
            self.persist_tab(&self.tabs[idx]);
        }
    }

    fn trim_and_sleep_all_inactive(&mut self, window: &Window) {
        let mut protected: HashSet<String> = HashSet::new();
        if let Some(ref id) = self.active_tab_id { protected.insert(id.clone()); }
        if self.split.active {
            if let Some(ref id) = self.split.primary_tab_id { protected.insert(id.clone()); }
            if let Some(ref id) = self.split.secondary_tab_id { protected.insert(id.clone()); }
        }
        let ids: Vec<String> = self
            .tabs
            .iter()
            .filter(|t| !protected.contains(&t.id) && t.sleep_state != TabSleepState::Hibernated)
            .map(|t| t.id.clone())
            .collect();
        for id in ids { self.hibernate_tab(&id); }
        if !self.firefox.has_awake_tabs() { self.firefox.shutdown(); }
        let mut trim_pids = vec![std::process::id()];
        trim_pids.extend(self.chrome_pids.iter().copied());
        ProcessMemoryInspector::trim_working_set(&ProcessMemoryInspector::collect_descendants(&trim_pids));
                self.refresh_ram();
        self.broadcast_state(window);
    }

    fn toggle_command_bar(
        &mut self,
        window: &Window,
        show: bool,
        event_loop: Option<&tao::event_loop::EventLoopWindowTarget<UserEvent>>,
    ) {
        self.cmd_visible = show;
        if show {
            if self.cmd_panel.is_none()
                && let Some(elwt) = event_loop
                && let Ok(cmd_window) = WindowBuilder::new()
                    .with_title("Vela Command Bar")
                    .with_decorations(false)
                    .with_always_on_top(true)
                    .with_visible(false)
                    .with_inner_size(LogicalSize::new(640.0, 420.0))
                    .build(elwt)
            {
                platform::apply_rounded_corners(window_raw_handle_isize(&cmd_window));
                let proxy_cmd = self.proxy.clone();
                let mut b = WebViewBuilder::new_with_web_context(&mut self.web_context)
                    .with_custom_protocol("vela".into(), make_protocol_handler())
                    .with_url("vela://localhost/commandbar.html")
                    .with_ipc_handler(move |req| {
                        let _ = proxy_cmd.send_event(UserEvent::Ipc {
                            source: "commandbar".into(),
                            raw: req.body().clone(),
                        });
                    });
                #[cfg(target_os = "windows")]
                {
                    use wry::WebViewBuilderExtWindows;
                    b = b
                        .with_additional_browser_args(SHARED_BROWSER_ARGS)
                        .with_browser_extensions_enabled(true);
                }
                #[cfg(target_os = "linux")]
                {
                    use tao::platform::unix::WindowExtUnix;
                    use wry::WebViewBuilderExtUnix;
                    if let Some(vbox) = cmd_window.default_vbox()
                        && let Ok(cmd_wv) = b.build_gtk(vbox)
                    {
                        self.cmd_panel = Some((cmd_window, cmd_wv));
                    }
                }
                #[cfg(not(target_os = "linux"))]
                if let Ok(cmd_wv) = b.build(&cmd_window) {
                    self.cmd_panel = Some((cmd_window, cmd_wv));
                }
            }
            let Some((cmd_window, cmd_wv)) = self.cmd_panel.as_ref() else {
                self.cmd_visible = false;
                return;
            };
            self.cmd_opened_at = Some(std::time::Instant::now());
            platform::webview_set_low_memory(cmd_wv, false);
            let pos = window.outer_position().unwrap_or_default();
            let scale = window.scale_factor();
            let win_size = window.inner_size().to_logical::<f64>(scale);
            let cw = 640.0;
            let x = (pos.x as f64 / scale) + (win_size.width - cw) / 2.0;
            let y = (pos.y as f64 / scale) + 84.0;
            cmd_window.set_outer_position(LogicalPosition::new(x, y));
            cmd_window.set_visible(true);
            cmd_window.set_focus();
            let _ = cmd_wv.focus();
            let engines = self.db.list_search_engines().unwrap_or_default();
            let initial = self.db.search_command_bar("", &self.tabs).unwrap_or_default();
            let active_eng = self
                .active_tab_id
                .as_ref()
                .and_then(|id| self.tabs.iter().find(|t| &t.id == id))
                .map(|t| t.engine)
                .unwrap_or(self.settings.default_engine);
            self.push_js(
                cmd_wv,
                "open",
                json!({
                    "results": initial,
                    "engines": engines,
                    "default_engine": active_eng,
                    "theme": self.settings.theme,
                    "custom_theme": self.active_custom_theme()
                }),
            );
        } else {
            self.cmd_opened_at = None;
            if let Some((cmd_window, cmd_wv)) = self.cmd_panel.as_ref() {
                cmd_window.set_visible(false);
                platform::webview_set_low_memory(cmd_wv, true);
            }
        }
    }

    fn open_float_window(
        &mut self,
        is_peek: bool,
        url: &str,
        engine: CoreEngine,
        event_loop: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
        parent: &Window,
    ) -> Result<(), String> {
        let resolved = if url.is_empty() {
            "https://developer.mozilla.org/".to_string()
        } else {
            url.to_string()
        };
        let (w, h, bar_h, title, bar_url) = if is_peek {
            (920.0, 660.0, 44.0, "Vela Peek", "vela://localhost/peek.html")
        } else {
            (520.0, 680.0, 46.0, "Vela Mini", "vela://localhost/mini.html")
        };
        let ppos = parent.outer_position().unwrap_or_default();
        let pscale = parent.scale_factor();
        let psize = parent.inner_size().to_logical::<f64>(pscale);
        let fx = (ppos.x as f64 / pscale) + (psize.width - w) / 2.0;
        let fy = (ppos.y as f64 / pscale) + (psize.height - h) / 2.0;

        let fw = WindowBuilder::new()
            .with_title(title)
            .with_decorations(false)
            .with_always_on_top(true)
            .with_position(LogicalPosition::new(fx.max(40.0), fy.max(40.0)))
            .with_inner_size(LogicalSize::new(w, h))
            .build(event_loop)
            .map_err(|e| e.to_string())?;
        platform::apply_rounded_corners(window_raw_handle_isize(&fw));

        let proxy_b = self.proxy.clone();
        let src = if is_peek { "peek" } else { "mini" };
        let bar_builder = WebViewBuilder::new_with_web_context(&mut self.web_context)
            .with_custom_protocol("vela".into(), make_protocol_handler())
            .with_url(bar_url)
            .with_bounds(Rect {
                position: LogicalPosition::new(0, 0).into(),
                size: LogicalSize::new(w, bar_h).into(),
            })
            .with_ipc_handler(move |req| {
                let _ = proxy_b.send_event(UserEvent::Ipc {
                    source: src.into(),
                    raw: req.body().clone(),
                });
            });
        #[cfg(target_os = "linux")]
        let fw_fixed = {
            use gtk::prelude::*;
            use tao::platform::unix::WindowExtUnix;
            let fixed = gtk::Fixed::new();
            if let Some(vbox) = fw.default_vbox() {
                vbox.pack_start(&fixed, true, true, 0);
                fixed.show_all();
            }
            fixed
        };
        #[cfg(target_os = "windows")]
        let bar_wv = {
            use wry::WebViewBuilderExtWindows;
            bar_builder
                .with_additional_browser_args(SHARED_BROWSER_ARGS)
                .with_browser_extensions_enabled(true)
                .build_as_child(&fw)
                .map_err(|e| e.to_string())?
        };
        #[cfg(target_os = "macos")]
        let bar_wv = bar_builder.build_as_child(&fw).map_err(|e| e.to_string())?;
        #[cfg(target_os = "linux")]
        let bar_wv = {
            use wry::WebViewBuilderExtUnix;
            bar_builder.build_gtk(&fw_fixed).map_err(|e| e.to_string())?
        };

        let content_builder = WebViewBuilder::new_with_web_context(&mut self.web_context)
            .with_url(&resolved)
            .with_bounds(Rect {
                position: LogicalPosition::new(0.0, bar_h).into(),
                size: LogicalSize::new(w, h - bar_h).into(),
            });
        #[cfg(target_os = "windows")]
        let content_wv = {
            use wry::WebViewBuilderExtWindows;
            content_builder
                .with_additional_browser_args(SHARED_BROWSER_ARGS)
                .with_browser_extensions_enabled(true)
                .build_as_child(&fw)
                .map_err(|e| e.to_string())?
        };
        #[cfg(target_os = "macos")]
        let content_wv = content_builder.build_as_child(&fw).map_err(|e| e.to_string())?;
        #[cfg(target_os = "linux")]
        let content_wv = {
            use wry::WebViewBuilderExtUnix;
            content_builder.build_gtk(&fw_fixed).map_err(|e| e.to_string())?
        };

        let obj = FloatWindow {
            window: fw,
            bar_wv,
            content_wv,
            url: resolved,
            engine,
        };
        if is_peek {
            self.peek_win = Some(obj);
        } else {
            self.mini_win = Some(obj);
        }
        self.broadcast_state(parent);
        Ok(())
    }

    fn run_governor_tick(
        &mut self,
        window: &Window,
        #[cfg(target_os = "linux")] gtk_fixed: &gtk::Fixed,
    ) {
        let now = Utc::now().timestamp_millis();

        // Check 12h auto-archive once per minute
        if self.settings.auto_archive_hours > 0 && now.saturating_sub(self.last_archive_ms) >= 60_000 {
            self.last_archive_ms = now;
            if let Ok(archived) = self.db.archive_stale_today_tabs(now, self.settings.auto_archive_hours)
                && !archived.is_empty()
            {
                let urls: HashSet<String> = archived.iter().map(|a| a.url.clone()).collect();
                for t in &self.tabs {
                    if t.group_kind == TabGroupKind::Today && urls.contains(&t.url) {
                        self.chrome_tabs.remove(&t.id);
                        self.firefox.close_tab(&t.id);
                    }
                }
                self.tabs = self.db.list_tabs().unwrap_or_default();
                self.broadcast_state(window);
            }
        }

        // Safety net: keep trying to dock Firefox if its window appeared after initial launch.
        if self.firefox.is_running() && self.firefox.dock_hwnd().is_none() {
            self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
        }

        if self.firefox.is_running() && now.saturating_sub(self.last_ff_poll_ms) >= 2000 {
            self.last_ff_poll_ms = now;
            if let Some(tid) = self.active_tab_id.clone()
                && let Some(idx) = self.tabs.iter().position(|t| t.id == tid)
                && self.tabs[idx].engine == CoreEngine::Firefox
                && let Some((u, title, scroll_y)) = self.firefox.page_info(&tid)
            {
                let mut changed = false;
                if !u.is_empty() && u != self.tabs[idx].url {
                    self.tabs[idx].url = u;
                    changed = true;
                }
                if !title.is_empty() && title != self.tabs[idx].title {
                    self.tabs[idx].title = title;
                    changed = true;
                }
                self.tabs[idx].scroll_y = scroll_y;
                if changed {
                    self.persist_tab(&self.tabs[idx]);
                    self.broadcast_state(window);
                }
            }
        }

        self.poll_chrome_audio();
        self.refresh_ram();
        let mut active_ids = HashSet::new();
        if let Some(ref id) = self.active_tab_id { active_ids.insert(id.clone()); }
        if self.split.active {
            if let Some(ref id) = self.split.primary_tab_id { active_ids.insert(id.clone()); }
            if let Some(ref id) = self.split.secondary_tab_id { active_ids.insert(id.clone()); }
        }

        let host_policies: HashMap<String, String> = self
            .site_prefs
            .iter()
            .filter(|p| p.ram_policy != "default" && !p.ram_policy.is_empty())
            .map(|p| (p.host.clone(), p.ram_policy.clone()))
            .collect();
        let actions = RamGovernor::evaluate_with_policies(
            &self.tabs,
            &active_ids,
            &self.settings,
            &self.ram,
            self.firefox.idle_since_ms(),
            now,
            &host_policies,
        );
        let mut changed = false;
        for act in actions {
            match act {
                RamGovernorAction::SoftSuspend { tab_id } => { self.suspend_tab(&tab_id, false); changed = true; }
                RamGovernorAction::LowMemoryTarget { tab_id } => { self.suspend_tab(&tab_id, true); changed = true; }
                RamGovernorAction::DeepHibernate { tab_id } => { self.hibernate_tab(&tab_id); changed = true; }
                RamGovernorAction::TeardownFirefoxCore => { self.firefox.shutdown(); changed = true; }
            }
        }
        if changed {
            self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                    self.refresh_ram();
        }
        self.broadcast_state(window);
    }

    fn handle_action(
        &mut self,
        action: &str,
        msg: &Value,
        window: &Window,
        event_loop: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
        #[cfg(target_os = "linux")] gtk_fixed: &gtk::Fixed,
    ) -> Value {
        match action {
            "init" | "get_state" => {
                self.refresh_ram();
                if action == "init"
                    && let Some(view) = self.overlay_view.clone()
                {
                    match view.as_str() {
                        "home" => self.push_home_data(),
                        "extensions" => {
                            let items = self.db.list_extensions().unwrap_or_default();
                            let scripts = self.db.list_user_scripts().unwrap_or_default();
                            self.push_overlay_js("extensions_data", json!({ "items": items }));
                            self.push_overlay_js("user_scripts_data", json!({ "items": scripts }));
                        }
                        "vault" => {
                            let items = self.db.list_vault_meta().unwrap_or_default();
                            self.push_overlay_js("vault_data", json!({ "items": items }));
                        }
                        "history" => {
                            let arch = self.db.list_archived_tabs(100).unwrap_or_default();
                            let hist = self.db.list_history("", 200).unwrap_or_default();
                            let bms = self.db.list_bookmarks("", 200).unwrap_or_default();
                            self.push_overlay_js("archived_data", json!({ "items": arch }));
                            self.push_overlay_js("history_data", json!({ "items": hist }));
                            self.push_overlay_js("bookmarks_data", json!({ "items": bms }));
                        }
                        _ => {}
                    }
                    self.push_overlay_js("view", json!({ "view": view, "snapshot": self.snapshot_json(window) }));
                }
                self.broadcast_state(window);
                json!({ "ok": true, "snapshot": self.snapshot_json(window) })
            }
            "window_drag" => { let _ = window.drag_window(); json!({ "ok": true }) }
            "window_minimize" => { window.set_minimized(true); json!({ "ok": true }) }
            "window_toggle_maximize" => {
                let next = !window.is_maximized();
                window.set_maximized(next);
                self.persist_window_geometry(window);
                self.broadcast_state(window);
                json!({ "ok": true, "maximized": next })
            }
            "window_drag_resize" => {
                let dir = match msg.get("direction").and_then(|v| v.as_str()).unwrap_or("") {
                    "e" => ResizeDirection::East,
                    "w" => ResizeDirection::West,
                    "n" => ResizeDirection::North,
                    "s" => ResizeDirection::South,
                    "ne" => ResizeDirection::NorthEast,
                    "nw" => ResizeDirection::NorthWest,
                    "sw" => ResizeDirection::SouthWest,
                    _ => ResizeDirection::SouthEast,
                };
                let _ = window.drag_resize_window(dir);
                json!({ "ok": true })
            }
            "window_close" | "quit" => {
                let p = self.proxy.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(120));
                    let _ = p.send_event(UserEvent::Quit);
                });
                json!({ "ok": true })
            }
            "toggle_sidebar" => {
                self.sidebar_collapsed = !self.sidebar_collapsed;
                self.persist_window_geometry(window);
                self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                self.broadcast_state(window);
                json!({ "ok": true, "mini": self.sidebar_collapsed, "collapsed": self.sidebar_collapsed })
            }
            "resize_sidebar" => {
                if !self.sidebar_collapsed && let Some(w) = msg.get("width").and_then(|v| v.as_i64()) {
                    self.sidebar_width = (w as i32).clamp(200, 360);
                    self.persist_window_geometry(window);
                    self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                }
                json!({ "ok": true, "width": if self.sidebar_collapsed { MINI_SIDEBAR_W } else { self.sidebar_width } })
            }
            "new_window" => {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe)
                        .args(["--data-dir", &self.data_dir.to_string_lossy(), "--new-instance"])
                        .spawn();
                    return json!({ "ok": true });
                }
                json!({ "ok": false })
            }
            "omnibox_query" => {
                let src = msg.get("source").and_then(|v| v.as_str()).unwrap_or("topbar");
                let q = msg.get("query").and_then(|v| v.as_str()).unwrap_or("");
                let mut results = if q.trim().is_empty() {
                    Vec::new()
                } else {
                    self.db.search_command_bar(q, &self.tabs).unwrap_or_default()
                };
                results.truncate(6);
                match src {
                    "home" => {
                        self.push_overlay_js("omnibox_results", json!({ "query": q, "results": results }));
                    }
                    "sidebar" => {
                        self.push_js(&self.sidebar_wv, "omnibox_results", json!({ "query": q, "results": results }));
                    }
                    _ => {
                        if results.is_empty() {
                            self.omni_popup_open = false;
                            if let Some((cw, _)) = self.cmd_panel.as_ref() {
                                cw.set_visible(false);
                            }
                        } else {
                            if self.cmd_panel.is_none() {
                                self.toggle_command_bar(window, true, Some(event_loop));
                            }
                            if let Some((cmd_win, cmd_wv)) = self.cmd_panel.as_ref() {
                                self.omni_popup_open = true;
                                self.cmd_visible = false;
                                let scale = window.scale_factor();
                                let pos = window.outer_position().unwrap_or_default();
                                let sb_w = if self.sidebar_collapsed { MINI_SIDEBAR_W } else { self.sidebar_width.clamp(200, 360) };
                                let win_w = (window.inner_size().width as f64 / scale) as i32;
                                let pop_w = ((win_w - sb_w - 220).clamp(280, 560) as f64 * scale) as i32;
                                let pop_h = (((results.len() as i32 * 48) + 18).clamp(72, 320) as f64 * scale) as i32;
                                let pop_x = pos.x + ((sb_w + 114) as f64 * scale) as i32;
                                let pop_y = pos.y + (TOPBAR_H as f64 * scale) as i32 + 2;
                                platform::show_window_no_activate(window_raw_handle_isize(cmd_win), pop_x, pop_y, pop_w, pop_h);
                                self.push_js(cmd_wv, "omni_mode", json!({
                                    "results": results,
                                    "theme": self.settings.theme,
                                    "custom_theme": self.active_custom_theme()
                                }));
                            }
                        }
                    }
                }
                json!({ "ok": true, "results": results })
            }
            "omnibox_nav" => {
                if self.omni_popup_open && let Some((_, cmd_wv)) = self.cmd_panel.as_ref() {
                    self.push_js(cmd_wv, "omni_nav", msg.clone());
                }
                json!({ "ok": true })
            }
            "omnibox_close" => {
                self.omni_popup_open = false;
                if let Some((cw, _)) = self.cmd_panel.as_ref() {
                    cw.set_visible(false);
                }
                json!({ "ok": true })
            }
            "autofill_vault_login" => {
                let Some(id) = msg.get("id").and_then(|v| v.as_str()) else {
                    return json!({ "ok": false });
                };
                let Some(tid) = self.active_tab_id.clone() else {
                    return json!({ "ok": false });
                };
                let tab_host = self
                    .tabs
                    .iter()
                    .find(|t| t.id == tid)
                    .map(|t| normalize_host(&t.url))
                    .unwrap_or_default();
                let meta_opt = self.db.list_vault_meta().unwrap_or_default().into_iter().find(|m| m.id == id);
                let Some(meta) = meta_opt else {
                    return json!({ "ok": false, "error": "login not found" });
                };
                let mhost = normalize_host(&meta.origin_url);
                if tab_host.is_empty() || !(tab_host == mhost || tab_host.ends_with(&format!(".{mhost}")) || mhost.ends_with(&format!(".{tab_host}"))) {
                    return json!({ "ok": false, "error": "origin mismatch" });
                }
                if let Ok(Some(pw)) = self.db.reveal_vault_password(id) {
                    let u_json = serde_json::to_string(&meta.username).unwrap_or_else(|_| "\"\"".to_string());
                    let p_json = serde_json::to_string(&pw).unwrap_or_else(|_| "\"\"".to_string());
                    let js = format!(
                        r#"(function(){{
  const setVal = (el, val) => {{
    if (!el) return;
    const proto = window.HTMLInputElement && window.HTMLInputElement.prototype;
    const setter = proto && Object.getOwnPropertyDescriptor(proto, 'value')?.set;
    if (setter) setter.call(el, val); else el.value = val;
    el.dispatchEvent(new Event('input', {{ bubbles: true }}));
    el.dispatchEvent(new Event('change', {{ bubbles: true }}));
  }};
  const p = document.querySelector('input[type="password"]');
  const u = document.querySelector('input[type="email"],input[name*="user" i],input[name*="mail" i],input[type="text"]');
  if (u) setVal(u, {u_json});
  if (p) setVal(p, {p_json});
}})();"#
                    );
                    self.eval_on_tab(&tid, &js);
                    self.pending_autofill = None;
                    self.push_js(&self.sidebar_wv, "toast", json!({ "message": "Filled login from Vela Vault" }));
                    self.broadcast_state(window);
                    return json!({ "ok": true });
                }
                json!({ "ok": false })
            }
            "confirm_save_login" => {
                if let Some((meta, pw, _)) = self.pending_save_login.take() {
                    let secret = VaultLoginSecret {
                        id: format!("vl-{}", Uuid::new_v4().simple()),
                        origin_url: meta.origin_url,
                        username: meta.username,
                        password: pw,
                        created_ms: Utc::now().timestamp_millis(),
                        source_browser: Some("Vela".to_string()),
                    };
                    let _ = self.db.save_vault_login(&secret);
                    self.push_js(&self.sidebar_wv, "toast", json!({ "message": "Saved encrypted login to Vela Vault" }));
                    self.broadcast_state(window);
                    return json!({ "ok": true });
                }
                json!({ "ok": false })
            }
            "dismiss_save_login" => {
                self.pending_save_login = None;
                self.broadcast_state(window);
                json!({ "ok": true })
            }
            "set_site_permission" => {
                let host = msg.get("host").and_then(|v| v.as_str()).unwrap_or("");
                let perm = msg.get("permission").and_then(|v| v.as_str()).unwrap_or("");
                let setting = msg.get("setting").and_then(|v| v.as_str()).unwrap_or("ask");
                if !matches!(perm, "camera" | "microphone" | "geolocation" | "notifications" | "clipboard")
                    || !matches!(setting, "allow" | "deny" | "ask")
                {
                    return json!({ "ok": false, "error": "invalid permission or setting" });
                }
                let _ = self.db.upsert_permission(host, perm, setting);
                let norm = normalize_host(host);
                if let Ok(mut cache) = self.perm_cache.lock() {
                    if setting == "ask" {
                        cache.remove(&(norm, perm.to_string()));
                    } else {
                        cache.insert((norm, perm.to_string()), setting.to_string());
                    }
                }
                self.broadcast_state(window);
                json!({ "ok": true })
            }
            "run_parity_check" => {
                let mut targets: Vec<(String, CoreEngine)> = Vec::new();
                if self.split.active {
                    if let Some(ref p) = self.split.primary_tab_id
                        && let Some(t) = self.tabs.iter().find(|x| &x.id == p)
                    {
                        targets.push((p.clone(), t.engine));
                    }
                    if let Some(ref s) = self.split.secondary_tab_id
                        && let Some(t) = self.tabs.iter().find(|x| &x.id == s)
                    {
                        targets.push((s.clone(), t.engine));
                    }
                } else if let Some(ref tid) = self.active_tab_id
                    && let Some(t) = self.tabs.iter().find(|x| &x.id == tid)
                {
                    targets.push((tid.clone(), t.engine));
                }
                self.parity_report = Some(ParityReport {
                    timestamp_ms: Utc::now().timestamp_millis(),
                    chrome: None,
                    firefox: None,
                });
                for (tid, eng) in targets {
                    let eng_s = eng.as_str();
                    let js = format!(
                        r#"(function(){{
  const imgs = Array.from(document.querySelectorAll('img'));
  const broken = imgs.filter(i => i.complete && i.naturalWidth === 0).length;
  const metrics = {{
    engine: '{eng_s}',
    tab_id: '{tid}',
    title: (document.title || '').slice(0, 120),
    url: location.href,
    viewport_w: window.innerWidth || 0,
    viewport_h: window.innerHeight || 0,
    scroll_h: (document.documentElement && document.documentElement.scrollHeight) || 0,
    dom_nodes: document.querySelectorAll('*').length,
    images_total: imgs.length,
    images_broken: broken,
    console_errors: Number(window.__velaErrCount || 0)
  }};
  if (window.ipc && typeof window.ipc.postMessage === 'function') {{
    window.ipc.postMessage(JSON.stringify(Object.assign({{ vela_internal: 'parity' }}, metrics)));
  }} else if (typeof window.__velaReportParity === 'function') {{
    window.__velaReportParity(metrics);
  }}
}})();"#
                    );
                    self.eval_on_tab(&tid, &js);
                }
                self.overlay_view = Some("parity".to_string());
                self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                self.push_overlay_js("view", json!({ "view": "parity", "snapshot": self.snapshot_json(window) }));
                self.broadcast_state(window);
                json!({ "ok": true })
            }
            "save_parity_to_note" => {
                if let Some(ref rep) = self.parity_report {
                    let fmt = |opt: &Option<ParityPaneMetrics>, name: &str| -> String {
                        if let Some(m) = opt {
                            format!("### {name}\n- URL: {}\n- Viewport: {}x{} (scroll {}px)\n- DOM Nodes: {}\n- Images: {} total, {} broken\n- Console Errors: {}\n",
                                m.url, m.viewport_w, m.viewport_h, m.scroll_h, m.dom_nodes, m.images_total, m.images_broken, m.console_errors)
                        } else {
                            format!("### {name}\n- Not sampled in this run.\n")
                        }
                    };
                    let content = format!(
                        "{}\n{}\n## Follow-Up\n- [ ] Compare broken images or layout height delta\n",
                        fmt(&rep.chrome, "Chrome Core"),
                        fmt(&rep.firefox, "Firefox Core")
                    );
                    let note = NoteEntry {
                        id: format!("note-{}", Uuid::new_v4()),
                        space_id: if self.active_space_id == PRIVATE_SPACE_ID {
                            self.prev_non_private_space_id.clone()
                        } else {
                            self.active_space_id.clone()
                        },
                        tab_id: self.active_tab_id.clone(),
                        title: "Dual-Core Parity Report".to_string(),
                        content,
                        updated_ms: Utc::now().timestamp_millis(),
                    };
                    let _ = self.db.upsert_note(&note);
                    self.push_js(&self.sidebar_wv, "toast", json!({ "message": "Saved parity report to encrypted Note" }));
                    return json!({ "ok": true });
                }
                json!({ "ok": false, "error": "no parity report yet" })
            }
            "sleep_stale_tabs" => {
                let mins = msg.get("idle_minutes").and_then(|v| v.as_i64()).unwrap_or(10).max(0);
                let cutoff = Utc::now().timestamp_millis() - mins * 60_000;
                let mut protected = HashSet::new();
                if let Some(ref id) = self.active_tab_id { protected.insert(id.clone()); }
                if self.split.active {
                    if let Some(ref id) = self.split.primary_tab_id { protected.insert(id.clone()); }
                    if let Some(ref id) = self.split.secondary_tab_id { protected.insert(id.clone()); }
                }
                let ids: Vec<String> = self
                    .tabs
                    .iter()
                    .filter(|t| {
                        !protected.contains(&t.id)
                            && t.sleep_state != TabSleepState::Hibernated
                            && !(self.settings.protect_audio_tabs && t.is_playing_audio)
                            && t.last_active_ms <= cutoff
                    })
                    .map(|t| t.id.clone())
                    .collect();
                let count = ids.len();
                for id in ids {
                    self.hibernate_tab(&id);
                }
                if !self.firefox.has_awake_tabs() {
                    self.firefox.shutdown();
                }
                let mut trim_pids = vec![std::process::id()];
                trim_pids.extend(self.chrome_pids.iter().copied());
                ProcessMemoryInspector::trim_working_set(&ProcessMemoryInspector::collect_descendants(&trim_pids));
                self.refresh_ram();
                self.push_js(&self.sidebar_wv, "toast", json!({ "message": format!("Hibernated {count} idle tab(s)") }));
                self.broadcast_state(window);
                json!({ "ok": true, "hibernated_count": count })
            }
            "open_command_bar" => { self.toggle_command_bar(window, true, Some(event_loop)); json!({ "ok": true }) }
            "close_command_bar" => { self.toggle_command_bar(window, false, None); json!({ "ok": true }) }
            "cmd_query" => {
                let q = msg.get("query").and_then(|v| v.as_str()).unwrap_or("");
                let results = self.db.search_command_bar(q, &self.tabs).unwrap_or_default();
                if let Some((_, cmd_wv)) = self.cmd_panel.as_ref() {
                    self.push_js(cmd_wv, "results", json!({ "results": results }));
                }
                json!({ "ok": true, "results": results })
            }
            "cmd_submit" => {
                self.omni_popup_open = false;
                self.toggle_command_bar(window, false, None);
                if let Some(tid) = msg.get("tab_id").and_then(|v| v.as_str()) {
                    let _ = self.activate_tab(tid, window, #[cfg(target_os = "linux")] gtk_fixed);
                    return json!({ "ok": true, "tab_id": tid });
                }
                let url = msg.get("url").and_then(|v| v.as_str()).unwrap_or("");
                let eng = msg.get("engine").and_then(|v| v.as_str()).map(CoreEngine::from_str_lossy);
                match self.create_tab(url, eng, TabGroupKind::Today, window, #[cfg(target_os = "linux")] gtk_fixed) {
                    Ok(id) => json!({ "ok": true, "tab_id": id }),
                    Err(e) => json!({ "ok": false, "error": e }),
                }
            }
            "copy_active_url" => {
                let u = msg
                    .get("url")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .or_else(|| {
                        self.active_tab_id
                            .as_ref()
                            .and_then(|id| self.tabs.iter().find(|t| &t.id == id))
                            .map(|t| t.url.clone())
                    })
                    .unwrap_or_default();
                if !u.is_empty() {
                    copy_to_clipboard(&u);
                    self.push_js(&self.sidebar_wv, "toast", json!({ "message": "Copied URL" }));
                }
                json!({ "ok": true, "url": u })
            }
            "new_tab" => {
                let url = msg.get("url").and_then(|v| v.as_str()).unwrap_or("about:blank");
                let eng = msg.get("engine").and_then(|v| v.as_str()).map(CoreEngine::from_str_lossy);
                let group = msg.get("group").and_then(|v| v.as_str()).map(TabGroupKind::from_str_lossy).unwrap_or(TabGroupKind::Today);
                match self.create_tab(url, eng, group, window, #[cfg(target_os = "linux")] gtk_fixed) {
                    Ok(id) => json!({ "ok": true, "tab_id": id }),
                    Err(e) => json!({ "ok": false, "error": e }),
                }
            }
            "activate_tab" => {
                let Some(tid) = msg.get("tab_id").and_then(|v| v.as_str()) else {
                    return json!({ "ok": false, "error": "missing tab_id" });
                };
                match self.activate_tab(tid, window, #[cfg(target_os = "linux")] gtk_fixed) {
                    Ok(()) => json!({ "ok": true }),
                    Err(e) => json!({ "ok": false, "error": e }),
                }
            }
            "duplicate_tab" => {
                if let Some(tid) = msg.get("tab_id").and_then(|v| v.as_str())
                    && let Some(t) = self.tabs.iter().find(|x| x.id == tid).cloned()
                {
                    let res = self.create_tab(&t.url, Some(t.engine), TabGroupKind::Today, window, #[cfg(target_os = "linux")] gtk_fixed);
                    return match res {
                        Ok(id) => json!({ "ok": true, "tab_id": id }),
                        Err(e) => json!({ "ok": false, "error": e }),
                    };
                }
                json!({ "ok": false })
            }
            "move_tab" => {
                if let Some(tid) = msg.get("tab_id").and_then(|v| v.as_str())
                    && let Some(idx) = self.tabs.iter().position(|t| t.id == tid)
                {
                    if let Some(g) = msg.get("group").and_then(|v| v.as_str()) {
                        self.tabs[idx].group_kind = TabGroupKind::from_str_lossy(g);
                        if self.tabs[idx].group_kind == TabGroupKind::Today {
                            self.tabs[idx].folder_id = None;
                        }
                    }
                    if let Some(fid) = msg.get("folder_id").and_then(|v| v.as_str()) {
                        self.tabs[idx].folder_id = Some(fid.to_string());
                        self.tabs[idx].group_kind = TabGroupKind::Pinned;
                    }
                    if let Some(sp) = msg.get("space_id").and_then(|v| v.as_str()) {
                        if sp != PRIVATE_SPACE_ID {
                            self.tabs[idx].space_id = sp.to_string();
                            self.tabs[idx].folder_id = None;
                        }
                    }
                    let moved_id = self.tabs[idx].id.clone();
                    let moved_sp = self.tabs[idx].space_id.clone();
                    self.persist_tab(&self.tabs[idx]);
                    if self.active_tab_id.as_deref() == Some(moved_id.as_str()) && moved_sp != self.active_space_id {
                        let next_id = self.tabs.iter().find(|t| t.space_id == self.active_space_id && t.id != moved_id).map(|t| t.id.clone());
                        if let Some(nid) = next_id {
                            let _ = self.activate_tab(&nid, window, #[cfg(target_os = "linux")] gtk_fixed);
                        } else {
                            self.active_tab_id = None;
                            self.overlay_view = Some("home".to_string());
                            self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                        }
                    }
                    self.broadcast_state(window);
                }
                json!({ "ok": true })
            }
            "close_other_tabs" => {
                let keep_id = msg
                    .get("tab_id")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .or_else(|| self.active_tab_id.clone());
                if let Some(keep) = keep_id {
                    let targets: Vec<String> = self
                        .tabs
                        .iter()
                        .filter(|t| {
                            t.space_id == self.active_space_id
                                && t.group_kind == TabGroupKind::Today
                                && t.id != keep
                        })
                        .map(|t| t.id.clone())
                        .collect();
                    let count = targets.len();
                    for tid in targets {
                        self.close_tab_by_id(&tid, window, #[cfg(target_os = "linux")] gtk_fixed);
                    }
                    self.push_js(
                        &self.sidebar_wv,
                        "toast",
                        json!({
                            "message": format!("Closed {count} other tab{}", if count == 1 { "" } else { "s" }),
                            "undo_action": if count > 0 { "reopen_closed_tab" } else { "" }
                        }),
                    );
                    self.broadcast_state(window);
                    return json!({ "ok": true, "closed": count });
                }
                json!({ "ok": false })
            }
            "update_space" => {
                if let Some(sid) = msg.get("space_id").and_then(|v| v.as_str()) {
                    let name = msg.get("name").and_then(|v| v.as_str());
                    let icon = msg.get("icon").and_then(|v| v.as_str());
                    let eng = msg.get("default_engine").and_then(|v| v.as_str()).map(CoreEngine::from_str_lossy);
                    let _ = self.db.update_space(sid, name, icon, eng);
                    self.spaces = self.db.list_spaces().unwrap_or_default();
                    self.broadcast_state(window);
                    return json!({ "ok": true });
                }
                json!({ "ok": false })
            }
            "delete_bookmark" => {
                if let Some(id) = msg.get("id").and_then(|v| v.as_str()) {
                    let _ = self.db.delete_bookmark(id);
                    let bms = self.db.list_bookmarks("", 200).unwrap_or_default();
                    self.push_overlay_js("bookmarks_data", json!({ "items": bms }));
                    self.broadcast_state(window);
                    return json!({ "ok": true });
                }
                json!({ "ok": false })
            }
            "swap_split" => {
                if self.split.active {
                    std::mem::swap(&mut self.split.primary_tab_id, &mut self.split.secondary_tab_id);
                    self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                    self.sync_link_to_right_flags();
                    self.broadcast_state(window);
                    return json!({ "ok": true, "split": self.split });
                }
                json!({ "ok": false, "error": "split not active" })
            }
            "toggle_link_to_right" => {
                self.split.link_to_right = msg
                    .get("enabled")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(!self.split.link_to_right);
                self.sync_link_to_right_flags();
                self.push_js(
                    &self.sidebar_wv,
                    "toast",
                    json!({ "message": if self.split.link_to_right { "Links open in right pane" } else { "Links open normally" } }),
                );
                self.broadcast_state(window);
                json!({ "ok": true, "link_to_right": self.split.link_to_right })
            }
            "toggle_focus_mode" => {
                let next = msg
                    .get("active")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(!self.focus_mode);
                self.focus_mode = next;
                self.fullscreen_flag.store(self.is_fullscreen || self.html_fullscreen || self.focus_mode, Ordering::Relaxed);
                self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                self.push_js(
                    &self.sidebar_wv,
                    "toast",
                    json!({ "message": if next { "Focus Curtain active (Esc or Ctrl+Shift+F to exit)" } else { "Focus Curtain off" } }),
                );
                self.broadcast_state(window);
                json!({ "ok": true, "focus_mode": self.focus_mode })
            }
            "trigger_auto_heal" => {
                if let Some(tid) = msg.get("tab_id").and_then(|v| v.as_str()).map(str::to_string).or_else(|| self.active_tab_id.clone())
                    && let Some(t) = self.tabs.iter().find(|x| x.id == tid)
                {
                    let host = normalize_host(&t.url);
                    let target = t.engine.toggle();
                    self.pending_auto_heal = Some(PendingAutoHeal {
                        tab_id: tid,
                        host: if host.is_empty() { t.url.clone() } else { host },
                        current_engine: t.engine,
                        target_engine: target,
                        errors: msg.get("errors").and_then(|v| v.as_u64()).unwrap_or(3) as u32,
                    });
                    self.broadcast_state(window);
                    return json!({ "ok": true, "pending_auto_heal": self.pending_auto_heal });
                }
                json!({ "ok": false })
            }
            "heal_tab_core" => {
                let remember = msg.get("remember").and_then(|v| v.as_bool()).unwrap_or(false);
                let pending = self.pending_auto_heal.take();
                let target_tid = msg
                    .get("tab_id")
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
                    .or_else(|| pending.as_ref().map(|p| p.tab_id.clone()))
                    .or_else(|| self.active_tab_id.clone());
                if let Some(tid) = target_tid
                    && let Some(t) = self.tabs.iter().find(|x| x.id == tid).cloned()
                {
                    let host = normalize_host(&t.url);
                    let next_eng = t.engine.toggle();
                    if remember && !host.is_empty() {
                        let rule = DomainRouteRule {
                            id: format!("rt-{}", Uuid::new_v4().simple()),
                            pattern: host.clone(),
                            engine: next_eng,
                            space_id: None,
                            enabled: true,
                        };
                        let _ = self.db.upsert_domain_route(&rule);
                        self.domain_routes = self.db.list_domain_routes().unwrap_or_default();
                    }
                    let _ = self.handle_action(
                        "switch_engine",
                        &json!({ "tab_id": tid, "carry_cookies": true }),
                        window,
                        event_loop,
                        #[cfg(target_os = "linux")] gtk_fixed,
                    );
                    self.push_js(
                        &self.sidebar_wv,
                        "toast",
                        json!({ "message": format!("Switched to {} Core{}", if next_eng == CoreEngine::Firefox { "Firefox" } else { "Chrome" }, if remember { " (rule saved)" } else { "" }) }),
                    );
                    self.broadcast_state(window);
                    return json!({ "ok": true, "engine": next_eng.as_str() });
                }
                self.broadcast_state(window);
                json!({ "ok": false })
            }
            "dismiss_auto_heal" => {
                self.pending_auto_heal = None;
                self.broadcast_state(window);
                json!({ "ok": true })
            }
            "clear_site_data" => {
                let raw_host = msg.get("host").and_then(|v| v.as_str()).unwrap_or("");
                let host = normalize_host(raw_host);
                if host.is_empty() {
                    return json!({ "ok": false, "error": "host required" });
                }
                let removed = self.db.clear_site_data_for_host(&host).unwrap_or(0);
                self.site_prefs = self.db.list_site_prefs().unwrap_or_default();
                for t in &self.tabs {
                    if normalize_host(&t.url) == host {
                        self.eval_on_tab(&t.id, "try { localStorage.clear(); sessionStorage.clear(); } catch {}");
                    }
                }
                self.push_js(&self.sidebar_wv, "toast", json!({ "message": format!("Cleared site data for {host}") }));
                self.broadcast_state(window);
                json!({ "ok": true, "host": host, "removed": removed })
            }
            "export_workspace_pack" => {
                let space_id = msg
                    .get("space_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&self.active_space_id);
                let raw_path = msg.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
                let sp_slug = self
                    .spaces
                    .iter()
                    .find(|s| s.id == space_id)
                    .map(|s| s.name.to_ascii_lowercase().replace(' ', "-"))
                    .unwrap_or_else(|| "workspace".to_string());
                let dest = if raw_path.is_empty() {
                    dirs::download_dir()
                        .unwrap_or_else(|| self.data_dir.clone())
                        .join(format!("vela-{sp_slug}.vela-pack"))
                } else {
                    PathBuf::from(raw_path)
                };
                match self.db.export_workspace_pack(space_id, &dest, self.active_custom_theme()) {
                    Ok(summary) => {
                        let msg_txt = format!("Exported '{}' ({} tabs, {} boosts) to {}", summary.space_name, summary.tabs, summary.boosts, summary.path);
                        self.push_overlay_js("pack_result", json!({ "ok": true, "message": msg_txt }));
                        self.push_js(&self.sidebar_wv, "toast", json!({ "message": format!("Exported .vela-pack: {}", summary.space_name) }));
                        return json!({ "ok": true, "summary": summary });
                    }
                    Err(e) => {
                        self.push_overlay_js("pack_result", json!({ "ok": false, "error": e.to_string() }));
                        return json!({ "ok": false, "error": e.to_string() });
                    }
                }
            }
            "import_workspace_pack" => {
                let raw_path = msg.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
                if raw_path.is_empty() {
                    let err = "Enter a .vela-pack file path to import".to_string();
                    self.push_overlay_js("pack_result", json!({ "ok": false, "error": err }));
                    return json!({ "ok": false, "error": err });
                }
                match self.db.import_workspace_pack(Path::new(raw_path)) {
                    Ok(summary) => {
                        self.spaces = self.db.list_spaces().unwrap_or_default();
                        self.folders = self.db.list_folders().unwrap_or_default();
                        self.tabs = self.db.list_tabs().unwrap_or_default();
                        self.site_prefs = self.db.list_site_prefs().unwrap_or_default();
                        self.custom_themes = self.db.list_custom_themes().unwrap_or_default();
                        let msg_txt = format!("Imported Space '{}' ({} tabs at 0 MB standby, {} boosts)", summary.space_name, summary.tabs, summary.boosts);
                        self.push_overlay_js("pack_result", json!({ "ok": true, "message": msg_txt }));
                        self.push_js(&self.sidebar_wv, "toast", json!({ "message": format!("Imported Space '{}'", summary.space_name) }));
                        self.broadcast_state(window);
                        return json!({ "ok": true, "summary": summary });
                    }
                    Err(e) => {
                        self.push_overlay_js("pack_result", json!({ "ok": false, "error": e.to_string() }));
                        return json!({ "ok": false, "error": e.to_string() });
                    }
                }
            }
            "capture_page" => {
                let attach_to_note = msg.get("attach_to_note").and_then(|v| v.as_bool()).unwrap_or(false);
                let Some(tid) = self.active_tab_id.clone() else {
                    return json!({ "ok": false, "error": "No active tab" });
                };
                let Some(tab) = self.tabs.iter().find(|t| t.id == tid).cloned() else {
                    return json!({ "ok": false, "error": "Active tab not found" });
                };
                let host_raw = normalize_host(&tab.url);
                let safe_host: String = if host_raw.is_empty() {
                    "page".to_string()
                } else {
                    host_raw.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '.' { c } else { '_' }).collect()
                };
                let ts = Utc::now().format("%Y%m%d-%H%M%S");
                let dl_dir = dirs::download_dir().unwrap_or_else(|| self.data_dir.join("downloads"));
                let dest = dl_dir.join(format!("Vela-Capture-{safe_host}-{ts}.png"));
                let proxy = self.proxy.clone();
                let title = tab.title.clone();
                let url = tab.url.clone();
                if tab.engine == CoreEngine::Chrome {
                    if let Some(wv) = self.chrome_tabs.get(&tid) {
                        platform::webview_capture_png(wv, dest, move |res| match res {
                            Ok(p) => {
                                let _ = proxy.send_event(UserEvent::PageCaptured {
                                    path: p.to_string_lossy().to_string(),
                                    title,
                                    url,
                                    attach_to_note,
                                    ok: true,
                                    error: None,
                                });
                            }
                            Err(e) => {
                                let _ = proxy.send_event(UserEvent::PageCaptured {
                                    path: String::new(),
                                    title,
                                    url,
                                    attach_to_note,
                                    ok: false,
                                    error: Some(e),
                                });
                            }
                        });
                        return json!({ "ok": true, "pending": true });
                    }
                    return json!({ "ok": false, "error": "Chrome tab not loaded" });
                } else {
                    match self.firefox.capture_screenshot(&tid, dest) {
                        Ok(p) => {
                            let _ = proxy.send_event(UserEvent::PageCaptured {
                                path: p.to_string_lossy().to_string(),
                                title,
                                url,
                                attach_to_note,
                                ok: true,
                                error: None,
                            });
                            return json!({ "ok": true, "path": p.to_string_lossy().to_string() });
                        }
                        Err(e) => {
                            let _ = proxy.send_event(UserEvent::PageCaptured {
                                path: String::new(),
                                title,
                                url,
                                attach_to_note,
                                ok: false,
                                error: Some(e.clone()),
                            });
                            return json!({ "ok": false, "error": e });
                        }
                    }
                }
            }
            "split_search" => {
                let raw_q = msg.get("query").and_then(|v| v.as_str()).unwrap_or("").trim();
                if raw_q.is_empty() {
                    return json!({ "ok": false, "error": "query required" });
                }
                let engines = self.db.list_search_engines().unwrap_or_default();
                let default_se = engines.iter().find(|e| e.is_default).or_else(|| engines.first());
                let second_kw = msg.get("secondary_engine").and_then(|v| v.as_str());
                let second_se = second_kw
                    .and_then(|kw| engines.iter().find(|e| e.keyword.eq_ignore_ascii_case(kw)))
                    .or_else(|| engines.iter().find(|e| Some(e.id.as_str()) != default_se.map(|d| d.id.as_str())))
                    .or(default_se);
                let enc: String = raw_q.bytes().flat_map(|b| match b {
                    b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => vec![b as char],
                    b' ' => vec!['+'],
                    _ => format!("%{b:02X}").chars().collect(),
                }).collect();
                let left_url = if raw_q.starts_with('@') {
                    let (kw, rest) = raw_q.split_once(' ').unwrap_or((raw_q, ""));
                    let enc_rest: String = rest.trim().bytes().flat_map(|b| match b {
                        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => vec![b as char],
                        b' ' => vec!['+'],
                        _ => format!("%{b:02X}").chars().collect(),
                    }).collect();
                    engines
                        .iter()
                        .find(|e| e.keyword.eq_ignore_ascii_case(kw))
                        .or(default_se)
                        .map(|e| e.url_template.replace("{q}", &enc_rest))
                        .unwrap_or_else(|| format!("https://duckduckgo.com/?q={enc}"))
                } else {
                    default_se
                        .map(|e| e.url_template.replace("{q}", &enc))
                        .unwrap_or_else(|| format!("https://duckduckgo.com/?q={enc}"))
                };
                let clean_q = if raw_q.starts_with('@') {
                    raw_q.split_once(' ').map(|(_, rest)| rest.trim()).unwrap_or(raw_q)
                } else {
                    raw_q
                };
                let enc2: String = clean_q.bytes().flat_map(|b| match b {
                    b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => vec![b as char],
                    b' ' => vec!['+'],
                    _ => format!("%{b:02X}").chars().collect(),
                }).collect();
                let right_url = if raw_q.starts_with('@') {
                    default_se
                        .map(|e| e.url_template.replace("{q}", &enc2))
                        .unwrap_or_else(|| format!("https://www.google.com/search?q={enc2}"))
                } else {
                    second_se
                        .map(|e| e.url_template.replace("{q}", &enc2))
                        .unwrap_or_else(|| format!("https://en.wikipedia.org/wiki/Special:Search?search={enc2}"))
                };
                let left_eng = self.settings.default_engine;
                let right_eng = if msg.get("dual_core").and_then(|v| v.as_bool()).unwrap_or(false) && self.firefox_available {
                    left_eng.toggle()
                } else {
                    left_eng
                };
                let left_id = self.create_tab(&left_url, Some(left_eng), TabGroupKind::Today, window, #[cfg(target_os = "linux")] gtk_fixed);
                let right_id = self.create_tab(&right_url, Some(right_eng), TabGroupKind::Today, window, #[cfg(target_os = "linux")] gtk_fixed);
                if let (Ok(p), Ok(s)) = (left_id, right_id) {
                    self.split.active = true;
                    self.split.primary_tab_id = Some(p.clone());
                    self.split.secondary_tab_id = Some(s.clone());
                    self.active_tab_id = Some(p.clone());
                    self.overlay_view = None;
                    self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                    self.broadcast_state(window);
                    return json!({ "ok": true, "primary_tab_id": p, "secondary_tab_id": s, "left_url": left_url, "right_url": right_url });
                }
                json!({ "ok": false, "error": "Failed creating split search tabs" })
            }
            "save_snapshot" => {
                if self.active_space_id == PRIVATE_SPACE_ID {
                    return json!({ "ok": false, "error": "Snapshots are disabled in Private Space" });
                }
                let space_name = self
                    .spaces
                    .iter()
                    .find(|s| s.id == self.active_space_id)
                    .map(|s| s.name.clone())
                    .unwrap_or_else(|| "Workspace".to_string());
                let raw_name = msg.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
                let name = if raw_name.is_empty() {
                    format!("{space_name} {}", Utc::now().format("%H:%M"))
                } else {
                    raw_name.to_string()
                };
                let tabs: Vec<SnapshotTab> = self
                    .tabs
                    .iter()
                    .filter(|t| t.space_id == self.active_space_id && t.url != "about:blank")
                    .map(|t| SnapshotTab {
                        title: t.title.clone(),
                        url: t.url.clone(),
                        engine: t.engine,
                        group_kind: t.group_kind,
                    })
                    .collect();
                if tabs.is_empty() {
                    return json!({ "ok": false, "error": "No tabs to snapshot in this Space" });
                }
                let snap = SessionSnapshot {
                    id: format!("snap-{}", Uuid::new_v4().simple()),
                    name: name.clone(),
                    space_id: self.active_space_id.clone(),
                    created_ms: Utc::now().timestamp_millis(),
                    tabs,
                };
                let _ = self.db.save_snapshot(&snap);
                self.push_js(&self.sidebar_wv, "toast", json!({ "message": format!("Saved snapshot '{name}'") }));
                self.broadcast_state(window);
                json!({ "ok": true, "snapshot": snap })
            }
            "restore_snapshot" => {
                let Some(id) = msg.get("id").and_then(|v| v.as_str()) else {
                    return json!({ "ok": false, "error": "missing snapshot id" });
                };
                let Some(snap) = self.db.list_snapshots().unwrap_or_default().into_iter().find(|s| s.id == id) else {
                    return json!({ "ok": false, "error": "snapshot not found" });
                };
                let mut first_id = None;
                let now = Utc::now().timestamp_millis();
                for (idx, st) in snap.tabs.iter().enumerate() {
                    let tab_id = format!("tab-{}", Uuid::new_v4().simple());
                    let t = Tab {
                        id: tab_id.clone(),
                        space_id: self.active_space_id.clone(),
                        folder_id: None,
                        group_kind: st.group_kind,
                        title: st.title.clone(),
                        url: st.url.clone(),
                        favicon_url: None,
                        engine: st.engine,
                        sleep_state: TabSleepState::Hibernated,
                        is_playing_audio: false,
                        is_pinned_audio: false,
                        scroll_y: 0.0,
                        last_active_ms: now,
                        sort_order: (self.tabs.len() + idx) as i64,
                    };
                    self.persist_tab(&t);
                    self.tabs.push(t);
                    if first_id.is_none() {
                        first_id = Some(tab_id);
                    }
                }
                if let Some(fid) = first_id {
                    let _ = self.activate_tab(&fid, window, #[cfg(target_os = "linux")] gtk_fixed);
                }
                self.overlay_view = None;
                self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                self.push_js(&self.sidebar_wv, "toast", json!({ "message": format!("Restored {} tabs (0 MB standby)", snap.tabs.len()) }));
                self.broadcast_state(window);
                json!({ "ok": true, "restored": snap.tabs.len() })
            }
            "delete_snapshot" => {
                if let Some(id) = msg.get("id").and_then(|v| v.as_str()) {
                    let _ = self.db.delete_snapshot(id);
                    self.broadcast_state(window);
                    return json!({ "ok": true });
                }
                json!({ "ok": false })
            }
            "focus_url_bar" => {
                if self.settings.url_bar_location == "sidebar" && !self.sidebar_collapsed {
                    let _ = self.sidebar_wv.focus();
                    self.push_js(&self.sidebar_wv, "focus_url", json!({}));
                } else {
                    let _ = self.topbar_wv.focus();
                    self.push_js(&self.topbar_wv, "focus_url", json!({}));
                }
                json!({ "ok": true })
            }
            "new_tab_focus" => {
                match self.create_tab("about:blank", None, TabGroupKind::Today, window, #[cfg(target_os = "linux")] gtk_fixed) {
                    Ok(id) => {
                        if self.settings.url_bar_location == "sidebar" && !self.sidebar_collapsed {
                            let _ = self.sidebar_wv.focus();
                            self.push_js(&self.sidebar_wv, "focus_url", json!({}));
                        } else {
                            let _ = self.topbar_wv.focus();
                            self.push_js(&self.topbar_wv, "focus_url", json!({}));
                        }
                        json!({ "ok": true, "tab_id": id })
                    }
                    Err(e) => json!({ "ok": false, "error": e }),
                }
            }
            "close_active_tab" => {
                if let Some(tid) = self.active_tab_id.clone() {
                    self.close_tab_by_id(&tid, window, #[cfg(target_os = "linux")] gtk_fixed);
                }
                json!({ "ok": true })
            }
            "navigate" => {
                let url_in = msg.get("url").and_then(|v| v.as_str()).unwrap_or("").trim();
                if url_in.is_empty() {
                    return json!({ "ok": false, "error": "empty url" });
                }
                let engines = self.db.list_search_engines().unwrap_or_default();
                let resolved = vela_core::db::resolve_omnibox_input(url_in, &engines);
                if self.is_focus_blocked(&resolved) {
                    let h = normalize_host(&resolved);
                    self.push_js(
                        &self.sidebar_wv,
                        "toast",
                        json!({ "message": format!("Blocked by Focus Mode: {h} (Ctrl+Shift+F to exit)") }),
                    );
                    return json!({ "ok": false, "blocked_by_focus": true, "host": h });
                }
                let tid = msg
                    .get("tab_id")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .or_else(|| self.active_tab_id.clone());
                let Some(tid) = tid else {
                    return match self.create_tab(&resolved, None, TabGroupKind::Today, window, #[cfg(target_os = "linux")] gtk_fixed) {
                        Ok(id) => json!({ "ok": true, "tab_id": id, "url": resolved }),
                        Err(e) => json!({ "ok": false, "error": e }),
                    };
                };
                if self.overlay_view.take().is_some() {
                    self.overlay_wv = None;
                }
                self.mark_onboarding_completed();
                self.active_tab_id = Some(tid.clone());
                if let Some(idx) = self.tabs.iter().position(|t| t.id == tid) {
                    self.tabs[idx].url = resolved.clone();
                    self.tabs[idx].sleep_state = TabSleepState::Active;
                    self.tabs[idx].last_active_ms = Utc::now().timestamp_millis();
                    let cur_eng = self.tabs[idx].engine;
                    if self.tabs[idx].space_id != PRIVATE_SPACE_ID {
                        let _ = self.db.upsert_tab(&self.tabs[idx]);
                    }
                    if let Some(rule) = match_domain_route(&resolved, &self.domain_routes).cloned()
                        && rule.engine != cur_eng
                    {
                        if let Some(ref sp_id) = rule.space_id
                            && self.spaces.iter().any(|s| &s.id == sp_id)
                        {
                            self.tabs[idx].space_id = sp_id.clone();
                            self.active_space_id = sp_id.clone();
                        }
                        if let Err(e) = self.switch_tab_engine(&tid, rule.engine, true, window, #[cfg(target_os = "linux")] gtk_fixed) {
                            return json!({ "ok": false, "error": e });
                        }
                        let label = if rule.engine == CoreEngine::Firefox { "Firefox Core" } else { "Chrome Core" };
                        self.push_js(&self.sidebar_wv, "toast", json!({ "message": format!("Routed to {label} ({})", rule.pattern) }));
                        return json!({ "ok": true, "url": resolved, "routed_engine": rule.engine.as_str() });
                    }
                    let eng = cur_eng;
                    if eng == CoreEngine::Chrome {
                        if let Some(wv) = self.chrome_tabs.get(&tid) {
                            platform::webview_resume(wv);
                            platform::webview_set_low_memory(wv, false);
                            let _ = wv.load_url(&resolved);
                        } else if let Err(e) = self.ensure_tab_loaded(&tid, window, #[cfg(target_os = "linux")] gtk_fixed) {
                            return json!({ "ok": false, "error": e });
                        }
                    } else {
                        let sp_id = self.tabs[idx].space_id.clone();
                        let dock_ctx = Some(self.firefox_dock_ctx(window));
                        if let Err(e) = self.firefox.open_or_navigate(&tid, &resolved, &sp_id, dock_ctx) {
                            return json!({ "ok": false, "error": e });
                        }
                        let prefs = self.site_prefs_for_host(&normalize_host(&resolved));
                        self.apply_live_site_prefs(&tid, &prefs);
                        self.firefox.activate_tab(&tid);
                        self.schedule_firefox_dock_retries();
                    }
                    if self.tabs[idx].space_id != PRIVATE_SPACE_ID {
                        let _ = self.db.record_visit(&resolved, &self.tabs[idx].title, None, None);
                    }
                }
                self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                        self.refresh_ram();
                self.broadcast_state(window);
                json!({ "ok": true, "url": resolved })
            }
            "nav_back" => {
                if self.overlay_view.take().is_some() {
                    self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                }
                if let Some(tid) = self.active_tab_id.clone() && let Some(t) = self.tabs.iter().find(|x| x.id == tid) {
                    if t.engine == CoreEngine::Chrome { if let Some(wv) = self.chrome_tabs.get(&tid) { let _ = wv.go_back(); } }
                    else { self.firefox.go_back(&tid); }
                }
                self.broadcast_state(window);
                json!({ "ok": true })
            }
            "nav_forward" => {
                if self.overlay_view.take().is_some() {
                    self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                }
                if let Some(tid) = self.active_tab_id.clone() && let Some(t) = self.tabs.iter().find(|x| x.id == tid) {
                    if t.engine == CoreEngine::Chrome { if let Some(wv) = self.chrome_tabs.get(&tid) { let _ = wv.go_forward(); } }
                    else { self.firefox.go_forward(&tid); }
                }
                self.broadcast_state(window);
                json!({ "ok": true })
            }
            "nav_reload" => {
                let had_overlay = self.overlay_view.take().is_some();
                if let Some(tid) = self.active_tab_id.clone() && let Some(t) = self.tabs.iter().find(|x| x.id == tid) {
                    if t.engine == CoreEngine::Chrome {
                        if let Some(wv) = self.chrome_tabs.get(&tid) { let _ = wv.reload(); }
                        else { let _ = self.ensure_tab_loaded(&tid, window, #[cfg(target_os = "linux")] gtk_fixed); }
                    } else {
                        self.firefox.reload(&tid);
                    }
                }
                if had_overlay {
                    self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                }
                self.broadcast_state(window);
                json!({ "ok": true })
            }
            "switch_engine" => {
                let tid = msg
                    .get("tab_id")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .or_else(|| self.active_tab_id.clone());
                let Some(tid) = tid else { return json!({ "ok": false, "error": "no active tab" }); };
                let target = if let Some(s) = msg.get("engine").and_then(|v| v.as_str()) {
                    CoreEngine::from_str_lossy(s)
                } else {
                    self.tabs.iter().find(|t| t.id == tid).map(|t| t.engine.toggle()).unwrap_or(CoreEngine::Chrome)
                };
                let carry = msg.get("carry_cookies").and_then(|v| v.as_bool()).unwrap_or(true);
                match self.switch_tab_engine(&tid, target, carry, window, #[cfg(target_os = "linux")] gtk_fixed) {
                    Ok(()) => json!({ "ok": true, "engine": target.as_str() }),
                    Err(e) => {
                        self.push_js(&self.sidebar_wv, "toast", json!({ "message": e, "kind": "error" }));
                        json!({ "ok": false, "error": e })
                    }
                }
            }
            "toggle_split" => {
                if self.split.active {
                    self.split.active = false;
                    self.split.secondary_tab_id = None;
                } else {
                    let primary = self.active_tab_id.clone();
                    let secondary = msg
                        .get("secondary_tab_id")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string())
                        .or_else(|| self.tabs.iter().find(|t| Some(&t.id) != primary.as_ref()).map(|t| t.id.clone()));
                    if let (Some(p), Some(s)) = (primary, secondary) {
                        let _ = self.ensure_tab_loaded(&p, window, #[cfg(target_os = "linux")] gtk_fixed);
                        let _ = self.ensure_tab_loaded(&s, window, #[cfg(target_os = "linux")] gtk_fixed);
                        self.split.active = true;
                        self.split.primary_tab_id = Some(p);
                        self.split.secondary_tab_id = Some(s);
                    }
                }
                self.overlay_view = None;
                self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                        self.refresh_ram();
                self.broadcast_state(window);
                json!({ "ok": true, "split": self.split })
            }
            "open_peek" => {
                let url = msg.get("url").and_then(|v| v.as_str()).unwrap_or("https://developer.mozilla.org/");
                let eng = msg.get("engine").and_then(|v| v.as_str()).map(CoreEngine::from_str_lossy).unwrap_or(CoreEngine::Chrome);
                self.peek_win = None;
                match self.open_float_window(true, url, eng, event_loop, window) {
                    Ok(()) => json!({ "ok": true }),
                    Err(e) => json!({ "ok": false, "error": e }),
                }
            }
            "close_peek" => {
                self.peek_win = None;
                self.broadcast_state(window);
                json!({ "ok": true })
            }
            "peek_keep_in_space" => {
                if let Some(pk) = self.peek_win.take() {
                    let res = self.create_tab(&pk.url, Some(pk.engine), TabGroupKind::Today, window, #[cfg(target_os = "linux")] gtk_fixed);
                    return match res {
                        Ok(id) => json!({ "ok": true, "tab_id": id }),
                        Err(e) => json!({ "ok": false, "error": e }),
                    };
                }
                json!({ "ok": false })
            }
            "peek_to_split" => {
                if let Some(pk) = self.peek_win.take() {
                    let parent_id = self.active_tab_id.clone();
                    if let Ok(new_id) = self.create_tab(&pk.url, Some(pk.engine), TabGroupKind::Today, window, #[cfg(target_os = "linux")] gtk_fixed) {
                        if let Some(pid) = parent_id {
                            self.split.active = true;
                            self.split.primary_tab_id = Some(pid);
                            self.split.secondary_tab_id = Some(new_id.clone());
                            self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                            self.broadcast_state(window);
                        }
                        return json!({ "ok": true, "tab_id": new_id, "split": self.split });
                    }
                }
                json!({ "ok": false })
            }
            "open_mini_window" => {
                let url = msg.get("url").and_then(|v| v.as_str()).unwrap_or("https://developer.mozilla.org/");
                let eng = msg.get("engine").and_then(|v| v.as_str()).map(CoreEngine::from_str_lossy).unwrap_or(CoreEngine::Chrome);
                self.mini_win = None;
                match self.open_float_window(false, url, eng, event_loop, window) {
                    Ok(()) => json!({ "ok": true }),
                    Err(e) => json!({ "ok": false, "error": e }),
                }
            }
            "mini_navigate" => {
                if let Some(ref mut mn) = self.mini_win
                    && let Some(u) = msg.get("url").and_then(|v| v.as_str())
                {
                    let engines = self.db.list_search_engines().unwrap_or_default();
                    let resolved = vela_core::db::resolve_omnibox_input(u, &engines);
                    mn.url = resolved.clone();
                    let _ = mn.content_wv.load_url(&resolved);
                }
                self.broadcast_state(window);
                json!({ "ok": true })
            }
            "mini_to_space" => {
                if let Some(mn) = self.mini_win.take() {
                    let res = self.create_tab(&mn.url, Some(mn.engine), TabGroupKind::Today, window, #[cfg(target_os = "linux")] gtk_fixed);
                    return match res {
                        Ok(id) => json!({ "ok": true, "tab_id": id }),
                        Err(e) => json!({ "ok": false, "error": e }),
                    };
                }
                json!({ "ok": false })
            }
            "close_mini_window" => {
                self.mini_win = None;
                self.broadcast_state(window);
                json!({ "ok": true })
            }
            "toggle_notes" => {
                self.notes_open = !self.notes_open;
                if self.notes_open && self.notes_wv.is_none() {
                    let proxy_n = self.proxy.clone();
                    let nb = WebViewBuilder::new_with_web_context(&mut self.web_context)
                        .with_custom_protocol("vela".into(), make_protocol_handler())
                        .with_url("vela://localhost/notes.html")
                        .with_ipc_handler(move |req| {
                            let _ = proxy_n.send_event(UserEvent::Ipc {
                                source: "notes".into(),
                                raw: req.body().clone(),
                            });
                        });
                    if let Ok(wv) = build_styled_webview(
                        nb,
                        window,
                        #[cfg(target_os = "linux")]
                        gtk_fixed,
                        Rect {
                            position: LogicalPosition::new(900, TOPBAR_H).into(),
                            size: LogicalSize::new(NOTES_W, 600).into(),
                        },
                    ) {
                        self.notes_wv = Some(wv);
                    }
                }
                if self.notes_open {
                    self.overlay_view = None;
                    if let Some(ref nw) = self.notes_wv {
                        let items = self.db.list_notes(&self.active_space_id).unwrap_or_default();
                        self.push_js(nw, "notes_data", json!({ "items": items }));
                    }
                }
                self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                self.broadcast_state(window);
                json!({ "ok": true, "notes_open": self.notes_open })
            }
            "get_notes" => {
                let items = self.db.list_notes(&self.active_space_id).unwrap_or_default();
                if let Some(ref nw) = self.notes_wv {
                    self.push_js(nw, "notes_data", json!({ "items": items }));
                }
                json!({ "ok": true, "items": items })
            }
            "save_note" => {
                let note = NoteEntry {
                    id: msg.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(|| format!("note-{}", Uuid::new_v4())),
                    space_id: msg.get("space_id").and_then(|v| v.as_str()).unwrap_or(&self.active_space_id).to_string(),
                    tab_id: msg.get("tab_id").and_then(|v| v.as_str()).map(|s| s.to_string()),
                    title: msg.get("title").and_then(|v| v.as_str()).unwrap_or("Untitled").to_string(),
                    content: msg.get("content").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    updated_ms: Utc::now().timestamp_millis(),
                };
                let ok = self.db.upsert_note(&note).is_ok();
                json!({ "ok": ok, "id": note.id })
            }
            "delete_note" => {
                if let Some(id) = msg.get("id").and_then(|v| v.as_str()) {
                    let _ = self.db.delete_note(id);
                }
                json!({ "ok": true })
            }
            "set_theme" => {
                if let Some(t) = msg.get("theme").and_then(|v| v.as_str()) {
                    self.settings.theme = t.to_string();
                    let _ = self.db.save_settings(&self.settings);
                    self.apply_theme_to_window(window);
                    self.broadcast_state(window);
                }
                json!({ "ok": true, "theme": self.settings.theme })
            }
            "toggle_theme" => {
                self.settings.theme = match self.settings.theme.as_str() {
                    "dust-slant" => "warm-paper".to_string(),
                    "warm-paper" | "light" => "night-sky".to_string(),
                    _ => "dust-slant".to_string(),
                };
                let _ = self.db.save_settings(&self.settings);
                self.apply_theme_to_window(window);
                self.broadcast_state(window);
                json!({ "ok": true, "theme": self.settings.theme })
            }
            "save_custom_theme" => {
                let id = msg.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(|| format!("t-{}", Uuid::new_v4().simple()));
                let ct = CustomTheme {
                    id: id.clone(),
                    name: msg.get("name").and_then(|v| v.as_str()).unwrap_or("Custom").to_string(),
                    canvas: msg.get("canvas").and_then(|v| v.as_str()).unwrap_or("#101218").to_string(),
                    panel: msg.get("panel").and_then(|v| v.as_str()).unwrap_or("#1a1d26").to_string(),
                    poster: msg.get("poster").and_then(|v| v.as_str()).unwrap_or("#ff5a1f").to_string(),
                    primary: msg.get("primary").and_then(|v| v.as_str()).unwrap_or("#ff5a1f").to_string(),
                    accent: msg.get("accent").and_then(|v| v.as_str()).unwrap_or("#ff2e93").to_string(),
                    text: msg.get("text").and_then(|v| v.as_str()).unwrap_or("#f6f1e7").to_string(),
                    secondary: msg.get("secondary").and_then(|v| v.as_str()).unwrap_or("#9b9890").to_string(),
                    is_dark: msg.get("is_dark").and_then(|v| v.as_bool()).unwrap_or(true),
                };
                let _ = self.db.upsert_custom_theme(&ct);
                self.custom_themes = self.db.list_custom_themes().unwrap_or_default();
                self.settings.theme = format!("custom:{id}");
                let _ = self.db.save_settings(&self.settings);
                self.apply_theme_to_window(window);
                self.broadcast_state(window);
                json!({ "ok": true, "theme": self.settings.theme })
            }
            "delete_custom_theme" => {
                if let Some(id) = msg.get("id").and_then(|v| v.as_str()) {
                    let _ = self.db.delete_custom_theme(id);
                    self.custom_themes = self.db.list_custom_themes().unwrap_or_default();
                    if self.settings.theme == format!("custom:{id}") {
                        self.settings.theme = "dust-slant".to_string();
                        let _ = self.db.save_settings(&self.settings);
                        self.apply_theme_to_window(window);
                    }
                    self.broadcast_state(window);
                }
                json!({ "ok": true })
            }
            "install_store_extension" => {
                let target = msg.get("url_or_id").and_then(|v| v.as_str()).unwrap_or("").trim();
                let store = msg.get("store").and_then(|v| v.as_str()).unwrap_or("chrome");
                let res = if store == "firefox" || target.contains("addons.mozilla.org") {
                    install_from_firefox_amo(target, &self.data_dir)
                } else {
                    install_from_chrome_store(target, &self.data_dir)
                };
                match res {
                    Ok(ext) => {
                        let _ = self.db.upsert_extension(&ext);
                        if ext.kind == "chrome_unpacked"
                            && let Some(ref p) = ext.install_path
                        {
                            let _ = platform::webview_add_extension(&self.sidebar_wv, p);
                        } else if ext.kind == "firefox_xpi"
                            && let Some(ref p) = ext.install_path
                            && self.firefox.is_running()
                        {
                            let _ = self.firefox.install_xpi_live(p);
                        }
                        let items = self.db.list_extensions().unwrap_or_default();
                        self.push_overlay_js( "extensions_data", json!({ "items": items }));
                        self.push_overlay_js( "toast", json!({ "message": format!("Installed {}", ext.name) }));
                        json!({ "ok": true, "extension": ext })
                    }
                    Err(e) => {
                        self.push_overlay_js( "ext_error", json!({ "message": e }));
                        json!({ "ok": false, "error": e })
                    }
                }
            }
            "install_chrome_extension" => {
                let path = msg.get("path").and_then(|v| v.as_str()).unwrap_or("");
                match install_chrome_unpacked(Path::new(path), &self.data_dir) {
                    Ok(ext) => {
                        let _ = self.db.upsert_extension(&ext);
                        if let Some(ref p) = ext.install_path {
                            let _ = platform::webview_add_extension(&self.sidebar_wv, p);
                        }
                        let items = self.db.list_extensions().unwrap_or_default();
                        self.push_overlay_js( "extensions_data", json!({ "items": items }));
                        self.push_overlay_js( "toast", json!({ "message": format!("Installed Chrome extension: {}", ext.name) }));
                        json!({ "ok": true, "extension": ext })
                    }
                    Err(e) => {
                        self.push_overlay_js( "toast", json!({ "message": e }));
                        json!({ "ok": false, "error": e })
                    }
                }
            }
            "install_firefox_xpi" => {
                let path = msg.get("path").and_then(|v| v.as_str()).unwrap_or("");
                match install_firefox_xpi(Path::new(path), &self.data_dir) {
                    Ok(ext) => {
                        let _ = self.db.upsert_extension(&ext);
                        if let Some(ref p) = ext.install_path && self.firefox.is_running() {
                            let _ = self.firefox.install_xpi_live(p);
                        }
                        let items = self.db.list_extensions().unwrap_or_default();
                        self.push_overlay_js( "extensions_data", json!({ "items": items }));
                        self.push_overlay_js( "toast", json!({ "message": format!("Installed Firefox add-on: {}", ext.name) }));
                        json!({ "ok": true, "extension": ext })
                    }
                    Err(e) => {
                        self.push_overlay_js( "toast", json!({ "message": e }));
                        json!({ "ok": false, "error": e })
                    }
                }
            }
            "toggle_extension" => {
                if let Some(id) = msg.get("id").and_then(|v| v.as_str()) {
                    let en = msg.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
                    let _ = self.db.set_extension_enabled(id, en);
                    let items = self.db.list_extensions().unwrap_or_default();
                    self.push_overlay_js( "extensions_data", json!({ "items": items }));
                }
                json!({ "ok": true })
            }
            "remove_extension" => {
                if let Some(id) = msg.get("id").and_then(|v| v.as_str()) {
                    if let Ok(Some(p)) = self.db.delete_extension(id) {
                        let pb = Path::new(&p);
                        if pb.is_dir() { let _ = std::fs::remove_dir_all(pb); }
                        else if pb.is_file() { let _ = std::fs::remove_file(pb); }
                    }
                    let items = self.db.list_extensions().unwrap_or_default();
                    self.push_overlay_js( "extensions_data", json!({ "items": items }));
                }
                json!({ "ok": true })
            }
            "get_user_scripts" => {
                let items = self.db.list_user_scripts().unwrap_or_default();
                self.push_overlay_js( "user_scripts_data", json!({ "items": items }));
                json!({ "ok": true, "items": items })
            }
            "save_user_script" => {
                let s = UserScriptExtension {
                    id: msg.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(|| format!("us-{}", Uuid::new_v4().simple())),
                    name: msg.get("name").and_then(|v| v.as_str()).unwrap_or("Script").to_string(),
                    match_pattern: msg.get("match_pattern").and_then(|v| v.as_str()).unwrap_or("*").to_string(),
                    js_code: msg.get("js_code").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    css_code: msg.get("css_code").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    enabled: msg.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true),
                    created_ms: Utc::now().timestamp_millis(),
                };
                let _ = self.db.upsert_user_script(&s);
                let items = self.db.list_user_scripts().unwrap_or_default();
                self.push_overlay_js( "user_scripts_data", json!({ "items": items }));
                self.push_overlay_js( "toast", json!({ "message": format!("Saved userscript: {}", s.name) }));
                json!({ "ok": true, "id": s.id })
            }
            "toggle_user_script" => {
                if let Some(id) = msg.get("id").and_then(|v| v.as_str()) {
                    let en = msg.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
                    let _ = self.db.set_user_script_enabled(id, en);
                    let items = self.db.list_user_scripts().unwrap_or_default();
                    self.push_overlay_js( "user_scripts_data", json!({ "items": items }));
                }
                json!({ "ok": true })
            }
            "delete_user_script" => {
                if let Some(id) = msg.get("id").and_then(|v| v.as_str()) {
                    let _ = self.db.delete_user_script(id);
                    let items = self.db.list_user_scripts().unwrap_or_default();
                    self.push_overlay_js( "user_scripts_data", json!({ "items": items }));
                }
                json!({ "ok": true })
            }
            "create_space" => {
                let name = msg.get("name").and_then(|v| v.as_str()).unwrap_or("New Space");
                let sp = Space {
                    id: format!("space-{}", Uuid::new_v4().simple()),
                    name: name.to_string(),
                    icon: "spacePersonal".to_string(),
                    accent_key: "terracotta".to_string(),
                    default_engine: self.settings.default_engine,
                    sort_order: self.spaces.len() as i64,
                };
                let _ = self.db.upsert_space(&sp);
                self.spaces.push(sp.clone());
                self.active_space_id = sp.id.clone();
                self.broadcast_state(window);
                json!({ "ok": true, "space": sp })
            }
            "delete_space" => {
                if let Some(id) = msg.get("space_id").and_then(|v| v.as_str()) && self.spaces.len() > 1 {
                    let _ = self.db.delete_space(id);
                    self.spaces = self.db.list_spaces().unwrap_or_default();
                    self.folders = self.db.list_folders().unwrap_or_default();
                    self.tabs = self.db.list_tabs().unwrap_or_default();
                    if self.active_space_id == id {
                        self.active_space_id = self.spaces[0].id.clone();
                    }
                    self.broadcast_state(window);
                }
                json!({ "ok": true })
            }
            "create_folder" => {
                let fld = Folder {
                    id: format!("fld-{}", Uuid::new_v4().simple()),
                    space_id: self.active_space_id.clone(),
                    parent_folder_id: None,
                    name: msg.get("name").and_then(|v| v.as_str()).unwrap_or("Folder").to_string(),
                    color_key: msg.get("color_key").and_then(|v| v.as_str()).unwrap_or("butter").to_string(),
                    is_collapsed: false,
                    sort_order: self.folders.len() as i64,
                };
                let _ = self.db.upsert_folder(&fld);
                self.folders.push(fld.clone());
                self.broadcast_state(window);
                json!({ "ok": true, "folder": fld })
            }
            "set_folder_color" => {
                if let (Some(fid), Some(ck)) = (msg.get("folder_id").and_then(|v| v.as_str()), msg.get("color_key").and_then(|v| v.as_str())) {
                    let _ = self.db.update_folder_color(fid, ck);
                    if let Some(f) = self.folders.iter_mut().find(|x| x.id == fid) { f.color_key = ck.to_string(); }
                    self.active_folder_color = Some(ck.to_string());
                    self.broadcast_state(window);
                }
                json!({ "ok": true })
            }
            "rename_folder" => {
                if let (Some(fid), Some(name)) = (msg.get("folder_id").and_then(|v| v.as_str()), msg.get("name").and_then(|v| v.as_str())) {
                    let _ = self.db.rename_folder(fid, name);
                    if let Some(f) = self.folders.iter_mut().find(|x| x.id == fid) { f.name = name.to_string(); }
                    self.broadcast_state(window);
                }
                json!({ "ok": true })
            }
            "delete_folder" => {
                if let Some(fid) = msg.get("folder_id").and_then(|v| v.as_str()) {
                    let _ = self.db.delete_folder(fid);
                    self.folders = self.db.list_folders().unwrap_or_default();
                    self.tabs = self.db.list_tabs().unwrap_or_default();
                    self.broadcast_state(window);
                }
                json!({ "ok": true })
            }
            "toggle_folder" => {
                if let Some(fid) = msg.get("folder_id").and_then(|v| v.as_str()) && let Some(f) = self.folders.iter_mut().find(|x| x.id == fid) {
                    f.is_collapsed = !f.is_collapsed;
                    let _ = self.db.set_folder_collapsed(fid, f.is_collapsed);
                    self.broadcast_state(window);
                }
                json!({ "ok": true })
            }
            "rename_space" => {
                if let (Some(sid), Some(name)) = (
                    msg.get("space_id").and_then(|v| v.as_str()),
                    msg.get("name").and_then(|v| v.as_str()).map(|s| s.trim()),
                ) && !name.is_empty()
                    && let Some(sp) = self.spaces.iter_mut().find(|x| x.id == sid)
                {
                    sp.name = name.to_string();
                    let _ = self.db.upsert_space(sp);
                    self.broadcast_state(window);
                }
                json!({ "ok": true })
            }
            "switch_space" => {
                if let Some(sp) = msg.get("space_id").and_then(|v| v.as_str()) {
                    self.active_space_id = sp.to_string();
                    let _ = self.db.set_setting_raw("active_space_id", sp);
                    let target = self
                        .space_last_tab
                        .get(sp)
                        .filter(|tid| self.tabs.iter().any(|t| &t.id == *tid && t.space_id == sp))
                        .cloned()
                        .or_else(|| self.tabs.iter().find(|t| t.space_id == sp).map(|t| t.id.clone()));
                    let keep_overlay = self
                        .overlay_view
                        .as_deref()
                        .is_some_and(|v| v != "welcome");
                    if !keep_overlay {
                        if let Some(tid) = target {
                            let _ = self.activate_tab(&tid, window, #[cfg(target_os = "linux")] gtk_fixed);
                            return json!({ "ok": true, "space_id": sp, "tab_id": tid });
                        } else {
                            self.active_tab_id = None;
                            let v = self.default_idle_overlay();
                            self.overlay_view = Some(v.clone());
                            if v == "home" {
                                self.push_home_data();
                            }
                            self.push_overlay_js( "view", json!({ "view": v, "snapshot": self.snapshot_json(window) }));
                            self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                        }
                    }
                    self.broadcast_state(window);
                }
                json!({ "ok": true })
            }
            "get_archived" => {
                let items = self.db.list_archived_tabs(100).unwrap_or_default();
                self.push_js(&self.sidebar_wv, "archived_data", json!({ "items": items }));
                self.push_overlay_js( "archived_data", json!({ "items": items }));
                json!({ "ok": true, "items": items })
            }
            "restore_archived" => {
                if let Some(id) = msg.get("id").and_then(|v| v.as_str())
                    && let Ok(Some(tab)) = self.db.restore_archived_tab(id)
                {
                    let tid = tab.id.clone();
                    self.tabs.push(tab);
                    let _ = self.activate_tab(&tid, window, #[cfg(target_os = "linux")] gtk_fixed);
                    let items = self.db.list_archived_tabs(100).unwrap_or_default();
                    self.push_js(&self.sidebar_wv, "archived_data", json!({ "items": items }));
                    self.push_overlay_js( "archived_data", json!({ "items": items }));
                    return json!({ "ok": true, "tab_id": tid });
                }
                json!({ "ok": false })
            }
            "clear_archived" => {
                let _ = self.db.clear_archived_tabs();
                self.push_js(&self.sidebar_wv, "archived_data", json!({ "items": [] }));
                self.push_overlay_js( "archived_data", json!({ "items": [] }));
                self.broadcast_state(window);
                json!({ "ok": true })
            }
            "run_auto_archive" => {
                let hrs = msg.get("hours").and_then(|v| v.as_u64()).unwrap_or(self.settings.auto_archive_hours);
                let archived = self.db.archive_stale_today_tabs(Utc::now().timestamp_millis(), hrs).unwrap_or_default();
                self.tabs = self.db.list_tabs().unwrap_or_default();
                self.broadcast_state(window);
                json!({ "ok": true, "archived_count": archived.len() })
            }
            "close_tab" => {
                if let Some(tid) = msg.get("tab_id").and_then(|v| v.as_str()) {
                    self.close_tab_by_id(tid, window, #[cfg(target_os = "linux")] gtk_fixed);
                }
                json!({ "ok": true })
            }
            "reopen_closed_tab" => {
                if let Some(mut t) = self.closed_tabs_stack.pop() {
                    t.sleep_state = TabSleepState::Hibernated;
                    let id = t.id.clone();
                    self.persist_tab(&t);
                    self.tabs.push(t);
                    let _ = self.activate_tab(&id, window, #[cfg(target_os = "linux")] gtk_fixed);
                }
                json!({ "ok": true, "closed_tabs_count": self.closed_tabs_stack.len() })
            }
            "clear_today" => {
                let removed = self.db.clear_today_tabs(&self.active_space_id).unwrap_or_default();
                let removed_ids: HashSet<String> = removed.iter().map(|t| t.id.clone()).collect();
                let _ = self.db.archive_tabs_now(&removed, "cleared");
                for t in &removed {
                    if t.engine == CoreEngine::Chrome { self.chrome_tabs.remove(&t.id); }
                    else { self.firefox.close_tab(&t.id); }
                }
                self.tabs.retain(|t| !(t.space_id == self.active_space_id && t.group_kind == TabGroupKind::Today));
                self.space_last_tab.retain(|_, v| !removed_ids.contains(v));
                if self.split.active
                    && (self.split.primary_tab_id.as_ref().is_some_and(|id| removed_ids.contains(id))
                        || self.split.secondary_tab_id.as_ref().is_some_and(|id| removed_ids.contains(id)))
                {
                    self.split.active = false;
                    self.split.secondary_tab_id = None;
                }
                let active_removed = self.active_tab_id.as_ref().is_some_and(|id| removed_ids.contains(id));
                self.last_cleared_today = removed;
                if active_removed {
                    if let Some(nid) = self.tabs.iter().find(|t| t.space_id == self.active_space_id).or_else(|| self.tabs.first()).map(|t| t.id.clone()) {
                        let _ = self.activate_tab(&nid, window, #[cfg(target_os = "linux")] gtk_fixed);
                    } else {
                        self.active_tab_id = None;
                        let v = self.default_idle_overlay();
                        self.overlay_view = Some(v.clone());
                        if v == "home" {
                            self.push_home_data();
                        }
                        self.push_overlay_js( "view", json!({ "view": v, "snapshot": self.snapshot_json(window) }));
                    }
                }
                self.push_js(&self.sidebar_wv, "toast", json!({ "message": format!("Archived {} tab(s)", self.last_cleared_today.len()), "undo_action": "undo_clear_today" }));
                self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                        self.refresh_ram();
                self.broadcast_state(window);
                json!({ "ok": true })
            }
            "undo_clear_today" => {
                let restore = std::mem::take(&mut self.last_cleared_today);
                for mut t in restore {
                    t.sleep_state = TabSleepState::Hibernated;
                    self.persist_tab(&t);
                    self.tabs.push(t);
                }
                        self.refresh_ram();
                self.broadcast_state(window);
                json!({ "ok": true })
            }
            "sleep_tab" => {
                if let Some(tid) = msg.get("tab_id").and_then(|v| v.as_str()) {
                    self.hibernate_tab(tid);
                    self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                            self.refresh_ram();
                    self.broadcast_state(window);
                }
                json!({ "ok": true })
            }
            "trim_ram" => {
                self.trim_and_sleep_all_inactive(window);
                self.push_js(&self.sidebar_wv, "toast", json!({ "message": "Trimmed RAM and hibernated idle tabs" }));
                json!({ "ok": true, "ram": self.ram })
            }
            "unload_firefox" => {
                let ff_ids: Vec<String> = self.tabs.iter().filter(|t| t.engine == CoreEngine::Firefox && t.sleep_state != TabSleepState::Hibernated).map(|t| t.id.clone()).collect();
                for id in ff_ids { self.hibernate_tab(&id); }
                self.firefox.shutdown();
                self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                        self.refresh_ram();
                self.broadcast_state(window);
                json!({ "ok": true, "ram": self.ram })
            }
            "complete_onboarding" => {
                self.mark_onboarding_completed();
                self.overlay_view = Some("home".to_string());
                self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                self.push_home_data();
                self.push_overlay_js( "view", json!({ "view": "home", "snapshot": self.snapshot_json(window) }));
                self.broadcast_state(window);
                if let Some(ref ov) = self.overlay_wv {
                    let _ = ov.focus();
                }
                json!({ "ok": true, "view": "home", "onboarding_completed": true })
            }
            "reset_onboarding" => {
                self.onboarding_completed = false;
                let _ = self.db.set_setting_raw("onboarding_completed", "false");
                self.broadcast_state(window);
                json!({ "ok": true, "onboarding_completed": false })
            }
            "open_overlay" => {
                let view = msg.get("view").and_then(|v| v.as_str()).unwrap_or("home");
                self.overlay_view = Some(view.to_string());
                self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                if view == "home" {
                    self.push_home_data();
                }
                self.push_overlay_js( "view", json!({ "view": view, "snapshot": self.snapshot_json(window) }));
                self.broadcast_state(window);
                json!({ "ok": true, "view": view })
            }
            "close_overlay" => {
                if self.overlay_view.as_deref() == Some("welcome") {
                    self.mark_onboarding_completed();
                }
                if self.active_tab_id.is_some() {
                    self.overlay_view = None;
                } else {
                    self.overlay_view = Some("home".to_string());
                    self.push_home_data();
                    self.push_overlay_js( "view", json!({ "view": "home", "snapshot": self.snapshot_json(window) }));
                }
                self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                self.broadcast_state(window);
                json!({ "ok": true })
            }
            "update_settings" => {
                if let Some(p) = msg.get("preset").and_then(|v| v.as_str()) {
                    self.settings.apply_preset(match p {
                        "balanced" => RamPreset::Balanced,
                        "performance" => RamPreset::Performance,
                        _ => RamPreset::UltraLow,
                    });
                }
                if let Some(v) = msg.get("adblock_enabled").and_then(|v| v.as_bool()) { self.settings.adblock_enabled = v; self.blocker.set_enabled(v); }
                if let Some(v) = msg.get("protect_audio_tabs").and_then(|v| v.as_bool()) { self.settings.protect_audio_tabs = v; }
                if let Some(v) = msg.get("max_total_ram_mb").and_then(|v| v.as_u64()) { self.settings.max_total_ram_mb = v.clamp(256, 8192); }
                if let Some(v) = msg.get("auto_archive_hours").and_then(|v| v.as_u64()) { self.settings.auto_archive_hours = v; }
                if let Some(v) = msg.get("default_engine").and_then(|v| v.as_str()) { self.settings.default_engine = CoreEngine::from_str_lossy(v); }
                if let Some(v) = msg.get("url_bar_location").and_then(|v| v.as_str()) {
                    self.settings.url_bar_location = if v == "sidebar" { "sidebar".to_string() } else { "topbar".to_string() };
                }
                if let Some(v) = msg.get("cookie_reject_enabled").and_then(|v| v.as_bool()) {
                    self.settings.cookie_reject_enabled = v;
                }
                if let Some(v) = msg.get("mcp_port").and_then(|v| v.as_u64()) {
                    self.settings.mcp_port = v.clamp(1024, 65535) as u16;
                }
                if let Some(v) = msg.get("mcp_enabled").and_then(|v| v.as_bool()) {
                    self.settings.mcp_enabled = v;
                    if v {
                        if self.mcp_handle.is_none()
                            && let Ok(h) = start_mcp_server(self.settings.mcp_port, self.proxy.clone(), self.telemetry.clone())
                        {
                            self.mcp_handle = Some(h);
                        }
                    } else if let Some(h) = self.mcp_handle.take() {
                        h.stop();
                    }
                }
                if let Some(v) = msg.get("dock_mode").and_then(|v| v.as_str()) {
                    self.settings.dock_mode = if v == "overlay" { DockMode::Overlay } else { DockMode::Embed };
                }
                if let Some(v) = msg.get("distiller_enabled").and_then(|v| v.as_bool()) {
                    self.settings.distiller_enabled = v;
                }
                if let Some(v) = msg.get("distiller_provider").and_then(|v| v.as_str()) {
                    self.settings.distiller_provider = match v {
                        "ollama" => "ollama".to_string(),
                        "openai_compat" => "openai_compat".to_string(),
                        _ => "offline".to_string(),
                    };
                }
                if let Some(v) = msg.get("distiller_endpoint").and_then(|v| v.as_str()) {
                    self.settings.distiller_endpoint = v.trim().to_string();
                }
                if let Some(v) = msg.get("distiller_model").and_then(|v| v.as_str()) {
                    self.settings.distiller_model = v.trim().to_string();
                }
                if let Some(k) = msg.get("distiller_api_key").and_then(|v| v.as_str()) {
                    let _ = self.db.set_distiller_api_key(k);
                }
                if let Some(ah) = msg.get("auto_heal_enabled").and_then(|v| v.as_bool()) {
                    self.settings.auto_heal_enabled = ah;
                }
                if let Some(arr) = msg.get("focus_blocked_domains").and_then(|v| v.as_array()) {
                    self.settings.focus_blocked_domains = arr
                        .iter()
                        .filter_map(|x| x.as_str())
                        .map(normalize_host)
                        .filter(|s| !s.is_empty())
                        .collect();
                } else if let Some(csv) = msg.get("focus_blocked_domains").and_then(|v| v.as_str()) {
                    self.settings.focus_blocked_domains = csv
                        .split(',')
                        .map(normalize_host)
                        .filter(|s| !s.is_empty())
                        .collect();
                }
                if msg.get("reset_shortcuts").and_then(|v| v.as_bool()) == Some(true) {
                    self.settings.shortcuts.clear();
                    if let Ok(mut m) = self.custom_shortcuts.lock() {
                        m.clear();
                    }
                }
                if let Some(obj) = msg.get("shortcuts").and_then(|v| v.as_object()) {
                    for (act, combo_v) in obj {
                        if let Some(combo) = combo_v.as_str() {
                            let c = combo.trim();
                            if c.is_empty() {
                                self.settings.shortcuts.remove(act);
                            } else {
                                self.settings.shortcuts.insert(act.clone(), c.to_string());
                            }
                        }
                    }
                    if let Ok(mut m) = self.custom_shortcuts.lock() {
                        *m = self.settings.shortcuts.clone();
                    }
                }
                let _ = self.db.save_settings(&self.settings);
                self.broadcast_state(window);
                json!({ "ok": true, "settings": self.settings, "mcp_running": self.mcp_handle.is_some() })
            }
            "toggle_mcp" => {
                if let Some(p) = msg.get("port").and_then(|v| v.as_u64()) {
                    self.settings.mcp_port = p.clamp(1024, 65535) as u16;
                }
                let want = msg.get("enabled").and_then(|v| v.as_bool()).unwrap_or(!self.settings.mcp_enabled);
                if want {
                    if let Some(old) = self.mcp_handle.take() {
                        old.stop();
                    }
                    match start_mcp_server(self.settings.mcp_port, self.proxy.clone(), self.telemetry.clone()) {
                        Ok(h) => {
                            self.mcp_handle = Some(h);
                            self.settings.mcp_enabled = true;
                        }
                        Err(e) => {
                            self.settings.mcp_enabled = false;
                            let _ = self.db.save_settings(&self.settings);
                            self.broadcast_state(window);
                            return json!({ "ok": false, "error": e.to_string() });
                        }
                    }
                } else {
                    if let Some(h) = self.mcp_handle.take() {
                        h.stop();
                    }
                    self.settings.mcp_enabled = false;
                }
                let _ = self.db.save_settings(&self.settings);
                self.broadcast_state(window);
                json!({ "ok": true, "mcp_running": self.mcp_handle.is_some(), "port": self.settings.mcp_port })
            }
            "save_domain_route" => {
                let pattern = msg.get("pattern").and_then(|v| v.as_str()).unwrap_or("").trim().to_ascii_lowercase();
                if pattern.is_empty() {
                    return json!({ "ok": false, "error": "pattern required" });
                }
                let rule = DomainRouteRule {
                    id: msg.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(|| format!("route-{}", Uuid::new_v4().simple())),
                    pattern,
                    engine: msg.get("engine").and_then(|v| v.as_str()).map(CoreEngine::from_str_lossy).unwrap_or(CoreEngine::Firefox),
                    space_id: msg.get("space_id").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(|s| s.to_string()),
                    enabled: msg.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true),
                };
                let _ = self.db.upsert_domain_route(&rule);
                self.domain_routes = self.db.list_domain_routes().unwrap_or_default();
                self.broadcast_state(window);
                json!({ "ok": true, "rule": rule })
            }
            "delete_domain_route" => {
                if let Some(id) = msg.get("id").and_then(|v| v.as_str()) {
                    let _ = self.db.delete_domain_route(id);
                    self.domain_routes = self.db.list_domain_routes().unwrap_or_default();
                    self.broadcast_state(window);
                }
                json!({ "ok": true })
            }
            "update_site_prefs" => {
                let raw_host = msg.get("host").and_then(|v| v.as_str()).unwrap_or("");
                let host = normalize_host(raw_host);
                if host.is_empty() {
                    return json!({ "ok": false, "error": "host required" });
                }
                let mut prefs = self.site_prefs_for_host(&host);
                if let Some(z) = msg.get("zoom_pct").and_then(|v| v.as_u64()) {
                    prefs.zoom_pct = z.clamp(50, 200) as u32;
                }
                if let Some(d) = msg.get("dark_page").and_then(|v| v.as_bool()) {
                    prefs.dark_page = d;
                }
                if let Some(c) = msg.get("compat_mode").and_then(|v| v.as_bool()) {
                    prefs.compat_mode = c;
                }
                if let Some(cr) = msg.get("cookie_reject").and_then(|v| v.as_bool()) {
                    prefs.cookie_reject = cr;
                }
                if let Some(sel) = msg.get("add_zap").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty()) {
                    if !prefs.zapped_selectors.contains(&sel.to_string()) {
                        prefs.zapped_selectors.push(sel.to_string());
                    }
                }
                if msg.get("clear_zaps").and_then(|v| v.as_bool()).unwrap_or(false) {
                    prefs.zapped_selectors.clear();
                }
                if let Some(fo) = msg.get("font_override").and_then(|v| v.as_str()) {
                    prefs.font_override = fo.trim().to_string();
                }
                if let Some(pt) = msg.get("page_tint").and_then(|v| v.as_str()) {
                    prefs.page_tint = pt.trim().to_string();
                }
                if let Some(css) = msg.get("custom_css").and_then(|v| v.as_str()) {
                    prefs.custom_css = css.to_string();
                }
                if msg.get("reset_boost").and_then(|v| v.as_bool()).unwrap_or(false) {
                    prefs.font_override.clear();
                    prefs.page_tint.clear();
                    prefs.custom_css.clear();
                }
                if let Some(rp) = msg.get("ram_policy").and_then(|v| v.as_str()) {
                    prefs.ram_policy = match rp {
                        "never_sleep" => "never_sleep".to_string(),
                        "sleep_fast" => "sleep_fast".to_string(),
                        _ => "default".to_string(),
                    };
                }
                let _ = self.db.upsert_site_prefs(&prefs);
                self.site_prefs = self.db.list_site_prefs().unwrap_or_default();
                if let Some(tid) = self.active_tab_id.clone() {
                    self.apply_live_site_prefs(&tid, &prefs);
                }
                self.broadcast_state(window);
                json!({ "ok": true, "prefs": prefs })
            }
            "toggle_site_shield" => {
                let raw_host = msg.get("host").and_then(|v| v.as_str()).unwrap_or("");
                let host = normalize_host(raw_host);
                if !host.is_empty() {
                    let allowlisted = self.blocker.toggle_allowlist(&host);
                    let _ = self.db.save_allowlist(&self.blocker.allowlist());
                    self.broadcast_state(window);
                    return json!({ "ok": true, "host": host, "allowlisted": allowlisted });
                }
                json!({ "ok": false, "error": "host required" })
            }
            "toggle_bookmark" => {
                let target_tab = self
                    .active_tab_id
                    .as_ref()
                    .and_then(|id| self.tabs.iter().find(|t| &t.id == id))
                    .cloned();
                let url = msg
                    .get("url")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .or_else(|| target_tab.as_ref().map(|t| t.url.clone()))
                    .unwrap_or_default();
                let title = msg
                    .get("title")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .or_else(|| target_tab.as_ref().map(|t| t.title.clone()))
                    .unwrap_or_else(|| url.clone());
                let sp = target_tab.as_ref().map(|t| t.space_id.as_str());
                let bookmarked = self.db.toggle_bookmark(&title, &url, sp).unwrap_or(false);
                self.push_js(
                    &self.sidebar_wv,
                    "toast",
                    json!({ "message": if bookmarked { "Bookmarked page" } else { "Removed bookmark" } }),
                );
                self.broadcast_state(window);
                json!({ "ok": true, "bookmarked": bookmarked, "url": url })
            }
            "toggle_private_space" => {
                if self.active_space_id == PRIVATE_SPACE_ID {
                    self.close_private_space(window, #[cfg(target_os = "linux")] gtk_fixed);
                    return json!({ "ok": true, "private": false, "space_id": self.active_space_id });
                }
                self.prev_non_private_space_id = self.active_space_id.clone();
                if !self.spaces.iter().any(|s| s.id == PRIVATE_SPACE_ID) {
                    self.spaces.push(Space {
                        id: PRIVATE_SPACE_ID.to_string(),
                        name: "Private".to_string(),
                        icon: "incognito".to_string(),
                        accent_key: "rose".to_string(),
                        default_engine: self.settings.default_engine,
                        sort_order: 999,
                    });
                }
                self.active_space_id = PRIVATE_SPACE_ID.to_string();
                self.active_tab_id = self
                    .tabs
                    .iter()
                    .find(|t| t.space_id == PRIVATE_SPACE_ID)
                    .map(|t| t.id.clone());
                if let Some(tid) = self.active_tab_id.clone() {
                    let _ = self.activate_tab(&tid, window, #[cfg(target_os = "linux")] gtk_fixed);
                } else {
                    self.overlay_view = Some("home".to_string());
                    self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                    self.push_home_data();
                    self.push_overlay_js("view", json!({ "view": "home", "snapshot": self.snapshot_json(window) }));
                }
                self.broadcast_state(window);
                self.push_js(&self.sidebar_wv, "toast", json!({ "message": "Private Space active (zero history saved)" }));
                json!({ "ok": true, "private": true, "space_id": PRIVATE_SPACE_ID })
            }
            "close_private_space" => {
                self.close_private_space(window, #[cfg(target_os = "linux")] gtk_fixed);
                json!({ "ok": true, "private": false, "space_id": self.active_space_id })
            }
            "get_downloads" => {
                json!({ "ok": true, "items": self.downloads })
            }
            "open_download" => {
                if let Some(path) = msg.get("path").and_then(|v| v.as_str()) {
                    let reveal = msg.get("reveal").and_then(|v| v.as_bool()).unwrap_or(false);
                    #[cfg(target_os = "windows")]
                    {
                        if reveal {
                            let _ = std::process::Command::new("explorer")
                                .arg(format!("/select,\"{path}\""))
                                .spawn();
                        } else {
                            let _ = std::process::Command::new("explorer").arg(path).spawn();
                        }
                    }
                    #[cfg(target_os = "macos")]
                    {
                        let mut cmd = std::process::Command::new("open");
                        if reveal { cmd.arg("-R"); }
                        let _ = cmd.arg(path).spawn();
                    }
                    #[cfg(target_os = "linux")]
                    {
                        let target = if reveal {
                            Path::new(path).parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|| path.to_string())
                        } else {
                            path.to_string()
                        };
                        let _ = std::process::Command::new("xdg-open").arg(target).spawn();
                    }
                }
                json!({ "ok": true })
            }
            "clear_downloads" => {
                self.downloads.clear();
                self.broadcast_state(window);
                json!({ "ok": true })
            }
            "compare_cores" => {
                let explicit_url = msg.get("url").and_then(|v| v.as_str()).map(|s| s.to_string());
                let (primary_id, url, base_engine) = if let Some(tid) = self.active_tab_id.clone()
                    && let Some(t) = self.tabs.iter().find(|x| x.id == tid)
                    && !t.url.is_empty()
                    && t.url != "about:blank"
                {
                    (Some(tid), explicit_url.unwrap_or_else(|| t.url.clone()), t.engine)
                } else {
                    let u = explicit_url.unwrap_or_else(|| "https://example.org/".to_string());
                    (None, u, CoreEngine::Chrome)
                };
                let first_id = match primary_id {
                    Some(id) => id,
                    None => match self.create_tab(&url, Some(base_engine), TabGroupKind::Today, window, #[cfg(target_os = "linux")] gtk_fixed) {
                        Ok(id) => id,
                        Err(e) => return json!({ "ok": false, "error": e }),
                    },
                };
                let carried_cookies = self.collect_cookies_for_tab(&first_id, &url, base_engine);
                let other_eng = base_engine.toggle();
                if other_eng == CoreEngine::Firefox && !carried_cookies.is_empty() {
                    self.apply_cookies_to_tab(&first_id, CoreEngine::Firefox, &carried_cookies, window);
                }
                let second_id = match self.create_tab(&url, Some(other_eng), TabGroupKind::Today, window, #[cfg(target_os = "linux")] gtk_fixed) {
                    Ok(id) => id,
                    Err(e) => return json!({ "ok": false, "error": e }),
                };
                if other_eng == CoreEngine::Chrome && !carried_cookies.is_empty() {
                    self.apply_cookies_to_tab(&second_id, CoreEngine::Chrome, &carried_cookies, window);
                }
                let (chrome_id, firefox_id) = if base_engine == CoreEngine::Chrome {
                    (first_id, second_id)
                } else {
                    (second_id, first_id)
                };
                self.overlay_view = None;
                self.split.active = true;
                self.split.primary_tab_id = Some(chrome_id.clone());
                self.split.secondary_tab_id = Some(firefox_id.clone());
                self.split.split_ratio = 0.5;
                self.active_tab_id = Some(chrome_id.clone());
                self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                if self.split.sync_scroll {
                    self.eval_on_tab(&chrome_id, "window.__velaSyncScroll && window.__velaSyncScroll(true);");
                    self.eval_on_tab(&firefox_id, "window.__velaSyncScroll && window.__velaSyncScroll(true);");
                }
                self.refresh_ram();
                self.broadcast_state(window);
                self.push_js(&self.sidebar_wv, "toast", json!({ "message": "Dual-Core Mirror Split: Chrome | Firefox (cookies synced)" }));
                json!({ "ok": true, "chrome_tab_id": chrome_id, "firefox_tab_id": firefox_id, "url": url })
            }
            "resize_split" => {
                if let Some(ratio) = msg.get("ratio").and_then(|v| v.as_f64()) {
                    self.split.split_ratio = ratio.clamp(0.25, 0.75);
                    self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                    self.broadcast_state(window);
                }
                json!({ "ok": true, "split_ratio": self.split.split_ratio })
            }
            "toggle_sync_scroll" => {
                self.split.sync_scroll = !self.split.sync_scroll;
                let flag = if self.split.sync_scroll { "true" } else { "false" };
                let js = format!("window.__velaSyncScroll && window.__velaSyncScroll({flag});");
                if let Some(p) = self.split.primary_tab_id.clone() {
                    self.eval_on_tab(&p, &js);
                }
                if let Some(s) = self.split.secondary_tab_id.clone() {
                    self.eval_on_tab(&s, &js);
                }
                self.broadcast_state(window);
                self.push_js(
                    &self.sidebar_wv,
                    "toast",
                    json!({ "message": if self.split.sync_scroll { "Split Scroll Sync: On" } else { "Split Scroll Sync: Off" } }),
                );
                json!({ "ok": true, "sync_scroll": self.split.sync_scroll })
            }
            "open_devtools" => {
                if let Some(tid) = self.active_tab_id.clone() {
                    if let Some(wv) = self.chrome_tabs.get(&tid) {
                        platform::webview_open_devtools(wv);
                        return json!({ "ok": true });
                    } else {
                        self.push_js(&self.sidebar_wv, "toast", json!({ "message": "DevTools shortcut works on Chrome Core tabs" }));
                        return json!({ "ok": false, "error": "chrome core tab required" });
                    }
                }
                json!({ "ok": false })
            }
            "toggle_fullscreen" => {
                let next = !(self.is_fullscreen || self.html_fullscreen);
                self.is_fullscreen = next;
                self.html_fullscreen = false;
                self.fullscreen_flag.store(next, Ordering::Relaxed);
                window.set_fullscreen(if next {
                    Some(tao::window::Fullscreen::Borderless(None))
                } else {
                    None
                });
                self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                self.broadcast_state(window);
                json!({ "ok": true, "is_fullscreen": next })
            }
            "set_fullscreen" => {
                let next = msg.get("active").and_then(|v| v.as_bool()).unwrap_or(false);
                self.is_fullscreen = next;
                self.html_fullscreen = false;
                if !next {
                    self.focus_mode = false;
                }
                self.fullscreen_flag.store(next, Ordering::Relaxed);
                window.set_fullscreen(if next {
                    Some(tao::window::Fullscreen::Borderless(None))
                } else {
                    None
                });
                self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                self.broadcast_state(window);
                json!({ "ok": true, "is_fullscreen": next })
            }
            "print_page" => {
                if let Some(tid) = self.active_tab_id.clone() {
                    if let Some(wv) = self.chrome_tabs.get(&tid) {
                        platform::webview_print(wv);
                        return json!({ "ok": true });
                    } else {
                        self.eval_on_tab(&tid, "window.print();");
                        return json!({ "ok": true });
                    }
                }
                json!({ "ok": false })
            }
            "register_default_browser" => {
                let open_os = msg.get("open_settings").and_then(|v| v.as_bool()).unwrap_or(true);
                match std::env::current_exe() {
                    Ok(exe) => match platform::register_default_browser(&exe, open_os) {
                        Ok(m) => {
                            self.push_overlay_js("toast", json!({ "message": m }));
                            self.push_js(&self.sidebar_wv, "toast", json!({ "message": m }));
                            self.broadcast_state(window);
                            json!({ "ok": true, "message": m })
                        }
                        Err(e) => {
                            self.push_overlay_js("toast", json!({ "message": e }));
                            json!({ "ok": false, "error": e })
                        }
                    },
                    Err(e) => json!({ "ok": false, "error": e.to_string() }),
                }
            }
            "export_profile_bundle" => {
                let passphrase = msg.get("passphrase").and_then(|v| v.as_str()).unwrap_or("");
                let include_vault = msg.get("include_vault").and_then(|v| v.as_bool()).unwrap_or(false);
                let path_str = msg.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
                let dest = if path_str.is_empty() {
                    let ts = Utc::now().format("%Y%m%d-%H%M%S");
                    dirs::download_dir()
                        .unwrap_or_else(|| self.data_dir.clone())
                        .join(format!("vela-backup-{ts}.vela-vault"))
                } else {
                    PathBuf::from(path_str)
                };
                match self.db.export_encrypted_bundle(&dest, passphrase, include_vault) {
                    Ok(summary) => {
                        let m = format!("Exported encrypted backup to {}", summary.path);
                        self.push_overlay_js("bundle_result", json!({ "ok": true, "kind": "export", "summary": summary, "message": m }));
                        self.push_js(&self.sidebar_wv, "toast", json!({ "message": "Exported .vela-vault backup" }));
                        json!({ "ok": true, "summary": summary })
                    }
                    Err(e) => {
                        let err = e.to_string();
                        self.push_overlay_js("bundle_result", json!({ "ok": false, "kind": "export", "error": err }));
                        json!({ "ok": false, "error": err })
                    }
                }
            }
            "import_profile_bundle" => {
                let passphrase = msg.get("passphrase").and_then(|v| v.as_str()).unwrap_or("");
                let path_str = msg.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
                if path_str.is_empty() {
                    return json!({ "ok": false, "error": "Enter path to a .vela-vault file" });
                }
                match self.db.import_encrypted_bundle(&PathBuf::from(path_str), passphrase) {
                    Ok(summary) => {
                        self.spaces = self.db.list_spaces().unwrap_or_default();
                        self.folders = self.db.list_folders().unwrap_or_default();
                        self.domain_routes = self.db.list_domain_routes().unwrap_or_default();
                        self.site_prefs = self.db.list_site_prefs().unwrap_or_default();
                        self.custom_themes = self.db.list_custom_themes().unwrap_or_default();
                        if let Ok(s) = self.db.load_settings() {
                            self.blocker.set_enabled(s.adblock_enabled);
                            self.settings = s;
                        }
                        if let Ok(al) = self.db.load_allowlist() {
                            self.blocker.set_allowlist(al);
                        }
                        self.apply_theme_to_window(window);
                        let m = format!(
                            "Imported {} bookmarks, {} notes, {} spaces, {} vault logins",
                            summary.bookmarks, summary.notes, summary.spaces, summary.vault_logins
                        );
                        self.push_overlay_js("bundle_result", json!({ "ok": true, "kind": "import", "summary": summary, "message": m }));
                        self.push_js(&self.sidebar_wv, "toast", json!({ "message": "Imported .vela-vault backup" }));
                        self.broadcast_state(window);
                        json!({ "ok": true, "summary": summary })
                    }
                    Err(e) => {
                        let err = e.to_string();
                        self.push_overlay_js("bundle_result", json!({ "ok": false, "kind": "import", "error": err }));
                        json!({ "ok": false, "error": err })
                    }
                }
            }
            "distill_page_to_note" => {
                if let Some(tid) = self.active_tab_id.clone() {
                    let mode = msg.get("mode").and_then(|v| v.as_str()).unwrap_or("summary");
                    self.clip_mode = if mode == "actions" { "distill_actions".to_string() } else { "distill_summary".to_string() };
                    self.clip_armed_tab_id = Some(tid.clone());
                    let js = r#"(function(){
  const src = document.querySelector('article, main, [role="main"]') || document.body;
  const excerpt = String((src && src.innerText) || '').trim().slice(0, 4500);
  const title = document.title || location.hostname || 'Distilled Page';
  const url = location.href || '';
  if (window.ipc && typeof window.ipc.postMessage === 'function') {
    window.ipc.postMessage(JSON.stringify({ vela_internal: 'clip_note', title, url, excerpt }));
  } else if (typeof window.__velaReportClip === 'function') {
    window.__velaReportClip(title, url, excerpt);
  }
})();"#;
                    self.eval_on_tab(&tid, js);
                    return json!({ "ok": true, "mode": self.clip_mode });
                }
                json!({ "ok": false, "error": "no active tab" })
            }
            "save_distiller_key" => {
                let key = msg.get("api_key").and_then(|v| v.as_str()).unwrap_or("");
                let _ = self.db.set_distiller_api_key(key);
                self.push_overlay_js("toast", json!({ "message": if key.trim().is_empty() { "Cleared distiller API key" } else { "Saved encrypted distiller API key" } }));
                self.broadcast_state(window);
                json!({ "ok": true, "distiller_has_key": self.db.has_distiller_api_key() })
            }
            "reorder_tab" => {
                let (Some(src_id), Some(dst_id)) = (
                    msg.get("tab_id").and_then(|v| v.as_str()),
                    msg.get("target_tab_id").and_then(|v| v.as_str()),
                ) else {
                    return json!({ "ok": false });
                };
                if src_id != dst_id
                    && let (Some(src_idx), Some(dst_idx)) = (
                        self.tabs.iter().position(|t| t.id == src_id),
                        self.tabs.iter().position(|t| t.id == dst_id),
                    )
                {
                    let dst_group = self.tabs[dst_idx].group_kind;
                    let dst_folder = self.tabs[dst_idx].folder_id.clone();
                    let dst_space = self.tabs[dst_idx].space_id.clone();
                    let mut item = self.tabs.remove(src_idx);
                    item.group_kind = dst_group;
                    item.folder_id = dst_folder;
                    item.space_id = dst_space.clone();
                    let insert_at = self.tabs.iter().position(|t| t.id == dst_id).unwrap_or(self.tabs.len());
                    self.tabs.insert(insert_at, item);
                    for (i, t) in self.tabs.iter_mut().enumerate() {
                        t.sort_order = i as i64;
                    }
                    let snapshot_tabs: Vec<Tab> = self
                        .tabs
                        .iter()
                        .filter(|t| t.space_id == dst_space && t.space_id != PRIVATE_SPACE_ID)
                        .cloned()
                        .collect();
                    for t in snapshot_tabs {
                        self.persist_tab(&t);
                    }
                    self.broadcast_state(window);
                }
                json!({ "ok": true })
            }
            "clip_page_to_note" => {
                if let Some(tid) = self.active_tab_id.clone() {
                    self.clip_armed_tab_id = Some(tid.clone());
                    let js = r#"(function(){
  const src = document.querySelector('article, main, [role="main"]') || document.body;
  const excerpt = String((src && src.innerText) || '').trim().slice(0, 3000);
  const title = document.title || location.hostname || 'Clipped Page';
  const url = location.href || '';
  if (window.ipc && typeof window.ipc.postMessage === 'function') {
    window.ipc.postMessage(JSON.stringify({ vela_internal: 'clip_note', title, url, excerpt }));
  } else if (typeof window.__velaReportClip === 'function') {
    window.__velaReportClip(title, url, excerpt);
  }
})();"#;
                    self.eval_on_tab(&tid, js);
                    return json!({ "ok": true });
                }
                json!({ "ok": false })
            }
            "save_search_engine" => {
                let name = msg.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
                let mut kw = msg.get("keyword").and_then(|v| v.as_str()).unwrap_or("").trim().to_ascii_lowercase();
                let tpl = msg.get("url_template").and_then(|v| v.as_str()).unwrap_or("").trim();
                if name.is_empty() || kw.is_empty() || tpl.is_empty() {
                    return json!({ "ok": false, "error": "name, keyword, and url_template required" });
                }
                if !kw.starts_with('@') {
                    kw = format!("@{kw}");
                }
                let se = SearchEngine {
                    id: msg.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(|| format!("eng-{}", Uuid::new_v4().simple())),
                    name: name.to_string(),
                    keyword: kw,
                    url_template: tpl.to_string(),
                    is_default: msg.get("is_default").and_then(|v| v.as_bool()).unwrap_or(false),
                };
                let _ = self.db.upsert_search_engine(&se);
                self.broadcast_state(window);
                json!({ "ok": true, "engine": se })
            }
            "set_default_search_engine" => {
                if let Some(id) = msg.get("id").and_then(|v| v.as_str()) {
                    let _ = self.db.set_default_search_engine(id);
                    self.broadcast_state(window);
                }
                json!({ "ok": true })
            }
            "delete_search_engine" => {
                if let Some(id) = msg.get("id").and_then(|v| v.as_str()) {
                    let _ = self.db.delete_search_engine(id);
                    self.broadcast_state(window);
                }
                json!({ "ok": true })
            }
            "clear_browsing_data" => {
                let c_hist = msg.get("history").and_then(|v| v.as_bool()).unwrap_or(true);
                let c_arch = msg.get("archived").and_then(|v| v.as_bool()).unwrap_or(false);
                let c_prefs = msg.get("site_prefs").and_then(|v| v.as_bool()).unwrap_or(false);
                let c_ck = msg.get("cookies").and_then(|v| v.as_bool()).unwrap_or(false);
                let _ = self.db.clear_browsing_data(c_hist, c_arch, c_prefs, c_ck);
                if c_prefs {
                    self.site_prefs = self.db.list_site_prefs().unwrap_or_default();
                }
                self.closed_tabs_stack.clear();
                self.push_js(&self.sidebar_wv, "toast", json!({ "message": "Selected browsing data cleared" }));
                self.push_overlay_js("toast", json!({ "message": "Selected browsing data cleared" }));
                self.broadcast_state(window);
                json!({ "ok": true })
            }
            "activate_extension" => {
                let Some(ext_id) = msg.get("id").and_then(|v| v.as_str()) else {
                    return json!({ "ok": false });
                };
                let popup_url = self
                    .db
                    .list_extensions()
                    .unwrap_or_default()
                    .into_iter()
                    .find(|e| e.id == ext_id)
                    .and_then(|e| {
                        let base = PathBuf::from(e.install_path?);
                        let manifest = std::fs::read_to_string(base.join("manifest.json")).ok()?;
                        let v: Value = serde_json::from_str(&manifest).ok()?;
                        let rel = v
                            .pointer("/action/default_popup")
                            .or_else(|| v.pointer("/browser_action/default_popup"))
                            .and_then(|x| x.as_str())?;
                        let full = base.join(rel);
                        if full.is_file() {
                            url::Url::from_file_path(full).ok().map(|u| u.to_string())
                        } else {
                            None
                        }
                    });
                if let Some(u) = popup_url {
                    let _ = self.open_float_window(true, &u, CoreEngine::Chrome, event_loop, window);
                    return json!({ "ok": true, "popup": true });
                }
                let _ = self.handle_action(
                    "open_overlay",
                    &json!({ "view": "extensions" }),
                    window,
                    event_loop,
                    #[cfg(target_os = "linux")]
                    gtk_fixed,
                );
                json!({ "ok": true, "popup": false })
            }
            "start_zap_element" => {
                if self.active_tab_id.is_some() {
                    self.overlay_view = None;
                    self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                }
                if let Some(tid) = self.active_tab_id.clone() {
                    self.zap_armed_tab_id = Some(tid.clone());
                    let js = r#"(function(){
  if (window.__velaZapActive) return;
  window.__velaZapActive = true;
  let last = null;
  const ov = document.createElement('div');
  ov.id = 'vela-zap-banner';
  ov.textContent = 'Vela Zap Mode: click any element to hide permanently, Esc to cancel.';
  ov.style.cssText = 'position:fixed;top:10px;left:50%;transform:translateX(-50%);z-index:2147483647;background:#171614;color:#f6f1e7;padding:8px 14px;border-radius:8px;font:600 12px system-ui;box-shadow:0 4px 16px rgba(0,0,0,.45);pointer-events:none;';
  document.documentElement.appendChild(ov);
  const cssPath = (el) => {
    if (!el || el.nodeType !== 1) return '';
    if (el.id && /^[a-zA-Z][\w-]*$/.test(el.id)) return '#' + el.id;
    const parts = [];
    let cur = el;
    while (cur && cur.nodeType === 1 && cur !== document.body && cur !== document.documentElement && parts.length < 4) {
      let seg = cur.tagName.toLowerCase();
      if (cur.id && /^[a-zA-Z][\w-]*$/.test(cur.id)) { parts.unshift('#' + cur.id); break; }
      const cls = Array.from(cur.classList || []).filter((c) => /^[a-zA-Z][\w-]*$/.test(c)).slice(0, 2);
      if (cls.length) seg += '.' + cls.join('.');
      else {
        const sibs = cur.parentElement ? Array.from(cur.parentElement.children).filter((x) => x.tagName === cur.tagName) : [];
        if (sibs.length > 1) seg += ':nth-of-type(' + (sibs.indexOf(cur) + 1) + ')';
      }
      parts.unshift(seg);
      cur = cur.parentElement;
    }
    return parts.join(' > ').slice(0, 175);
  };
  const cleanup = () => {
    window.__velaZapActive = false;
    if (last) { last.style.outline = ''; last = null; }
    ov.remove();
    document.removeEventListener('mousemove', onMove, true);
    document.removeEventListener('click', onClick, true);
    document.removeEventListener('keydown', onKey, true);
  };
  const onMove = (e) => {
    if (last) last.style.outline = '';
    if (e.target && e.target !== document.body && e.target !== document.documentElement) {
      last = e.target;
      last.style.outline = '2px solid #ff4b0a';
    }
  };
  const onClick = (e) => {
    e.preventDefault();
    e.stopPropagation();
    if (e.target && e.target !== document.body && e.target !== document.documentElement) {
      const sel = cssPath(e.target);
      e.target.style.setProperty('display', 'none', 'important');
      if (sel) {
        try {
          if (window.ipc && typeof window.ipc.postMessage === 'function') {
            window.ipc.postMessage(JSON.stringify({ vela_internal: 'zap_selector', selector: sel }));
          } else if (typeof window.__velaReportZap === 'function') {
            window.__velaReportZap(sel);
          }
        } catch {}
      }
    }
    cleanup();
  };
  const onKey = (e) => { if (e.key === 'Escape') cleanup(); };
  document.addEventListener('mousemove', onMove, true);
  document.addEventListener('click', onClick, true);
  document.addEventListener('keydown', onKey, true);
})();"#;
                    self.eval_on_tab(&tid, js);
                }
                self.broadcast_state(window);
                json!({ "ok": true })
            }
            "open_find" => {
                let _ = self.topbar_wv.focus();
                self.push_js(&self.topbar_wv, "open_find", json!({}));
                json!({ "ok": true })
            }
            "find_in_page" => {
                let q = msg.get("query").and_then(|v| v.as_str()).unwrap_or("");
                let backwards = msg.get("backwards").and_then(|v| v.as_bool()).unwrap_or(false);
                if let Some(tid) = self.active_tab_id.clone() {
                    if q.is_empty() {
                        self.push_js(&self.topbar_wv, "find_count", json!({ "current": 0, "total": 0 }));
                        return json!({ "ok": true, "total": 0 });
                    }
                    let q_json = serde_json::to_string(q).unwrap_or_else(|_| "\"\"".to_string());
                    let js = format!(
                        r#"(function(){{
  const q = {q_json};
  const ql = q.toLowerCase();
  if (window.__velaLastFindQ !== ql) {{ window.__velaLastFindQ = ql; window.__velaFindIdx = 0; }}
  let total = 0;
  try {{
    const txt = (document.body && document.body.innerText || '').toLowerCase();
    let pos = 0;
    while ((pos = txt.indexOf(ql, pos)) !== -1) {{ total++; pos += Math.max(1, ql.length); if (total >= 999) break; }}
  }} catch {{}}
  let found = false;
  try {{ found = window.find(q, false, {backwards}, true, false, false, false); }} catch {{}}
  if (total > 0) {{
    if ({backwards}) window.__velaFindIdx = ((window.__velaFindIdx || 1) - 2 + total) % total + 1;
    else window.__velaFindIdx = ((window.__velaFindIdx || 0) % total) + 1;
  }} else {{
    window.__velaFindIdx = 0;
  }}
  const cur = total > 0 ? window.__velaFindIdx : 0;
  if (window.ipc && typeof window.ipc.postMessage === 'function') {{
    try {{ window.ipc.postMessage(JSON.stringify({{ vela_internal: 'find_count', current: cur, total }})); }} catch {{}}
  }} else if (typeof window.__velaFindResult === 'function') {{
    window.__velaFindResult(cur, total);
  }}
  return found;
}})();"#
                    );
                    self.eval_on_tab(&tid, &js);
                }
                json!({ "ok": true })
            }
            "close_find" => {
                if let Some(tid) = self.active_tab_id.clone() {
                    self.eval_on_tab(&tid, "try { window.__velaLastFindQ=''; window.getSelection()?.removeAllRanges(); } catch {}");
                }
                json!({ "ok": true })
            }
            "toggle_reader_mode" => {
                if let Some(tid) = self.active_tab_id.clone() {
                    let default_tone = match self.settings.theme.as_str() {
                        "warm-paper" | "light" => "light",
                        _ => "dark",
                    };
                    let js = format!(r#"(function(){{
  const existing = document.getElementById('vela-reader-overlay');
  if (existing) {{ existing.remove(); document.body.style.overflow = ''; return; }}
  const src = (document.querySelector('article, main, [role="main"]') || document.body).cloneNode(true);
  src.querySelectorAll('script,style,iframe,nav,aside,footer,form,svg,button,[role="banner"],[role="navigation"]').forEach(n => n.remove());
  src.querySelectorAll('*').forEach(el => {{
    for (const a of Array.from(el.attributes || [])) {{
      if (a.name.startsWith('on') || (a.name === 'href' && /^\s*javascript:/i.test(a.value))) el.removeAttribute(a.name);
      else if (a.name === 'style' || a.name === 'class') el.removeAttribute(a.name);
    }}
  }});
  const tones = {{
    dark: {{ bg: '#171614', fg: '#f6f1e7', muted: 'rgba(246,241,231,.16)', link: '#ff8250' }},
    sepia: {{ bg: '#f4ecd8', fg: '#2b2114', muted: 'rgba(43,33,20,.16)', link: '#8b4513' }},
    light: {{ bg: '#fffdf9', fg: '#1a202c', muted: 'rgba(26,32,44,.14)', link: '#2d4ad4' }},
  }};
  let tone = '{default_tone}', fsize = 18, serif = false, wide = false;
  const ov = document.createElement('div');
  ov.id = 'vela-reader-overlay';
  const inner = document.createElement('div');
  const styleEl = document.createElement('style');
  const apply = () => {{
    const t = tones[tone] || tones.dark;
    ov.style.cssText = 'position:fixed;inset:0;z-index:2147483646;overflow-y:auto;padding:36px 24px 80px;background:'+t.bg+';color:'+t.fg+';font:400 '+fsize+'px/1.68 '+(serif?'Georgia,serif':'system-ui,-apple-system,sans-serif')+';';
    inner.style.cssText = 'max-width:'+(wide?'920px':'700px')+';margin:0 auto;';
    styleEl.textContent = '#vela-reader-overlay a{{color:'+t.link+';}} #vela-reader-overlay img{{max-width:100%;height:auto;border-radius:8px;}} #vela-reader-overlay pre,#vela-reader-overlay code{{background:'+t.muted+';border-radius:4px;padding:1px 5px;font-family:ui-monospace,monospace;font-size:0.9em;}} #vela-reader-overlay pre{{padding:12px;overflow-x:auto;}} #vela-reader-overlay h1,#vela-reader-overlay h2,#vela-reader-overlay h3{{line-height:1.25;margin-top:1.3em;}} #vela-reader-overlay blockquote{{border-left:3px solid '+t.link+';margin:1em 0;padding:4px 14px;opacity:0.88;}}';
  }};
  const bar = document.createElement('div');
  bar.style.cssText = 'display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;margin-bottom:22px;padding-bottom:12px;border-bottom:1px solid rgba(128,128,128,.26);';
  const h = document.createElement('h1');
  h.textContent = document.title || location.hostname;
  h.style.cssText = 'font-size:24px;font-weight:800;margin:0;line-height:1.2;flex:1;min-width:200px;';
  const ctrls = document.createElement('div');
  ctrls.style.cssText = 'display:flex;gap:6px;flex-wrap:wrap;';
  const mkBtn = (lbl, fn) => {{ const b = document.createElement('button'); b.textContent = lbl; b.style.cssText='padding:5px 10px;border-radius:6px;border:1px solid rgba(128,128,128,.35);background:transparent;color:inherit;cursor:pointer;font-size:12px;font-weight:700;'; b.onclick = fn; return b; }};
  ctrls.appendChild(mkBtn('A-', () => {{ fsize = Math.max(14, fsize - 2); apply(); }}));
  ctrls.appendChild(mkBtn('A+', () => {{ fsize = Math.min(28, fsize + 2); apply(); }}));
  ctrls.appendChild(mkBtn('Font', () => {{ serif = !serif; apply(); }}));
  ctrls.appendChild(mkBtn('Width', () => {{ wide = !wide; apply(); }}));
  ctrls.appendChild(mkBtn('Theme', () => {{ tone = tone==='dark'?'sepia':tone==='sepia'?'light':'dark'; apply(); }}));
  const closeFn = () => {{ ov.remove(); document.body.style.overflow = ''; document.removeEventListener('keydown', onEsc); }};
  const onEsc = (e) => {{ if (e.key === 'Escape') closeFn(); }};
  document.addEventListener('keydown', onEsc);
  ctrls.appendChild(mkBtn('Exit', closeFn));
  bar.appendChild(h); bar.appendChild(ctrls);
  inner.appendChild(styleEl); inner.appendChild(bar); inner.appendChild(src);
  ov.appendChild(inner);
  apply();
  document.body.style.overflow = 'hidden';
  document.documentElement.appendChild(ov);
}})();"#);
                    self.eval_on_tab(&tid, &js);
                }
                json!({ "ok": true })
            }
            "toggle_mute_tab" => {
                if let Some(tid) = msg.get("tab_id").and_then(|v| v.as_str()) {
                    if let Some(wv) = self.chrome_tabs.get(tid) {
                        let (_, currently_muted) = platform::webview_audio_state(wv);
                        let next = !currently_muted;
                        platform::webview_set_muted(wv, next);
                        if next {
                            self.muted_tab_ids.insert(tid.to_string());
                        } else {
                            self.muted_tab_ids.remove(tid);
                        }
                        self.broadcast_state(window);
                        return json!({ "ok": true, "muted": next });
                    } else if self.tabs.iter().any(|t| t.id == tid && t.engine == CoreEngine::Firefox) {
                        let next = !self.muted_tab_ids.contains(tid);
                        if next {
                            self.muted_tab_ids.insert(tid.to_string());
                        } else {
                            self.muted_tab_ids.remove(tid);
                        }
                        let js = format!("document.querySelectorAll('audio,video').forEach(m=>{{m.muted={next};}});");
                        self.eval_on_tab(tid, &js);
                        self.broadcast_state(window);
                        return json!({ "ok": true, "muted": next });
                    }
                }
                json!({ "ok": false })
            }
            "update_filter_lists" => {
                let filters_dir = self.data_dir.join("filters");
                match TrackerBlocker::update_filter_lists(&filters_dir) {
                    Ok(added) => {
                        let total = self.blocker.load_filter_dir(&filters_dir);
                        self.push_overlay_js( "toast", json!({ "message": format!("Updated filter lists: {added} domains ({total} active)") }));
                        self.broadcast_state(window);
                        json!({ "ok": true, "added": added, "filter_rule_count": total })
                    }
                    Err(e) => {
                        self.push_overlay_js( "toast", json!({ "message": e }));
                        json!({ "ok": false, "error": e })
                    }
                }
            }
            "check_for_updates" => {
                let p = self.proxy.clone();
                std::thread::spawn(move || {
                    let res = vela_core::updater::check_latest_release(env!("CARGO_PKG_VERSION"));
                    let _ = p.send_event(UserEvent::UpdateCheckFinished(res));
                });
                json!({ "ok": true, "checking": true })
            }
            "toggle_adblock" => {
                self.settings.adblock_enabled = !self.settings.adblock_enabled;
                self.blocker.set_enabled(self.settings.adblock_enabled);
                let _ = self.db.save_settings(&self.settings);
                self.broadcast_state(window);
                json!({ "ok": true, "enabled": self.settings.adblock_enabled })
            }
            "migration_detect" => {
                let profiles = MigrationOrchestrator::detect_profiles();
                self.push_overlay_js( "migration_profiles", json!({ "profiles": profiles }));
                json!({ "ok": true, "profiles": profiles })
            }
            "migration_preview" => {
                let path = msg.get("profile_path").and_then(|v| v.as_str()).unwrap_or("");
                let prof = MigrationOrchestrator::detect_profiles()
                    .into_iter()
                    .find(|p| p.profile_path == path)
                    .or_else(|| MigrationOrchestrator::detect_custom_profile(Path::new(path)));
                let Some(prof) = prof else { return json!({ "ok": false, "error": "Profile not found" }); };
                let preview = MigrationOrchestrator::preview(&prof);
                self.push_overlay_js( "migration_preview", json!({ "preview": preview }));
                json!({ "ok": true, "preview": preview })
            }
            "migration_run" => {
                let Ok(opts) = serde_json::from_value::<MigrationOptions>(msg.clone()) else {
                    return json!({ "ok": false, "error": "Invalid migration options" });
                };
                let ff_dir = self.firefox.firefox_profile_dir();
                let res = MigrationOrchestrator::import_profile(&self.db, &opts, Some(&ff_dir));
                self.spaces = self.db.list_spaces().unwrap_or_default();
                self.folders = self.db.list_folders().unwrap_or_default();
                self.tabs = self.db.list_tabs().unwrap_or_default();
                if !res.exported_cookies_for_cores.is_empty() && self.firefox.is_running() {
                    self.firefox.import_cookies(&res.exported_cookies_for_cores);
                }
                let mut ui_res = serde_json::to_value(&res).unwrap_or_else(|_| json!({}));
                if let Some(obj) = ui_res.as_object_mut() { obj.remove("exported_cookies_for_cores"); }
                self.push_overlay_js( "migration_done", json!({ "result": ui_res }));
                self.broadcast_state(window);
                json!({ "ok": res.success, "result": ui_res })
            }
            "migration_import_file" => {
                let fpath = msg.get("file_path").and_then(|v| v.as_str()).unwrap_or("");
                let kind = msg.get("kind").and_then(|v| v.as_str()).unwrap_or("bookmarks_html");
                let res = MigrationOrchestrator::import_universal_file(&self.db, Path::new(fpath), kind);
                let mut ui_res = serde_json::to_value(&res).unwrap_or_else(|_| json!({}));
                if let Some(obj) = ui_res.as_object_mut() { obj.remove("exported_cookies_for_cores"); }
                self.push_overlay_js( "migration_done", json!({ "result": ui_res }));
                self.broadcast_state(window);
                json!({ "ok": res.success, "result": ui_res })
            }
            "migration_undo" => {
                match VelaDatabase::restore_migration_backup(&self.data_dir) {
                    Ok(restored) => {
                        self.db = restored;
                        self.spaces = self.db.list_spaces().unwrap_or_default();
                        self.folders = self.db.list_folders().unwrap_or_default();
                        self.tabs = self.db.list_tabs().unwrap_or_default();
                        self.chrome_tabs.clear();
                        self.firefox.shutdown();
                        self.broadcast_state(window);
                        self.push_overlay_js( "toast", json!({ "message": "Migration rolled back" }));
                        json!({ "ok": true })
                    }
                    Err(e) => json!({ "ok": false, "error": e.to_string() }),
                }
            }
            "get_history" => {
                let q = msg.get("query").and_then(|v| v.as_str()).unwrap_or("");
                let items = self.db.list_history(q, 200).unwrap_or_default();
                self.push_overlay_js( "history_data", json!({ "items": items }));
                json!({ "ok": true, "items": items })
            }
            "get_vault" => {
                let items = self.db.list_vault_meta().unwrap_or_default();
                self.push_overlay_js( "vault_data", json!({ "items": items }));
                json!({ "ok": true, "items": items })
            }
            "save_vault_login" => {
                let origin = msg.get("origin_url").and_then(|v| v.as_str()).unwrap_or("").trim();
                let user = msg.get("username").and_then(|v| v.as_str()).unwrap_or("").trim();
                let pw = msg.get("password").and_then(|v| v.as_str()).unwrap_or("");
                if origin.is_empty() || user.is_empty() || pw.is_empty() {
                    return json!({ "ok": false, "error": "origin, username, and password are required" });
                }
                let secret = VaultLoginSecret {
                    id: format!("login-{}", Uuid::new_v4().simple()),
                    origin_url: origin.to_string(),
                    username: user.to_string(),
                    password: pw.to_string(),
                    created_ms: Utc::now().timestamp_millis(),
                    source_browser: Some("Vela".to_string()),
                };
                let ok = self.db.save_vault_login(&secret).is_ok();
                let items = self.db.list_vault_meta().unwrap_or_default();
                self.push_overlay_js( "vault_data", json!({ "items": items }));
                if ok {
                    self.push_overlay_js( "toast", json!({ "message": "Login saved (encrypted)" }));
                }
                json!({ "ok": ok, "id": secret.id, "items": items })
            }
            "copy_vault_password" => {
                if let Some(id) = msg.get("id").and_then(|v| v.as_str())
                    && let Ok(Some(pw)) = self.db.reveal_vault_password(id)
                {
                    copy_to_clipboard(&pw);
                    self.push_overlay_js( "toast", json!({ "message": "Password copied to clipboard" }));
                    return json!({ "ok": true });
                }
                json!({ "ok": false })
            }
            "delete_vault_login" => {
                if let Some(id) = msg.get("id").and_then(|v| v.as_str()) {
                    let _ = self.db.delete_vault_login(id);
                }
                let items = self.db.list_vault_meta().unwrap_or_default();
                self.push_overlay_js( "vault_data", json!({ "items": items }));
                json!({ "ok": true, "items": items })
            }
            "get_bookmarks" => {
                let q = msg.get("query").and_then(|v| v.as_str()).unwrap_or("");
                let items = self.db.list_bookmarks(q, 200).unwrap_or_default();
                self.push_overlay_js( "bookmarks_data", json!({ "items": items }));
                json!({ "ok": true, "items": items })
            }
            "get_extensions" => {
                let items = self.db.list_extensions().unwrap_or_default();
                self.push_overlay_js( "extensions_data", json!({ "items": items }));
                json!({ "ok": true, "items": items })
            }
            _ => json!({ "ok": false, "error": format!("unknown action: {action}") }),
        }
    }
}

fn main() {
    let cli = parse_cli();
    if !cli.no_single_instance && try_forward_to_existing_instance(&cli.data_dir, &cli.open_urls, &cli.mini_url) {
        return;
    }
    let rt = Arc::new(Runtime::new().expect("tokio runtime"));
    let db = VelaDatabase::open(&cli.data_dir).expect("open VelaDatabase");
    let settings = db.load_settings().unwrap_or_default();
    let blocker = Arc::new(TrackerBlocker::new(settings.adblock_enabled));
    if let Ok(al) = db.load_allowlist() {
        blocker.set_allowlist(al);
    }
    let _ = blocker.load_filter_dir(&cli.data_dir.join("filters"));

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let init_w = settings.window_width.clamp(640, 3840) as f64;
    let init_h = settings.window_height.clamp(480, 2160) as f64;
    let init_sb_w = settings.sidebar_width.clamp(200, 360);
    let init_sb_collapsed = settings.sidebar_collapsed;

    let mut win_builder = WindowBuilder::new()
        .with_title("Vela")
        .with_decorations(false)
        .with_inner_size(LogicalSize::new(init_w, init_h))
        .with_min_inner_size(LogicalSize::new(400.0, 480.0));
    if let (Some(wx), Some(wy)) = (settings.window_x, settings.window_y)
        && wx >= -2000 && wx <= 8000 && wy >= -100 && wy <= 4000
    {
        win_builder = win_builder.with_position(LogicalPosition::new(wx as f64, wy as f64));
    }
    let window = win_builder.build(&event_loop).expect("main window");
    if settings.window_maximized {
        window.set_maximized(true);
    }
    platform::apply_rounded_corners(window_raw_handle_isize(&window));

    let fullscreen_flag = Arc::new(AtomicBool::new(false));
    let custom_shortcuts = Arc::new(Mutex::new(settings.shortcuts.clone()));
    let perm_map: HashMap<(String, String), String> = db
        .list_permissions(None)
        .unwrap_or_default()
        .into_iter()
        .map(|p| ((p.origin, p.permission), p.setting))
        .collect();
    let perm_cache = Arc::new(Mutex::new(perm_map));

    #[cfg(target_os = "linux")]
    let gtk_fixed = {
        use gtk::prelude::*;
        use tao::platform::unix::WindowExtUnix;
        let fixed = gtk::Fixed::new();
        let vbox = window.default_vbox().expect("gtk default vbox");
        vbox.pack_start(&fixed, true, true, 0);
        fixed.show_all();
        fixed
    };

    let webview_data_dir = cli.data_dir.join("profiles").join("chrome-core");
    let _ = std::fs::create_dir_all(&webview_data_dir);
    let mut web_context = WebContext::new(Some(webview_data_dir));

    let proxy_sb = proxy.clone();
    let sidebar_wv = build_styled_webview(
        WebViewBuilder::new_with_web_context(&mut web_context)
            .with_custom_protocol("vela".into(), make_protocol_handler())
            .with_url("vela://localhost/sidebar.html")
            .with_ipc_handler(move |req| {
                let _ = proxy_sb.send_event(UserEvent::Ipc { source: "sidebar".into(), raw: req.body().clone() });
            }),
        &window,
        #[cfg(target_os = "linux")]
        &gtk_fixed,
        Rect { position: LogicalPosition::new(0, 0).into(), size: LogicalSize::new(256, 820).into() },
    )
    .expect("sidebar webview");

    let p_sb_sc = proxy.clone();
    platform::webview_attach_accelerators(
        &sidebar_wv,
        fullscreen_flag.clone(),
        custom_shortcuts.clone(),
        move |cmd| {
            let _ = p_sb_sc.send_event(UserEvent::Shortcut(cmd.to_string()));
        },
    );

    let proxy_tb = proxy.clone();
    let topbar_wv = build_styled_webview(
        WebViewBuilder::new_with_web_context(&mut web_context)
            .with_custom_protocol("vela".into(), make_protocol_handler())
            .with_url("vela://localhost/topbar.html")
            .with_ipc_handler(move |req| {
                let _ = proxy_tb.send_event(UserEvent::Ipc { source: "topbar".into(), raw: req.body().clone() });
            }),
        &window,
        #[cfg(target_os = "linux")]
        &gtk_fixed,
        Rect { position: LogicalPosition::new(256, 0).into(), size: LogicalSize::new(1024, TOPBAR_H).into() },
    )
    .expect("topbar webview");

    let p_tb_sc = proxy.clone();
    platform::webview_attach_accelerators(
        &topbar_wv,
        fullscreen_flag.clone(),
        custom_shortcuts.clone(),
        move |cmd| {
            let _ = p_tb_sc.send_event(UserEvent::Shortcut(cmd.to_string()));
        },
    );

    let spaces = db.list_spaces().unwrap_or_default();
    let folders = db.list_folders().unwrap_or_default();
    let tabs = db.list_tabs().unwrap_or_default();
    let custom_themes = db.list_custom_themes().unwrap_or_default();
    let domain_routes = db.list_domain_routes().unwrap_or_default();
    let site_prefs = db.list_site_prefs().unwrap_or_default();
    let onboarding_completed = match db.get_setting_raw("onboarding_completed").ok().flatten().as_deref() {
        Some("true") | Some("1") => true,
        Some("false") | Some("0") => false,
        _ => {
            let returning = !db.list_history("", 1).unwrap_or_default().is_empty();
            if returning {
                let _ = db.set_setting_raw("onboarding_completed", "true");
            }
            returning
        }
    };
    let initial_overlay = if onboarding_completed {
        "home".to_string()
    } else {
        "welcome".to_string()
    };
    let active_space_id = db
        .get_setting_raw("active_space_id")
        .ok()
        .flatten()
        .or_else(|| spaces.first().map(|s| s.id.clone()))
        .unwrap_or_else(|| "space-personal".to_string());
    let ff_bin = detect_firefox_binary();
    let chrome_ok = cfg!(target_os = "windows") || detect_chromium_binary().is_some();

    let telemetry = SharedTelemetry::default();
    if let Some(port) = cli.automation_port {
        let _ = automation::start_automation_server(port, proxy.clone(), telemetry.clone());
    }

    let mcp_handle = if settings.mcp_enabled {
        start_mcp_server(settings.mcp_port, proxy.clone(), telemetry.clone()).ok()
    } else {
        None
    };

    let proxy_trim = proxy.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(2200));
        let _ = proxy_trim.send_event(UserEvent::StartupTrim);
    });

    let proxy_tick = proxy.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(5));
        if proxy_tick.send_event(UserEvent::Tick).is_err() {
            break;
        }
    });

    let mut chrome_pids = HashSet::new();
    if let Some(pid) = platform::webview_browser_pid(&sidebar_wv) {
        chrome_pids.insert(pid);
    }

    let mut firefox = FirefoxCoreHost::new(rt, cli.data_dir.clone());
    let proxy_ff_ch = proxy.clone();
    firefox.set_channel_callback(Arc::new(move |channel, payload| {
        let _ = proxy_ff_ch.send_event(UserEvent::FirefoxChannelMsg { channel, payload });
    }));

    let instance_port_file = if !cli.no_single_instance {
        start_single_instance_listener(&cli.data_dir, proxy.clone())
    } else {
        None
    };

    let prev_non_private_space_id = active_space_id.clone();

    let mut state = VelaState {
        data_dir: cli.data_dir.clone(),
        db,
        blocker,
        firefox,
        web_context,
        sidebar_wv,
        topbar_wv,
        notes_wv: None,
        overlay_wv: None,
        cmd_panel: None,
        peek_win: None,
        mini_win: None,
        chrome_tabs: HashMap::new(),
        chrome_pids,
        spaces,
        folders,
        tabs,
        active_space_id,
        active_tab_id: None,
        split: SplitViewState::default(),
        settings,
        ram: RamSnapshot::default(),
        ram_peak_mb: 0.0,
        sidebar_width: init_sb_w,
        sidebar_collapsed: init_sb_collapsed,
        notes_open: false,
        overlay_view: Some(initial_overlay),
        onboarding_completed,
        cmd_visible: false,
        cmd_opened_at: None,
        last_cleared_today: Vec::new(),
        closed_tabs_stack: Vec::new(),
        telemetry,
        proxy,
        firefox_available: ff_bin.is_some(),
        firefox_path: ff_bin.map(|p| p.to_string_lossy().to_string()),
        chrome_available: chrome_ok,
        last_ff_poll_ms: 0,
        last_archive_ms: Utc::now().timestamp_millis(),
        custom_themes,
        active_folder_color: None,
        space_last_tab: HashMap::new(),
        domain_routes,
        site_prefs,
        muted_tab_ids: HashSet::new(),
        downloads: Vec::new(),
        zap_armed_tab_id: None,
        clip_armed_tab_id: None,
        clip_mode: "raw".to_string(),
        is_fullscreen: false,
        html_fullscreen: false,
        fullscreen_flag,
        custom_shortcuts,
        perm_cache,
        pending_autofill: None,
        pending_save_login: None,
        parity_report: None,
        focus_mode: false,
        pending_auto_heal: None,
        omni_popup_open: false,
        last_geom_save: std::time::Instant::now(),
        instance_port_file,
        prev_non_private_space_id,
        mcp_handle,
    };

    state.apply_theme_to_window(&window);
    state.layout_viewports(&window, #[cfg(target_os = "linux")] &gtk_fixed);
    state.refresh_ram();
    state.broadcast_state(&window);

    let pending_mini = cli.mini_url;
    let pending_open_urls = cli.open_urls;
    let mut mini_opened = false;
    let mut startup_urls_opened = false;

    event_loop.run(move |event, elwt, control_flow| {
        *control_flow = ControlFlow::Wait;
        if !mini_opened && let Some(ref u) = pending_mini {
            mini_opened = true;
            let _ = state.open_float_window(false, u, state.settings.default_engine, elwt, &window);
        }
        if !startup_urls_opened && !pending_open_urls.is_empty() {
            startup_urls_opened = true;
            for u in &pending_open_urls {
                let _ = state.create_tab(u, None, TabGroupKind::Today, &window, #[cfg(target_os = "linux")] &gtk_fixed);
            }
        }
        match event {
            Event::WindowEvent { window_id, event: WindowEvent::CloseRequested, .. } => {
                if window_id == window.id() {
                    state.persist_window_geometry(&window);
                    if let Some(ref pf) = state.instance_port_file {
                        let _ = std::fs::remove_file(pf);
                    }
                    state.firefox.shutdown();
                    state.chrome_tabs.clear();
                    *control_flow = ControlFlow::Exit;
                } else if state.cmd_panel.as_ref().is_some_and(|(w, _)| w.id() == window_id) {
                    state.toggle_command_bar(&window, false, None);
                } else if state.peek_win.as_ref().is_some_and(|p| p.window.id() == window_id) {
                    state.peek_win = None;
                    state.broadcast_state(&window);
                } else if state.mini_win.as_ref().is_some_and(|m| m.window.id() == window_id) {
                    state.mini_win = None;
                    state.broadcast_state(&window);
                }
            }
            Event::WindowEvent { window_id, event: WindowEvent::Resized(_), .. }
            | Event::WindowEvent { window_id, event: WindowEvent::Moved(_), .. } => {
                if window_id == window.id() {
                    state.layout_viewports(&window, #[cfg(target_os = "linux")] &gtk_fixed);
                    if state.last_geom_save.elapsed() > Duration::from_millis(1200) {
                        state.last_geom_save = std::time::Instant::now();
                        state.persist_window_geometry(&window);
                    }
                }
            }
            Event::WindowEvent { window_id, event: WindowEvent::Focused(false), .. } => {
                if state.cmd_panel.as_ref().is_some_and(|(w, _)| w.id() == window_id)
                    && state.cmd_visible
                    && state.cmd_opened_at.is_none_or(|t| t.elapsed() > Duration::from_millis(500))
                {
                    state.toggle_command_bar(&window, false, None);
                }
            }
            Event::UserEvent(UserEvent::Ipc { raw, .. }) => {
                if let Ok(val) = serde_json::from_str::<Value>(&raw)
                    && let Some(action) = val.get("action").and_then(|v| v.as_str())
                {
                    let _ = state.handle_action(action, &val, &window, elwt, #[cfg(target_os = "linux")] &gtk_fixed);
                }
            }
            Event::UserEvent(UserEvent::TabTitle { tab_id, title }) => {
                if let Some(t) = state.tabs.iter_mut().find(|x| x.id == tab_id) && !title.is_empty() && t.title != title {
                    t.title = title;
                    if t.space_id != PRIVATE_SPACE_ID {
                        let _ = state.db.upsert_tab(t);
                    }
                    state.broadcast_state(&window);
                }
            }
            Event::UserEvent(UserEvent::TabNavigated { tab_id, url }) => {
                if let Some(t) = state.tabs.iter_mut().find(|x| x.id == tab_id) {
                    let is_priv = t.space_id == PRIVATE_SPACE_ID;
                    let old_host = normalize_host(&t.url);
                    let new_host = normalize_host(&url);
                    t.url = url.clone();
                    if (!new_host.is_empty() && !old_host.is_empty() && new_host != old_host)
                        || t.title.is_empty()
                        || t.title == "New Tab"
                    {
                        if !new_host.is_empty() {
                            t.title = new_host;
                        }
                    }
                    t.last_active_ms = Utc::now().timestamp_millis();
                    if !is_priv {
                        let _ = state.db.upsert_tab(t);
                        let _ = state.db.record_visit(&url, &t.title, None, None);
                    }
                    state.broadcast_state(&window);
                }
            }
            Event::UserEvent(UserEvent::OpenUrlInNewTab(url)) => {
                let _ = state.create_tab(&url, None, TabGroupKind::Today, &window, #[cfg(target_os = "linux")] &gtk_fixed);
            }
            Event::UserEvent(UserEvent::PeekUrl { url, engine }) => {
                state.peek_win = None;
                let _ = state.open_float_window(true, &url, engine, elwt, &window);
            }
            Event::UserEvent(UserEvent::ClipNoteCaptured { tab_id, title, url, excerpt }) => {
                if state.clip_armed_tab_id.as_deref() == Some(tab_id.as_str()) {
                    state.clip_armed_tab_id = None;
                    let mode = std::mem::replace(&mut state.clip_mode, "raw".to_string());
                    let target_space = if state.active_space_id == PRIVATE_SPACE_ID {
                        state.prev_non_private_space_id.clone()
                    } else {
                        state.active_space_id.clone()
                    };
                    if mode == "raw" {
                        let note = NoteEntry {
                            id: format!("note-{}", Uuid::new_v4()),
                            space_id: target_space,
                            tab_id: Some(tab_id),
                            title,
                            content: format!("{url}\n\n{excerpt}"),
                            updated_ms: Utc::now().timestamp_millis(),
                        };
                        let _ = state.db.upsert_note(&note);
                        if !state.notes_open {
                            let _ = state.handle_action("toggle_notes", &json!({}), &window, elwt, #[cfg(target_os = "linux")] &gtk_fixed);
                        } else if let Some(ref nw) = state.notes_wv {
                            let items = state.db.list_notes(&state.active_space_id).unwrap_or_default();
                            state.push_js(nw, "notes_data", json!({ "items": items }));
                        }
                        state.push_js(&state.sidebar_wv, "toast", json!({ "message": "Clipped page to encrypted Note" }));
                    } else if state.settings.distiller_enabled && state.settings.distiller_provider != "offline" {
                        let provider = state.settings.distiller_provider.clone();
                        let endpoint = state.settings.distiller_endpoint.clone();
                        let model = state.settings.distiller_model.clone();
                        let api_key = state.db.get_distiller_api_key().ok().flatten();
                        let p_done = state.proxy.clone();
                        let tid_opt = Some(tab_id);
                        std::thread::spawn(move || {
                            let distilled = run_external_distiller(&provider, &endpoint, &model, api_key.as_deref(), &title, &url, &excerpt, &mode)
                                .unwrap_or_else(|| vela_core::distill_text_offline(&title, &url, &excerpt, &mode));
                            let _ = p_done.send_event(UserEvent::DistilledNoteReady {
                                space_id: target_space,
                                tab_id: tid_opt,
                                title: format!("Summary: {title}"),
                                content: distilled,
                            });
                        });
                    } else {
                        let distilled = vela_core::distill_text_offline(&title, &url, &excerpt, &mode);
                        let _ = state.proxy.send_event(UserEvent::DistilledNoteReady {
                            space_id: target_space,
                            tab_id: Some(tab_id),
                            title: format!("Summary: {title}"),
                            content: distilled,
                        });
                    }
                }
            }
            Event::UserEvent(UserEvent::DistilledNoteReady { space_id, tab_id, title, content }) => {
                let note = NoteEntry {
                    id: format!("note-{}", Uuid::new_v4()),
                    space_id,
                    tab_id,
                    title,
                    content,
                    updated_ms: Utc::now().timestamp_millis(),
                };
                let _ = state.db.upsert_note(&note);
                if !state.notes_open {
                    let _ = state.handle_action("toggle_notes", &json!({}), &window, elwt, #[cfg(target_os = "linux")] &gtk_fixed);
                } else if let Some(ref nw) = state.notes_wv {
                    let items = state.db.list_notes(&state.active_space_id).unwrap_or_default();
                    state.push_js(nw, "notes_data", json!({ "items": items }));
                }
                state.push_js(&state.sidebar_wv, "toast", json!({ "message": "Distilled page into encrypted Note" }));
            }
            Event::UserEvent(UserEvent::ExternalOpen { urls, mini_url }) => {
                platform::focus_window_native(window_raw_handle_isize(&window));
                if let Some(mu) = mini_url {
                    let _ = state.open_float_window(false, &mu, state.settings.default_engine, elwt, &window);
                }
                for u in urls {
                    let _ = state.create_tab(&u, None, TabGroupKind::Today, &window, #[cfg(target_os = "linux")] &gtk_fixed);
                }
            }
            Event::UserEvent(UserEvent::HtmlFullscreenChanged { fullscreen, .. }) => {
                state.html_fullscreen = fullscreen;
                state.fullscreen_flag.store(fullscreen || state.is_fullscreen, Ordering::Relaxed);
                window.set_fullscreen(if fullscreen || state.is_fullscreen {
                    Some(tao::window::Fullscreen::Borderless(None))
                } else {
                    None
                });
                state.layout_viewports(&window, #[cfg(target_os = "linux")] &gtk_fixed);
                state.broadcast_state(&window);
            }
            Event::UserEvent(UserEvent::FindCount { current, total, .. }) => {
                state.push_js(&state.topbar_wv, "find_count", json!({ "current": current, "total": total }));
            }
            Event::UserEvent(UserEvent::LoginFormDetected { tab_id, origin }) => {
                if state.active_space_id != PRIVATE_SPACE_ID {
                    let host = normalize_host(&origin);
                    let matches = state.db.list_vault_for_origin(&host).unwrap_or_default();
                    if !matches.is_empty() {
                        state.pending_autofill = Some(PendingAutofill {
                            tab_id,
                            host,
                            logins: matches,
                        });
                        state.broadcast_state(&window);
                    }
                }
            }
            Event::UserEvent(UserEvent::LoginSubmitted { tab_id, origin, username, password }) => {
                if state.active_space_id != PRIVATE_SPACE_ID && !password.is_empty() {
                    let host = normalize_host(&origin);
                    if !host.is_empty() {
                        let existing = state.db.list_vault_for_origin(&host).unwrap_or_default();
                        let already_same = existing.iter().any(|m| {
                            m.username == username
                                && state.db.reveal_vault_password(&m.id).ok().flatten().as_deref() == Some(password.as_str())
                        });
                        if !already_same {
                            state.pending_save_login = Some((
                                PendingSaveLoginMeta { tab_id, host, origin_url: origin, username },
                                password,
                                std::time::Instant::now(),
                            ));
                            state.broadcast_state(&window);
                        }
                    }
                }
            }
            Event::UserEvent(UserEvent::ParitySample { metrics }) => {
                let mut rep = state.parity_report.take().unwrap_or_else(|| ParityReport {
                    timestamp_ms: Utc::now().timestamp_millis(),
                    chrome: None,
                    firefox: None,
                });
                rep.timestamp_ms = Utc::now().timestamp_millis();
                match metrics.engine {
                    CoreEngine::Chrome => rep.chrome = Some(metrics),
                    CoreEngine::Firefox => rep.firefox = Some(metrics),
                }
                state.parity_report = Some(rep);
                state.broadcast_state(&window);
            }
            Event::UserEvent(UserEvent::PageBroken { tab_id, url, errors }) => {
                if state.settings.auto_heal_enabled && state.firefox_available
                    && let Some(t) = state.tabs.iter().find(|x| x.id == tab_id)
                {
                    let host = normalize_host(&url);
                    state.pending_auto_heal = Some(PendingAutoHeal {
                        tab_id,
                        host: if host.is_empty() { url } else { host },
                        current_engine: t.engine,
                        target_engine: t.engine.toggle(),
                        errors,
                    });
                    state.broadcast_state(&window);
                }
            }
            Event::UserEvent(UserEvent::LinkToRight { url }) => {
                if state.split.active {
                    if let Some(sec_id) = state.split.secondary_tab_id.clone() {
                        let _ = state.handle_action(
                            "navigate",
                            &json!({ "tab_id": sec_id, "url": url }),
                            &window,
                            elwt,
                            #[cfg(target_os = "linux")] &gtk_fixed,
                        );
                    }
                }
            }
            Event::UserEvent(UserEvent::TrackerBlocked { page_host, tracker_host }) => {
                state.blocker.record_blocked_for_site(&page_host, &tracker_host);
            }
            Event::UserEvent(UserEvent::UpdateCheckFinished(res)) => {
                let payload = serde_json::to_value(&res).unwrap_or_else(|_| json!({}));
                state.push_overlay_js("update_status", payload);
                state.push_js(&state.sidebar_wv, "toast", json!({ "message": res.message }));
            }
            Event::UserEvent(UserEvent::WebContextMenu(action)) => {
                match action {
                    platform::ContextMenuAction::OpenLinkInFirefox(u) => {
                        let _ = state.create_tab(&u, Some(CoreEngine::Firefox), TabGroupKind::Today, &window, #[cfg(target_os = "linux")] &gtk_fixed);
                    }
                    platform::ContextMenuAction::OpenLinkInPeek(u) => {
                        state.peek_win = None;
                        let eng = state.settings.default_engine;
                        let _ = state.open_float_window(true, &u, eng, elwt, &window);
                    }
                    platform::ContextMenuAction::OpenLinkInSpace { url, space_id } => {
                        let _ = state.handle_action("switch_space", &json!({ "space_id": space_id }), &window, elwt, #[cfg(target_os = "linux")] &gtk_fixed);
                        let _ = state.create_tab(&url, None, TabGroupKind::Today, &window, #[cfg(target_os = "linux")] &gtk_fixed);
                    }
                    platform::ContextMenuAction::ClipSelectionToNote { selection, page_url } => {
                        let sp = if state.active_space_id == PRIVATE_SPACE_ID {
                            state.prev_non_private_space_id.clone()
                        } else {
                            state.active_space_id.clone()
                        };
                        let host = normalize_host(&page_url);
                        let title = if host.is_empty() { "Clipped Selection".to_string() } else { format!("Clip from {host}") };
                        let _ = state.proxy.send_event(UserEvent::DistilledNoteReady {
                            space_id: sp,
                            tab_id: state.active_tab_id.clone(),
                            title,
                            content: format!("Source: {page_url}\n\n{selection}\n"),
                        });
                    }
                }
            }
            Event::UserEvent(UserEvent::ScrollSync { tab_id, ratio }) => {
                if state.split.active && state.split.sync_scroll {
                    let target = if state.split.primary_tab_id.as_deref() == Some(tab_id.as_str()) {
                        state.split.secondary_tab_id.clone()
                    } else if state.split.secondary_tab_id.as_deref() == Some(tab_id.as_str()) {
                        state.split.primary_tab_id.clone()
                    } else {
                        None
                    };
                    if let Some(other) = target {
                        let js = format!(
                            "(function(){{ window.__velaSyncIgnore = true; const max = Math.max(1, (document.documentElement.scrollHeight||0) - window.innerHeight); window.scrollTo(0, Math.round({ratio:.4} * max)); setTimeout(() => {{ window.__velaSyncIgnore = false; }}, 90); }})();"
                        );
                        state.eval_on_tab(&other, &js);
                    }
                }
            }
            Event::UserEvent(UserEvent::Shortcut(cmd)) => {
                state.handle_shortcut(&cmd, &window, elwt, #[cfg(target_os = "linux")] &gtk_fixed);
            }
            Event::UserEvent(UserEvent::DownloadStarted { url, filename, path }) => {
                let entry = DownloadEntry {
                    id: format!("dl-{}", Uuid::new_v4().simple()),
                    url,
                    filename: filename.clone(),
                    path,
                    status: "downloading".to_string(),
                    started_ms: Utc::now().timestamp_millis(),
                };
                state.downloads.insert(0, entry);
                state.downloads.truncate(50);
                state.push_js(&state.sidebar_wv, "toast", json!({ "message": format!("Downloading {filename}...") }));
                state.broadcast_state(&window);
            }
            Event::UserEvent(UserEvent::PageCaptured { path, title, url, attach_to_note, ok, error }) => {
                if ok {
                    let filename = std::path::Path::new(&path)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("capture.png")
                        .to_string();
                    state.downloads.insert(0, DownloadEntry {
                        id: format!("cap-{}", Uuid::new_v4().simple()),
                        url: url.clone(),
                        filename: filename.clone(),
                        path: path.clone(),
                        status: "completed".to_string(),
                        started_ms: Utc::now().timestamp_millis(),
                    });
                    state.downloads.truncate(50);
                    if attach_to_note && state.active_space_id != PRIVATE_SPACE_ID {
                        let existing = state.db.list_notes(&state.active_space_id).unwrap_or_default();
                        let line = format!("\n- [ ] Capture ({title}): {path}\n");
                        let note = if let Some(mut first) = existing.into_iter().next() {
                            first.content.push_str(&line);
                            first.updated_ms = Utc::now().timestamp_millis();
                            first
                        } else {
                            NoteEntry {
                                id: format!("note-{}", Uuid::new_v4().simple()),
                                space_id: state.active_space_id.clone(),
                                tab_id: state.active_tab_id.clone(),
                                title: format!("Captures ({})", Utc::now().format("%Y-%m-%d")),
                                content: line.trim_start().to_string(),
                                updated_ms: Utc::now().timestamp_millis(),
                            }
                        };
                        let _ = state.db.upsert_note(&note);
                        let items = state.db.list_notes(&state.active_space_id).unwrap_or_default();
                        if let Some(nw) = state.notes_wv.as_ref() {
                            state.push_js(nw, "notes_data", json!({ "items": items }));
                        }
                    }
                    state.push_js(&state.sidebar_wv, "toast", json!({ "message": format!("Saved page capture: {filename}") }));
                } else {
                    let err_msg = error.unwrap_or_else(|| "Capture failed".to_string());
                    state.push_js(&state.sidebar_wv, "toast", json!({ "message": err_msg }));
                }
                state.broadcast_state(&window);
            }
            Event::UserEvent(UserEvent::DownloadCompleted { url, path, success }) => {
                if let Some(d) = state.downloads.iter_mut().find(|x| x.url == url && x.status == "downloading") {
                    d.status = if success { "completed".to_string() } else { "failed".to_string() };
                    if let Some(p) = path {
                        d.path = p;
                    }
                }
                state.push_js(
                    &state.sidebar_wv,
                    "toast",
                    json!({ "message": if success { "Download complete" } else { "Download failed" } }),
                );
                state.broadcast_state(&window);
            }
            Event::UserEvent(UserEvent::ZapSelectorCaptured { tab_id, selector }) => {
                if state.zap_armed_tab_id.as_deref() == Some(tab_id.as_str())
                    && is_safe_zap_selector(&selector)
                {
                    state.zap_armed_tab_id = None;
                    if let Some(t) = state.tabs.iter().find(|x| x.id == tab_id) {
                        let host = normalize_host(&t.url);
                        if !host.is_empty() {
                            let mut prefs = state.site_prefs_for_host(&host);
                            if !prefs.zapped_selectors.contains(&selector) {
                                prefs.zapped_selectors.push(selector);
                                let _ = state.db.upsert_site_prefs(&prefs);
                                state.site_prefs = state.db.list_site_prefs().unwrap_or_default();
                            }
                            state.push_js(&state.sidebar_wv, "toast", json!({ "message": "Element hidden & saved for this site" }));
                            state.broadcast_state(&window);
                        }
                    }
                }
            }
            Event::UserEvent(UserEvent::FirefoxChannelMsg { payload, .. }) => {
                if let Ok(v) = serde_json::from_str::<Value>(&payload) {
                    let ctx = v.get("context").and_then(|x| x.as_str()).unwrap_or("");
                    match v.get("kind").and_then(|x| x.as_str()).unwrap_or("") {
                        "shortcut" => {
                            if let Some(cmd) = v.get("cmd").and_then(|x| x.as_str()) {
                                state.handle_shortcut(cmd, &window, elwt, #[cfg(target_os = "linux")] &gtk_fixed);
                            }
                        }
                        "zap" => {
                            if let Some(sel) = v.get("selector").and_then(|x| x.as_str())
                                && let Some(tid) = state.zap_armed_tab_id.clone()
                            {
                                let _ = state.proxy.send_event(UserEvent::ZapSelectorCaptured {
                                    tab_id: tid,
                                    selector: sel.to_string(),
                                });
                            }
                        }
                        "peek" => {
                            if let Some(u) = v.get("url").and_then(|x| x.as_str())
                                && (u.starts_with("https://") || u.starts_with("http://"))
                                && u.len() <= 2048
                            {
                                let _ = state.proxy.send_event(UserEvent::PeekUrl {
                                    url: u.to_string(),
                                    engine: CoreEngine::Firefox,
                                });
                            }
                        }
                        "clip" => {
                            if let Some(tid) = state.clip_armed_tab_id.clone() {
                                let title = v.get("title").and_then(|x| x.as_str()).unwrap_or("Clipped Page").to_string();
                                let url = v.get("url").and_then(|x| x.as_str()).unwrap_or("").to_string();
                                let excerpt = v.get("excerpt").and_then(|x| x.as_str()).unwrap_or("").chars().take(3000).collect();
                                let _ = state.proxy.send_event(UserEvent::ClipNoteCaptured {
                                    tab_id: tid,
                                    title,
                                    url,
                                    excerpt,
                                });
                            }
                        }
                        "scroll" => {
                            if let Some(ratio) = v.get("ratio").and_then(|x| x.as_f64())
                                && let Some(tid) = state.firefox.tab_id_for_context(ctx)
                            {
                                let _ = state.proxy.send_event(UserEvent::ScrollSync {
                                    tab_id: tid,
                                    ratio: ratio.clamp(0.0, 1.0),
                                });
                            }
                        }
                        "dom_loaded" => {
                            if let Some(tid) = state.firefox.tab_id_for_context(ctx) {
                                let target_url = v.get("url").and_then(|x| x.as_str()).unwrap_or("");
                                let script = state.build_combined_init_script(target_url);
                                let _ = state.firefox.eval_tab_script(&tid, &script);
                                if state.split.active && state.split.sync_scroll {
                                    let _ = state.firefox.eval_tab_script(&tid, "window.__velaSyncScroll && window.__velaSyncScroll(true);");
                                }
                            }
                        }
                        "fullscreen" => {
                            let active = v.get("active").and_then(|x| x.as_bool()).unwrap_or(false);
                            let tid = state.firefox.tab_id_for_context(ctx).unwrap_or_default();
                            let _ = state.proxy.send_event(UserEvent::HtmlFullscreenChanged {
                                tab_id: tid,
                                fullscreen: active,
                            });
                        }
                        "audio" => {
                            if let Some(tid) = state.firefox.tab_id_for_context(ctx) {
                                let playing = v.get("playing").and_then(|x| x.as_bool()).unwrap_or(false);
                                let muted = v.get("muted").and_then(|x| x.as_bool()).unwrap_or(false);
                                if let Some(t) = state.tabs.iter_mut().find(|x| x.id == tid) {
                                    let changed = t.is_playing_audio != playing || state.muted_tab_ids.contains(&tid) != muted;
                                    t.is_playing_audio = playing;
                                    if muted {
                                        state.muted_tab_ids.insert(tid);
                                    } else {
                                        state.muted_tab_ids.remove(&tid);
                                    }
                                    if changed {
                                        state.broadcast_state(&window);
                                    }
                                }
                            }
                        }
                        "find_count" => {
                            let tid = state.firefox.tab_id_for_context(ctx).unwrap_or_default();
                            let current = v.get("current").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                            let total = v.get("total").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                            let _ = state.proxy.send_event(UserEvent::FindCount { tab_id: tid, current, total });
                        }
                        "login_form" => {
                            if let Some(tid) = state.firefox.tab_id_for_context(ctx) {
                                let origin = v.get("origin").and_then(|x| x.as_str()).unwrap_or("").to_string();
                                let _ = state.proxy.send_event(UserEvent::LoginFormDetected { tab_id: tid, origin });
                            }
                        }
                        "login_submit" => {
                            if let Some(tid) = state.firefox.tab_id_for_context(ctx) {
                                let origin = v.get("origin").and_then(|x| x.as_str()).unwrap_or("").to_string();
                                let username = v.get("username").and_then(|x| x.as_str()).unwrap_or("").to_string();
                                let password = v.get("password").and_then(|x| x.as_str()).unwrap_or("").to_string();
                                if !password.is_empty() {
                                    let _ = state.proxy.send_event(UserEvent::LoginSubmitted { tab_id: tid, origin, username, password });
                                }
                            }
                        }
                        "parity" => {
                            if let Ok(metrics) = serde_json::from_value::<ParityPaneMetrics>(v.clone()) {
                                let _ = state.proxy.send_event(UserEvent::ParitySample { metrics });
                            }
                        }
                        "page_broken" => {
                            if let Some(tid) = state.firefox.tab_id_for_context(ctx) {
                                let url = v.get("origin").and_then(|x| x.as_str()).unwrap_or("").to_string();
                                let errors = v.get("errors").and_then(|x| x.as_u64()).unwrap_or(3) as u32;
                                let _ = state.proxy.send_event(UserEvent::PageBroken { tab_id: tid, url, errors });
                            }
                        }
                        "link_to_right" => {
                            if let Some(url) = v.get("url").and_then(|x| x.as_str()) {
                                let _ = state.proxy.send_event(UserEvent::LinkToRight { url: url.to_string() });
                            }
                        }
                        _ => {}
                    }
                }
            }
            Event::UserEvent(UserEvent::DockRetry) => {
                if state.firefox.is_running() {
                    let was_docked = state.firefox.dock_hwnd().is_some();
                    state.layout_viewports(&window, #[cfg(target_os = "linux")] &gtk_fixed);
                    if !was_docked && state.firefox.dock_hwnd().is_some() {
                        state.refresh_ram();
                        state.broadcast_state(&window);
                    }
                }
            }
            Event::UserEvent(UserEvent::StartupTrim) => {
                let mut trim_pids = vec![std::process::id()];
                trim_pids.extend(state.chrome_pids.iter().copied());
                ProcessMemoryInspector::trim_working_set(&ProcessMemoryInspector::collect_descendants(&trim_pids));
                state.refresh_ram();
                state.broadcast_state(&window);
            }
            Event::UserEvent(UserEvent::Automation(req)) => {
                let res = state.handle_action(&req.action, &req.payload, &window, elwt, #[cfg(target_os = "linux")] &gtk_fixed);
                if let Ok(mut g) = req.reply.lock() { *g = Some(res); }
            }
            Event::UserEvent(UserEvent::Tick) => {
                state.run_governor_tick(&window, #[cfg(target_os = "linux")] &gtk_fixed);
            }
            Event::UserEvent(UserEvent::Quit) => {
                state.persist_window_geometry(&window);
                if let Some(ref pf) = state.instance_port_file {
                    let _ = std::fs::remove_file(pf);
                }
                if let Some(h) = state.mcp_handle.take() {
                    h.stop();
                }
                state.firefox.shutdown();
                state.chrome_tabs.clear();
                *control_flow = ControlFlow::Exit;
            }
            _ => {}
        }
    });
}

fn run_external_distiller(
    provider: &str,
    endpoint: &str,
    model: &str,
    api_key: Option<&str>,
    title: &str,
    url: &str,
    excerpt: &str,
    mode: &str,
) -> Option<String> {
    let prompt = if mode == "actions" {
        format!("Extract 3-5 concrete action items as '- [ ] ' markdown checkboxes and 2 brief takeaways from this page.\nTitle: {title}\nURL: {url}\n\n{excerpt}")
    } else {
        format!("Summarize this page into '## Key Takeaways' (3-5 concise bullets) and '## Action Items' ('- [ ] ' checkboxes).\nTitle: {title}\nURL: {url}\n\n{excerpt}")
    };
    let clean_ep = endpoint.trim();
    if !(clean_ep.starts_with("http://") || clean_ep.starts_with("https://")) {
        return None;
    }
    let body = if provider == "ollama" {
        json!({
            "model": if model.is_empty() { "llama3.2" } else { model },
            "stream": false,
            "messages": [{ "role": "user", "content": prompt }],
        })
    } else {
        json!({
            "model": if model.is_empty() { "gpt-4o-mini" } else { model },
            "messages": [{ "role": "user", "content": prompt }],
            "temperature": 0.2,
        })
    };
    let mut cmd = std::process::Command::new("curl");
    cmd.args(["-sS", "--max-time", "25", "-X", "POST", clean_ep, "-H", "Content-Type: application/json"]);
    if let Some(k) = api_key
        && !k.trim().is_empty()
    {
        cmd.args(["-H", &format!("Authorization: Bearer {}", k.trim())]);
    }
    cmd.args(["-d", &body.to_string()]);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let v: Value = serde_json::from_slice(&out.stdout).ok()?;
    let txt = v
        .pointer("/message/content")
        .or_else(|| v.pointer("/choices/0/message/content"))
        .and_then(|x| x.as_str())?
        .trim()
        .to_string();
    if txt.is_empty() {
        None
    } else {
        Some(format!("Source: {url}\n\n{txt}\n"))
    }
}

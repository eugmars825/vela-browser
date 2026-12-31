use crate::assets::{
    AppearanceSnapshot, INSET, MINI_SIDEBAR_W, NOTES_W, PRIVATE_SPACE_ID, TOPBAR_H,
    build_styled_webview, effective_material, make_protocol_handler, normalize_theme_id,
    theme_fallback_rgb, theme_is_dark, window_raw_handle_isize,
};
#[cfg(target_os = "windows")]
use crate::assets::{SHARED_BROWSER_ARGS, sanitize_space_profile};
use crate::automation::{McpServerHandle, SharedTelemetry};
use crate::cli::UserEvent;
use crate::engines::FirefoxCoreHost;
use crate::platform;
use chrono::Utc;
use dpi::{LogicalPosition, LogicalSize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tao::event_loop::EventLoopProxy;
use tao::window::{Window, WindowBuilder};
use uuid::Uuid;
use vela_core::adblock::{is_committable_main_frame_url, normalize_host};
use vela_core::db::match_domain_route;
use vela_core::extensions::build_userscript_injection;
use vela_core::models::*;
use vela_core::{
    ProcessMemoryInspector, RamGovernor, RamGovernorAction, TrackerBlocker, VelaDatabase,
};
use wry::{Rect, WebContext, WebView, WebViewBuilder};

pub(crate) struct PendingLoginCandidate {
    pub(crate) tab_id: String,
    pub(crate) host: String,
    pub(crate) origin_url: String,
    pub(crate) submitted_url: String,
    pub(crate) username: String,
    pub(crate) password: String,
    pub(crate) generation: u64,
    pub(crate) submitted_at: std::time::Instant,
}

pub(crate) struct FloatWindow {
    pub(crate) window: Window,
    pub(crate) bar_wv: WebView,
    pub(crate) content_wv: WebView,
    pub(crate) url: String,
    pub(crate) engine: CoreEngine,
}

pub(crate) struct VelaState {
    pub(crate) data_dir: PathBuf,
    pub(crate) db: VelaDatabase,
    pub(crate) blocker: Arc<TrackerBlocker>,
    pub(crate) firefox: FirefoxCoreHost,
    pub(crate) web_context: WebContext,
    pub(crate) sidebar_wv: WebView,
    pub(crate) topbar_wv: WebView,
    pub(crate) notes_wv: Option<WebView>,
    pub(crate) overlay_wv: Option<WebView>,
    pub(crate) cmd_panel: Option<(Window, WebView)>,
    pub(crate) peek_win: Option<FloatWindow>,
    pub(crate) mini_win: Option<FloatWindow>,
    pub(crate) chrome_tabs: HashMap<String, WebView>,
    pub(crate) chrome_pids: HashSet<u32>,
    pub(crate) spaces: Vec<Space>,
    pub(crate) folders: Vec<Folder>,
    pub(crate) tabs: Vec<Tab>,
    pub(crate) active_space_id: String,
    pub(crate) active_tab_id: Option<String>,
    pub(crate) split: SplitViewState,
    pub(crate) settings: RamSettings,
    pub(crate) ram: RamSnapshot,
    pub(crate) ram_peak_mb: f64,
    pub(crate) sidebar_width: i32,
    pub(crate) sidebar_collapsed: bool,
    pub(crate) notes_open: bool,
    pub(crate) overlay_view: Option<String>,
    pub(crate) onboarding_completed: bool,
    pub(crate) cmd_visible: bool,
    pub(crate) cmd_opened_at: Option<std::time::Instant>,
    pub(crate) last_cleared_today: Vec<Tab>,
    pub(crate) closed_tabs_stack: Vec<Tab>,
    pub(crate) telemetry: SharedTelemetry,
    pub(crate) proxy: EventLoopProxy<UserEvent>,
    pub(crate) firefox_available: bool,
    pub(crate) firefox_path: Option<String>,
    pub(crate) chrome_available: bool,
    pub(crate) last_ff_poll_ms: i64,
    pub(crate) last_archive_ms: i64,
    pub(crate) custom_themes: Vec<CustomTheme>,
    pub(crate) active_folder_color: Option<String>,
    pub(crate) space_last_tab: HashMap<String, String>,
    pub(crate) domain_routes: Vec<DomainRouteRule>,
    pub(crate) site_prefs: Vec<SitePrefs>,
    pub(crate) muted_tab_ids: HashSet<String>,
    pub(crate) downloads: Vec<DownloadEntry>,
    /// Save prompts the user canceled; their echoed failure callbacks are swallowed.
    pub(crate) pending_download_cancels: Vec<vela_core::downloads::PendingDownloadCancel>,
    pub(crate) zap_armed_tab_id: Option<String>,
    pub(crate) clip_armed_tab_id: Option<String>,
    pub(crate) clip_mode: String,
    pub(crate) is_fullscreen: bool,
    pub(crate) html_fullscreen: bool,
    pub(crate) always_on_top: bool,
    pub(crate) fullscreen_flag: Arc<AtomicBool>,
    pub(crate) custom_shortcuts: Arc<Mutex<HashMap<String, String>>>,
    pub(crate) perm_cache: Arc<Mutex<HashMap<(String, String), String>>>,
    pub(crate) pending_autofill: Option<PendingAutofill>,
    pub(crate) pending_save_login: Option<(PendingSaveLoginMeta, String, std::time::Instant)>,
    pub(crate) pending_login_candidate: Option<PendingLoginCandidate>,
    pub(crate) login_candidate_gen: u64,
    pub(crate) last_ab_broadcast: std::time::Instant,
    pub(crate) parity_report: Option<ParityReport>,
    pub(crate) focus_mode: bool,
    pub(crate) pending_auto_heal: Option<PendingAutoHeal>,
    pub(crate) omni_popup_open: bool,
    pub(crate) last_navigate_at: Option<std::time::Instant>,
    pub(crate) last_geom_save: std::time::Instant,
    pub(crate) instance_port_file: Option<PathBuf>,
    pub(crate) prev_non_private_space_id: String,
    pub(crate) mcp_handle: Option<McpServerHandle>,
    pub(crate) appearance: Arc<Mutex<AppearanceSnapshot>>,
    pub(crate) find_open: bool,
    pub(crate) download_config: Arc<Mutex<(PathBuf, bool)>>,
    pub(crate) custom_tab_titles: HashSet<String>,
    pub(crate) save_page_armed_tab_id: Option<String>,
    pub(crate) failed_tab_ids: HashSet<String>,
    pub(crate) rt: Arc<tokio::runtime::Runtime>,
    pub(crate) gecko_setup: GeckoSetupStatus,
    pub(crate) gecko_manager: Arc<vela_core::GeckoSetupManager>,
    pub(crate) gecko_user_removed: bool,
    pub(crate) gecko_window_notice_shown: bool,
    pub(crate) gecko_auto_setup_started: bool,
    pub(crate) pending_gecko_tab_id: Option<String>,
    pub(crate) update_status: Option<vela_core::updater::UpdateCheckResult>,
    pub(crate) update_install: vela_core::updater::UpdateInstallState,
    pub(crate) update_cancel: Arc<AtomicBool>,
}

pub(crate) fn primary_core_label() -> &'static str {
    if cfg!(target_os = "macos") {
        "WebKit"
    } else if cfg!(target_os = "linux") {
        "WebKitGTK"
    } else {
        "Chrome Core"
    }
}

#[cfg(target_os = "macos")]
const SAFARI_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.4 Safari/605.1.15";

#[cfg(target_os = "windows")]
pub(crate) fn apply_chrome_webview_appearance(wv: &WebView, rgba: (u8, u8, u8, u8), dark: bool) {
    use wry::{Theme, WebViewExtWindows};
    let _ = wv.set_background_color(rgba);
    let _ = wv.set_theme(if dark { Theme::Dark } else { Theme::Light });
}

#[cfg(target_os = "macos")]
pub(crate) fn apply_chrome_webview_appearance(wv: &WebView, rgba: (u8, u8, u8, u8), _dark: bool) {
    platform::webview_set_chrome_transparency(wv, rgba);
}

#[cfg(target_os = "linux")]
pub(crate) fn apply_chrome_webview_appearance(wv: &WebView, rgba: (u8, u8, u8, u8), _dark: bool) {
    let _ = wv.set_background_color(rgba);
}

impl VelaState {
    pub(crate) fn ui_zoom_scale(&self) -> f64 {
        (clamp_ui_zoom_pct(self.settings.ui_zoom_pct) as f64) / 100.0_f64
    }

    pub(crate) fn effective_topbar_h(&self) -> i32 {
        let scale = self.ui_zoom_scale();
        let base = ((TOPBAR_H as f64) * scale)
            .round()
            .clamp(29.0_f64, 58.0_f64) as i32;
        if self.find_open {
            base + ((36.0_f64) * scale).round().clamp(28.0_f64, 54.0_f64) as i32
        } else {
            base
        }
    }

    pub(crate) fn effective_sidebar_w(&self, win_w: i32) -> i32 {
        let scale = self.ui_zoom_scale();
        if self.sidebar_collapsed {
            #[cfg(target_os = "macos")]
            {
                ((MINI_SIDEBAR_W as f64) * scale)
                    .round()
                    .clamp(40.0_f64, 72.0_f64) as i32
            }
            #[cfg(not(target_os = "macos"))]
            {
                ((MINI_SIDEBAR_W as f64) * scale)
                    .round()
                    .clamp(52.0_f64, 96.0_f64) as i32
            }
        } else {
            ((self.sidebar_width.clamp(200, 360) as f64) * scale)
                .round()
                .clamp(170.0_f64, ((win_w as f64) * 0.45_f64).max(200.0_f64)) as i32
        }
    }

    pub(crate) fn effective_notes_w(&self, right_w: i32) -> i32 {
        (((NOTES_W as f64) * self.ui_zoom_scale())
            .round()
            .clamp(240.0_f64, 480.0_f64) as i32)
            .min(right_w / 2)
    }

    pub(crate) fn effective_float_bar_h(&self, is_peek: bool) -> f64 {
        let base = if is_peek { 44.0_f64 } else { 46.0_f64 };
        (base * self.ui_zoom_scale())
            .round()
            .clamp(36.0_f64, 68.0_f64)
    }

    pub(crate) fn apply_ui_zoom(
        &mut self,
        window: &Window,
        #[cfg(target_os = "linux")] gtk_fixed: &gtk::Fixed,
    ) {
        let scale = self.ui_zoom_scale();
        let _ = self.sidebar_wv.zoom(scale);
        let _ = self.topbar_wv.zoom(scale);
        if let Some(ref ov) = self.overlay_wv {
            let _ = ov.zoom(scale);
        }
        if let Some(ref nw) = self.notes_wv {
            let _ = nw.zoom(scale);
        }
        if let Some((_, ref cmd_wv)) = self.cmd_panel {
            let _ = cmd_wv.zoom(scale);
        }
        let pk_bar_h = self.effective_float_bar_h(true);
        if let Some(ref pk) = self.peek_win {
            let _ = pk.bar_wv.zoom(scale);
            let ws = pk.window.scale_factor();
            let sz = pk.window.inner_size().to_logical::<f64>(ws);
            let w = sz.width.max(200.0_f64);
            let h = sz.height.max(160.0_f64);
            let _ = pk.bar_wv.set_bounds(Rect {
                position: LogicalPosition::new(0.0, 0.0).into(),
                size: LogicalSize::new(w, pk_bar_h).into(),
            });
            let _ = pk.content_wv.set_bounds(Rect {
                position: LogicalPosition::new(0.0, pk_bar_h).into(),
                size: LogicalSize::new(w, (h - pk_bar_h).max(100.0_f64)).into(),
            });
        }
        let mn_bar_h = self.effective_float_bar_h(false);
        if let Some(ref mn) = self.mini_win {
            let _ = mn.bar_wv.zoom(scale);
            let ws = mn.window.scale_factor();
            let sz = mn.window.inner_size().to_logical::<f64>(ws);
            let w = sz.width.max(200.0_f64);
            let h = sz.height.max(160.0_f64);
            let _ = mn.bar_wv.set_bounds(Rect {
                position: LogicalPosition::new(0.0, 0.0).into(),
                size: LogicalSize::new(w, mn_bar_h).into(),
            });
            let _ = mn.content_wv.set_bounds(Rect {
                position: LogicalPosition::new(0.0, mn_bar_h).into(),
                size: LogicalSize::new(w, (h - mn_bar_h).max(100.0_f64)).into(),
            });
        }
        #[cfg(target_os = "macos")]
        {
            use tao::platform::macos::WindowExtMacOS;
            let tbh = ((TOPBAR_H as f64) * scale).round().clamp(28.0_f64, 58.0_f64);
            let tl_y = if tbh < 34.0_f64 {
                (tbh - 18.0_f64).max(9.0_f64)
            } else {
                (tbh - 16.0_f64).max(12.0_f64)
            };
            window.set_traffic_light_inset(LogicalPosition::new(12.0_f64, tl_y));
            if let Some(ref pk) = self.peek_win {
                pk.window.set_traffic_light_inset(LogicalPosition::new(12.0_f64, (pk_bar_h - 16.0_f64).max(12.0_f64)));
            }
            if let Some(ref mn) = self.mini_win {
                mn.window.set_traffic_light_inset(LogicalPosition::new(12.0_f64, (mn_bar_h - 16.0_f64).max(12.0_f64)));
            }
        }
        self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
    }

    pub(crate) fn mark_onboarding_completed(&mut self) {
        if !self.onboarding_completed {
            self.onboarding_completed = true;
            let _ = self.db.set_setting_raw("onboarding_completed", "true");
        }
    }

    pub(crate) fn default_idle_overlay(&self) -> String {
        if self.onboarding_completed {
            "home".to_string()
        } else {
            "welcome".to_string()
        }
    }

    pub(crate) fn push_overlay_js(&self, event: &str, data: Value) {
        if let Some(ref ov) = self.overlay_wv {
            self.push_js(ov, event, data);
        }
    }

    pub(crate) fn ensure_overlay_wv(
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
        let sb_w = self.effective_sidebar_w(win_w);
        let topbar_h = self.effective_topbar_h();
        let chrome_rgba = self.chrome_bg_rgba();
        let is_dark = theme_is_dark(&self.settings.theme, &self.custom_themes);
        let proxy_ov = self.proxy.clone();
        let builder = WebViewBuilder::new_with_web_context(&mut self.web_context)
            .with_custom_protocol("vela".into(), make_protocol_handler(self.appearance.clone()))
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
                position: LogicalPosition::new(sb_w, topbar_h).into(),
                size: LogicalSize::new((win_w - sb_w).max(200), (win_h - topbar_h).max(100)).into(),
            },
            Some(chrome_rgba),
        ) {
            apply_chrome_webview_appearance(&wv, chrome_rgba, is_dark);
            let _ = wv.zoom(self.ui_zoom_scale());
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

    pub(crate) fn persist_tab(&self, tab: &Tab) {
        if tab.space_id != PRIVATE_SPACE_ID {
            let _ = self.db.upsert_tab(tab);
        }
    }

    pub(crate) fn collect_cookies_for_tab(&self, tab_id: &str, url: &str, engine: CoreEngine) -> Vec<PortableCookie> {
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

    pub(crate) fn apply_cookies_to_tab(&mut self, tab_id: &str, engine: CoreEngine, cookies: &[PortableCookie], window: &Window) {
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

    pub(crate) fn eval_on_tab(&self, tab_id: &str, js: &str) {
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

    pub(crate) fn close_private_space(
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
            if let Some(wv) = self.chrome_tabs.remove(tid) {
                platform::unregister_navigation_error_handler(&wv);
                platform::unregister_shield_script(tid);
            }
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

    pub(crate) fn handle_shortcut(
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
            "copy_clean_url" => ("copy_clean_url", json!({})),
            "paste_and_go" => ("paste_and_go", json!({})),
            "copy_url_markdown" => ("copy_active_url_markdown", json!({})),
            "toggle_always_on_top" => ("toggle_always_on_top", json!({})),
            "mute_tab" => {
                if let Some(tid) = self.active_tab_id.clone() {
                    ("toggle_mute_tab", json!({ "tab_id": tid }))
                } else {
                    return;
                }
            }
            "open_shortcuts" => ("open_overlay", json!({ "view": "settings", "filter": "shortcuts" })),
            "open_whats_new" => ("open_overlay", json!({ "view": "whatsnew" })),
            "open_file" => ("open_file", json!({})),
            "save_page_as" => ("save_page_as", json!({})),
            "export_pdf" => ("export_pdf", json!({})),
            "share_email" => ("share_email", json!({})),
            "export_bookmarks" => ("export_bookmarks", json!({})),
            "export_history" => ("export_history", json!({})),
            "hard_reload" => ("nav_hard_reload", json!({})),
            "open_console" => ("open_devtools", json!({ "console": true })),
            "inspect_element" => ("open_devtools", json!({ "inspect": true })),
            "toggle_pip" => ("toggle_pip", json!({})),
            "toggle_pin_tab" => {
                if let Some(tid) = self.active_tab_id.clone()
                    && let Some(t) = self.tabs.iter().find(|x| x.id == tid)
                {
                    let next_g = if t.group_kind == TabGroupKind::Pinned { "today" } else { "pinned" };
                    ("move_tab", json!({ "tab_id": tid, "group": next_g }))
                } else {
                    return;
                }
            }
            "rename_active_tab" => {
                if let Some(tid) = self.active_tab_id.clone() {
                    self.push_js(&self.sidebar_wv, "rename_active_tab", json!({ "tab_id": tid }));
                }
                return;
            }
            "sleep_active_tab" => {
                if let Some(tid) = self.active_tab_id.clone() {
                    ("sleep_tab", json!({ "tab_id": tid }))
                } else {
                    return;
                }
            }
            "close_other_tabs" => ("close_other_tabs", json!({})),
            "close_tabs_below" => ("close_tabs_below", json!({})),
            "open_clear_data" => ("open_overlay", json!({ "view": "settings", "filter": "clear" })),
            "all_tabs" => ("open_overlay", json!({ "view": "tabs" })),
            "nav_back" => ("nav_back", json!({})),
            "nav_forward" => ("nav_forward", json!({})),
            "open_mini" => ("open_mini_window", json!({})),
            "open_peek" => ("open_peek", json!({})),
            "toggle_split" => ("toggle_split", json!({})),
            "open_settings" => ("open_overlay", json!({ "view": "settings" })),
            "open_themes" => ("open_overlay", json!({ "view": "themes" })),
            "open_extensions" => ("open_overlay", json!({ "view": "extensions" })),
            "open_ram" => ("open_overlay", json!({ "view": "ram" })),
            "open_history" => ("open_overlay", json!({ "view": "history" })),
            "open_downloads" => ("open_overlay", json!({ "view": "downloads" })),
            "open_home" => ("open_overlay", json!({ "view": "home" })),
            "open_welcome" => ("open_overlay", json!({ "view": "welcome" })),
            "open_migrate" => ("open_overlay", json!({ "view": "migrate" })),
            "check_updates" => ("check_for_updates", json!({})),
            "duplicate_tab" => {
                if let Some(tid) = self.active_tab_id.clone()
                    && let Some(url) = self.tabs.iter().find(|t| t.id == tid).map(|t| t.url.clone())
                {
                    let _ = self.create_tab(&url, None, TabGroupKind::Today, window, #[cfg(target_os = "linux")] gtk_fixed);
                }
                return;
            }
            "report_problem" => {
                let _ = self.create_tab("https://github.com/eugmars825/vela-browser/issues/new", None, TabGroupKind::Today, window, #[cfg(target_os = "linux")] gtk_fixed);
                return;
            }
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
            "ui_zoom_in" => ("set_ui_zoom", json!({ "delta": 1 })),
            "ui_zoom_out" => ("set_ui_zoom", json!({ "delta": -1 })),
            "ui_zoom_reset" => ("set_ui_zoom", json!({ "reset": true })),
            "zoom_in" | "zoom_out" | "zoom_reset" => {
                if self.overlay_view.is_some() || self.active_tab_id.is_none() {
                    let payload = match cmd {
                        "zoom_in" => json!({ "delta": 1 }),
                        "zoom_out" => json!({ "delta": -1 }),
                        _ => json!({ "reset": true }),
                    };
                    let _ = self.handle_action(
                        "set_ui_zoom",
                        &payload,
                        window,
                        elwt,
                        #[cfg(target_os = "linux")]
                        gtk_fixed,
                    );
                    return;
                }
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

    pub(crate) fn push_home_data(&self) {
        let hist = self.db.list_history("", 12).unwrap_or_default();
        let bms = self.db.list_bookmarks("", 12).unwrap_or_default();
        self.push_overlay_js("history_data", json!({ "items": hist }));
        self.push_overlay_js("bookmarks_data", json!({ "items": bms }));
    }

    pub(crate) fn active_custom_theme(&self) -> Option<CustomTheme> {
        let id = self.settings.theme.strip_prefix("custom:")?;
        self.custom_themes.iter().find(|t| t.id == id).cloned()
    }

    pub(crate) fn chrome_bg_rgba(&self) -> (u8, u8, u8, u8) {
        let eff = effective_material(&self.settings.theme, &self.settings.window_material);
        if platform::supports_native_glass() && eff != "solid" {
            (0, 0, 0, 0)
        } else {
            let (r, g, b) = theme_fallback_rgb(&self.settings.theme, &self.custom_themes);
            (r, g, b, 255)
        }
    }

    pub(crate) fn apply_theme_to_window(&self, window: &Window) {
        let is_dark = theme_is_dark(&self.settings.theme, &self.custom_themes);
        let (r, g, b) = theme_fallback_rgb(&self.settings.theme, &self.custom_themes);
        let eff_mat = effective_material(&self.settings.theme, &self.settings.window_material);
        let raw = window_raw_handle_isize(window);
        let glass_on = platform::apply_window_material(raw, eff_mat, is_dark);
        if !glass_on {
            platform::set_window_bg_color(raw, r, g, b);
        }
        #[cfg(target_os = "macos")]
        {
            window.set_theme(Some(if is_dark {
                tao::window::Theme::Dark
            } else {
                tao::window::Theme::Light
            }));
            if !glass_on {
                window.set_background_color(Some((r, g, b, 255)));
            }
        }
        let native_glass = platform::supports_native_glass();
        if let Ok(mut snap) = self.appearance.lock() {
            snap.theme = normalize_theme_id(&self.settings.theme).to_string();
            snap.material = eff_mat.to_string();
            snap.native_glass = native_glass;
        }
        let chrome_rgba = if glass_on { (0, 0, 0, 0) } else { (r, g, b, 255) };
        apply_chrome_webview_appearance(&self.sidebar_wv, chrome_rgba, is_dark);
        apply_chrome_webview_appearance(&self.topbar_wv, chrome_rgba, is_dark);
        if let Some(ref ov) = self.overlay_wv {
            apply_chrome_webview_appearance(ov, chrome_rgba, is_dark);
        }
        if let Some(ref nw) = self.notes_wv {
            apply_chrome_webview_appearance(nw, chrome_rgba, is_dark);
        }
        if let Some((ref cmd_w, ref cmd_wv)) = self.cmd_panel {
            let cmd_raw = window_raw_handle_isize(cmd_w);
            let popup_mat = if eff_mat != "solid" { "acrylic" } else { "solid" };
            let cmd_glass = platform::apply_window_material(cmd_raw, popup_mat, is_dark);
            if !cmd_glass {
                platform::set_window_bg_color(cmd_raw, r, g, b);
            }
            #[cfg(target_os = "macos")]
            {
                cmd_w.set_theme(Some(if is_dark {
                    tao::window::Theme::Dark
                } else {
                    tao::window::Theme::Light
                }));
                if !cmd_glass {
                    cmd_w.set_background_color(Some((r, g, b, 255)));
                }
            }
            let cmd_chrome_rgba = if cmd_glass || cfg!(target_os = "macos") {
                (0, 0, 0, 0)
            } else {
                (r, g, b, 255)
            };
            apply_chrome_webview_appearance(cmd_wv, cmd_chrome_rgba, is_dark);
        }
        if let Some(ref pk) = self.peek_win {
            let pk_raw = window_raw_handle_isize(&pk.window);
            let pk_glass = platform::apply_window_material(pk_raw, eff_mat, is_dark);
            if !pk_glass {
                platform::set_window_bg_color(pk_raw, r, g, b);
            }
            #[cfg(target_os = "macos")]
            {
                pk.window.set_theme(Some(if is_dark {
                    tao::window::Theme::Dark
                } else {
                    tao::window::Theme::Light
                }));
                if !pk_glass {
                    pk.window.set_background_color(Some((r, g, b, 255)));
                }
            }
            apply_chrome_webview_appearance(&pk.bar_wv, chrome_rgba, is_dark);
        }
        if let Some(ref mn) = self.mini_win {
            let mn_raw = window_raw_handle_isize(&mn.window);
            let mn_glass = platform::apply_window_material(mn_raw, eff_mat, is_dark);
            if !mn_glass {
                platform::set_window_bg_color(mn_raw, r, g, b);
            }
            #[cfg(target_os = "macos")]
            {
                mn.window.set_theme(Some(if is_dark {
                    tao::window::Theme::Dark
                } else {
                    tao::window::Theme::Light
                }));
                if !mn_glass {
                    mn.window.set_background_color(Some((r, g, b, 255)));
                }
            }
            apply_chrome_webview_appearance(&mn.bar_wv, chrome_rgba, is_dark);
        }
    }

    pub(crate) fn snapshot(&self, window: &Window) -> BrowserSnapshot {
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
            filter_rule_count: platform::active_network_adblock_rule_count(&self.blocker),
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
            vault_os_auth_available: platform::vault_os_auth_capability().0,
            vault_os_auth_biometry: platform::vault_os_auth_capability().1.to_string(),
            failed_tab_ids: self.failed_tab_ids.iter().cloned().collect(),
            gecko_setup: self.gecko_setup.clone(),
        }
    }

    pub(crate) fn persist_window_geometry(&mut self, window: &Window) {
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

    pub(crate) fn snapshot_json(&self, window: &Window) -> Value {
        let mut val = serde_json::to_value(self.snapshot(window)).unwrap_or_else(|_| json!({}));
        if let Some(obj) = val.as_object_mut() {
            obj.insert("app_version".to_string(), json!(env!("CARGO_PKG_VERSION")));
            obj.insert("vault_key_backend".to_string(), json!(self.db.vault_key_backend()));
            obj.insert("supports_native_glass".to_string(), json!(platform::supports_native_glass()));
            obj.insert("always_on_top".to_string(), json!(self.always_on_top));
            obj.insert("update_status".to_string(), json!(self.update_status));
            obj.insert("update_install".to_string(), json!(self.update_install));
        }
        val
    }

    pub(crate) fn push_js(&self, wv: &WebView, event: &str, data: Value) {
        let payload = json!({ "event": event, "data": data });
        let escaped = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string());
        let _ = wv.evaluate_script(&format!("window.__velaReceive && window.__velaReceive({escaped});"));
    }

    pub(crate) fn broadcast_state(&self, window: &Window) {
        let snap = self.snapshot(window);
        let native_glass = platform::supports_native_glass();
        let mut val = serde_json::to_value(&snap).unwrap_or_else(|_| json!({}));
        if let Some(obj) = val.as_object_mut() {
            obj.insert("app_version".to_string(), json!(env!("CARGO_PKG_VERSION")));
            obj.insert("vault_key_backend".to_string(), json!(self.db.vault_key_backend()));
            obj.insert("supports_native_glass".to_string(), json!(native_glass));
            obj.insert("always_on_top".to_string(), json!(self.always_on_top));
            obj.insert("update_status".to_string(), json!(self.update_status));
            obj.insert("update_install".to_string(), json!(self.update_install));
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
                    "os_name": platform::os_display_name(),
                    "theme": self.settings.theme,
                    "window_material": self.settings.window_material,
                    "ui_zoom_pct": self.settings.ui_zoom_pct,
                    "supports_native_glass": native_glass,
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
                    "os_name": platform::os_display_name(),
                    "theme": self.settings.theme,
                    "window_material": self.settings.window_material,
                    "ui_zoom_pct": self.settings.ui_zoom_pct,
                    "supports_native_glass": native_glass,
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

    pub(crate) fn poll_chrome_audio(&mut self) {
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

    pub(crate) fn refresh_ram(&mut self) {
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

    pub(crate) fn current_viewport_rect(&self, window: &Window) -> platform::ViewportRect {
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
        let sb_w = self.effective_sidebar_w(win_w);
        let topbar_h = self.effective_topbar_h();
        let right_x = sb_w;
        let right_w = (win_w - sb_w).max(200);
        let notes_slot = if self.notes_open && self.notes_wv.is_some() {
            self.effective_notes_w(right_w)
        } else {
            0
        };
        let content_x = right_x + INSET;
        let content_y = topbar_h;
        let content_w = (right_w - INSET * 2 - if notes_slot > 0 { notes_slot + INSET } else { 0 }).max(180);
        let content_h = (win_h - topbar_h - INSET).max(100);
        platform::ViewportRect {
            x: (content_x as f64 * scale) as i32,
            y: (content_y as f64 * scale) as i32,
            width: (content_w as f64 * scale) as i32,
            height: (content_h as f64 * scale) as i32,
        }
    }

    pub(crate) fn firefox_dock_ctx(&self, window: &Window) -> (isize, platform::ViewportRect, bool, DockMode) {
        (
            window_raw_handle_isize(window),
            self.current_viewport_rect(window),
            self.overlay_view.is_none(),
            self.settings.dock_mode,
        )
    }

    pub(crate) fn layout_viewports(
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
        let sb_w = self.effective_sidebar_w(win_w);
        let topbar_h = self.effective_topbar_h();
        let right_x = sb_w;
        let right_w = (win_w - sb_w).max(200);

        // Sidebar is always pinned; on macOS mini-rail mode the topbar spans full width over the rail.
        let mac_unified_mini = cfg!(target_os = "macos") && self.sidebar_collapsed;
        let _ = self.sidebar_wv.set_visible(true);
        if mac_unified_mini {
            let _ = self.sidebar_wv.set_bounds(Rect {
                position: LogicalPosition::new(0, topbar_h).into(),
                size: LogicalSize::new(sb_w, (win_h - topbar_h).max(100)).into(),
            });
            let _ = self.topbar_wv.set_visible(true);
            let _ = self.topbar_wv.set_bounds(Rect {
                position: LogicalPosition::new(0, 0).into(),
                size: LogicalSize::new(win_w, topbar_h).into(),
            });
        } else {
            let _ = self.sidebar_wv.set_bounds(Rect {
                position: LogicalPosition::new(0, 0).into(),
                size: LogicalSize::new(sb_w, win_h).into(),
            });
            let _ = self.topbar_wv.set_visible(true);
            let _ = self.topbar_wv.set_bounds(Rect {
                position: LogicalPosition::new(right_x, 0).into(),
                size: LogicalSize::new(right_w, topbar_h).into(),
            });
        }

        let overlay_open = self.overlay_view.is_some();
        if overlay_open {
            let show_notes_on_home = self.overlay_view.as_deref() == Some("home")
                && self.notes_open
                && self.notes_wv.is_some();
            let notes_slot = if show_notes_on_home {
                self.effective_notes_w(right_w)
            } else {
                0
            };
            let ov_w = if notes_slot > 0 {
                (right_w - notes_slot - INSET).max(200)
            } else {
                right_w
            };
            self.ensure_overlay_wv(window, #[cfg(target_os = "linux")] _gtk_fixed);
            if let Some(ref ov) = self.overlay_wv {
                let _ = ov.set_visible(true);
                let _ = ov.set_bounds(Rect {
                    position: LogicalPosition::new(right_x, topbar_h).into(),
                    size: LogicalSize::new(ov_w, (win_h - topbar_h).max(100)).into(),
                });
            }
            for wv in self.chrome_tabs.values() {
                let _ = wv.set_visible(false);
            }
            if let Some(ref nw) = self.notes_wv {
                let _ = nw.set_visible(show_notes_on_home);
                if show_notes_on_home {
                    let _ = nw.set_bounds(Rect {
                        position: LogicalPosition::new(win_w - notes_slot - INSET, topbar_h).into(),
                        size: LogicalSize::new(notes_slot, (win_h - topbar_h - INSET).max(100)).into(),
                    });
                }
            }
            let (parent_raw, vp_rect, _, mode) = self.firefox_dock_ctx(window);
            let _ = self.firefox.sync_dock(parent_raw, vp_rect, false, mode);
            return;
        } else if self.overlay_wv.is_some() {
            // Destroy idle overlay WebView2 to reclaim renderer RAM during active browsing.
            self.overlay_wv = None;
        }

        let notes_slot = if self.notes_open && self.notes_wv.is_some() {
            self.effective_notes_w(right_w)
        } else {
            0
        };
        if let Some(ref nw) = self.notes_wv {
            let _ = nw.set_visible(self.notes_open);
            if self.notes_open {
                let _ = nw.set_bounds(Rect {
                    position: LogicalPosition::new(win_w - notes_slot - INSET, topbar_h).into(),
                    size: LogicalSize::new(notes_slot, (win_h - topbar_h - INSET).max(100)).into(),
                });
            }
        }

        let content_x = right_x + INSET;
        let content_y = topbar_h;
        let content_w = (right_w - INSET * 2 - if notes_slot > 0 { notes_slot + INSET } else { 0 }).max(180);
        let content_h = (win_h - topbar_h - INSET).max(100);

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

    pub(crate) fn schedule_firefox_dock_retries(&self) {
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

    pub(crate) fn close_tab_by_id(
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
            if let Some(wv) = self.chrome_tabs.remove(tid) {
                platform::unregister_navigation_error_handler(&wv);
                platform::unregister_shield_script(tid);
            }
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

    pub(crate) fn build_combined_init_script(&self, target_url: &str) -> String {
        let host = normalize_host(target_url);
        let mut prefs = self
            .site_prefs
            .iter()
            .find(|p| p.host == host)
            .cloned()
            .unwrap_or_else(|| SitePrefs {
                host: host.clone(),
                ..Default::default()
            });
        if prefs.zoom_pct == 100 && self.settings.default_page_zoom_pct != 100 && (50..=200).contains(&self.settings.default_page_zoom_pct) {
            prefs.zoom_pct = self.settings.default_page_zoom_pct;
        }
        // Shield hooks are NOT part of this immutable script: they are registered per tab
        // through platform::webview_set_shield_script so a pause can remove them entirely.
        let mut s = TrackerBlocker::site_prefs_injection_snippet(&prefs);
        if !prefs.compat_mode {
            let reject_on = self.settings.cookie_reject_enabled && prefs.cookie_reject;
            let reject_js = self.blocker.cookie_autoconsent_snippet(reject_on);
            if !reject_js.is_empty() {
                s.push('\n');
                s.push_str(&reject_js);
            }
        }
        if self.settings.autoplay_policy == "muted" {
            s.push_str("\n(function(){const m=()=>{document.querySelectorAll('video,audio').forEach(el=>{if(el.autoplay&&!el.dataset.velaUserPlay)el.muted=true;});};m();document.addEventListener('DOMContentLoaded',m,{once:true});document.addEventListener('play',(e)=>{if(e.target&&e.target.tagName==='VIDEO'&&!e.isTrusted&&!e.target.dataset.velaUserPlay)e.target.muted=true;},true);document.addEventListener('pointerdown',()=>{document.querySelectorAll('video,audio').forEach(el=>{el.dataset.velaUserPlay='1';});},{capture:true,passive:true});})();\n");
        } else if self.settings.autoplay_policy == "block" {
            s.push_str("\n(function(){let userInteracted=false;document.addEventListener('pointerdown',()=>{userInteracted=true;},{capture:true,passive:true});document.addEventListener('keydown',()=>{userInteracted=true;},{capture:true,passive:true});document.addEventListener('play',(e)=>{if(!userInteracted&&e.target&&(e.target.tagName==='VIDEO'||e.target.tagName==='AUDIO')){try{e.target.pause();}catch{}}},true);})();\n");
        }
        #[cfg(not(target_os = "windows"))]
        if !host.is_empty() {
            let denied: Vec<String> = self
                .perm_cache
                .lock()
                .ok()
                .map(|m| {
                    m.iter()
                        .filter(|((h, _), v)| h == &host && v.as_str() == "deny")
                        .map(|((_, p), _)| p.clone())
                        .collect()
                })
                .unwrap_or_default();
            if !denied.is_empty() {
                let dj = serde_json::to_string(&denied).unwrap_or_else(|_| "[]".to_string());
                s.push_str(&format!(
                    "\n(function(){{const d=new Set({dj});if(d.has('geolocation')&&navigator.geolocation){{navigator.geolocation.getCurrentPosition=(_,e)=>e&&e({{code:1,message:'Blocked by Vela Site Permissions'}});navigator.geolocation.watchPosition=(_,e)=>{{if(e)e({{code:1,message:'Blocked by Vela Site Permissions'}});return 0;}};}}if(d.has('notifications')&&window.Notification){{try{{Object.defineProperty(Notification,'permission',{{get:()=>'denied'}});Notification.requestPermission=()=>Promise.resolve('denied');}}catch{{}}}}if((d.has('camera')||d.has('microphone'))&&navigator.mediaDevices&&navigator.mediaDevices.getUserMedia){{const o=navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices);navigator.mediaDevices.getUserMedia=(c)=>{{if((d.has('camera')&&c&&c.video)||(d.has('microphone')&&c&&c.audio))return Promise.reject(new DOMException('Blocked by Vela Site Permissions','NotAllowedError'));return o(c);}};}}if(d.has('clipboard')&&navigator.clipboard){{navigator.clipboard.readText=()=>Promise.reject(new DOMException('Blocked by Vela Site Permissions','NotAllowedError'));}}}})();\n"
                ));
            }
        }
        if let Ok(scripts) = self.db.list_user_scripts() {
            let extra = build_userscript_injection(&scripts);
            if !extra.is_empty() {
                s.push('\n');
                s.push_str(&extra);
            }
        }
        let offer_save = if self.settings.password_offer_save { "true" } else { "false" };
        let offer_fill = if self.settings.password_autofill { "true" } else { "false" };
        s.push_str(&format!(
            r#"
(function(){{
  if (window.__velaHooksInstalled) return;
  window.__velaHooksInstalled = true;
  document.addEventListener("pointerdown", () => {{
    if (window.ipc && typeof window.ipc.postMessage === "function") {{
      try {{ window.ipc.postMessage(JSON.stringify({{ vela_internal: "dismiss_popups" }})); }} catch {{}}
    }}
  }}, {{ capture: true, passive: true }});
  document.addEventListener("click", (e) => {{
    const a = e.target && e.target.closest ? e.target.closest("a[href]") : null;
    if (a && /^mailto:/i.test(a.getAttribute("href") || "") && window.ipc && typeof window.ipc.postMessage === "function") {{
      e.preventDefault();
      e.stopPropagation();
      try {{ window.ipc.postMessage(JSON.stringify({{ vela_internal: "mailto", url: a.getAttribute("href") }})); }} catch {{}}
      return;
    }}
    if (!e.shiftKey || e.button !== 0 || e.ctrlKey || e.metaKey || e.altKey) return;
    if (a && /^https?:\/\//i.test(a.href) && window.ipc && typeof window.ipc.postMessage === "function") {{
      e.preventDefault();
      e.stopPropagation();
      try {{ window.ipc.postMessage(JSON.stringify({{ vela_internal: "peek_link", url: a.href }})); }} catch {{}}
    }}
  }}, true);
  window.__velaSyncEnabled = false;
  window.__velaSyncIgnore = false;
  window.__velaSyncScroll = (on) => {{ window.__velaSyncEnabled = Boolean(on); }};
  let scrollTimer = 0;
  window.addEventListener("scroll", () => {{
    if (!window.__velaSyncEnabled || window.__velaSyncIgnore) return;
    if (scrollTimer) return;
    scrollTimer = setTimeout(() => {{
      scrollTimer = 0;
      const max = Math.max(1, (document.documentElement.scrollHeight || 0) - window.innerHeight);
      const ratio = Math.min(1, Math.max(0, window.scrollY / max));
      if (window.ipc && typeof window.ipc.postMessage === "function") {{
        try {{ window.ipc.postMessage(JSON.stringify({{ vela_internal: "sync_scroll", ratio }})); }} catch {{}}
      }}
    }}, 45);
  }}, {{ passive: true }});
  window.__velaErrCount = 0;
  window.__velaBrokenSent = false;
  const onRuntimeErr = () => {{
    window.__velaErrCount++;
    if (window.__velaErrCount >= 3 && !window.__velaBrokenSent && window.ipc && typeof window.ipc.postMessage === "function") {{
      window.__velaBrokenSent = true;
      try {{ window.ipc.postMessage(JSON.stringify({{ vela_internal: "page_broken", url: location.href, errors: window.__velaErrCount }})); }} catch {{}}
    }}
  }};
  window.addEventListener("error", onRuntimeErr);
  window.addEventListener("unhandledrejection", onRuntimeErr);
  window.__velaLinkToRight = false;
  window.__velaSetLinkToRight = (on) => {{ window.__velaLinkToRight = Boolean(on); }};
  document.addEventListener("click", (e) => {{
    if (!window.__velaLinkToRight || e.button !== 0 || e.shiftKey || e.ctrlKey || e.metaKey || e.altKey) return;
    const a = e.target && e.target.closest ? e.target.closest("a[href]") : null;
    if (a && /^https?:\/\//i.test(a.href) && window.ipc && typeof window.ipc.postMessage === "function") {{
      e.preventDefault();
      e.stopPropagation();
      try {{ window.ipc.postMessage(JSON.stringify({{ vela_internal: "link_to_right", url: a.href }})); }} catch {{}}
    }}
  }}, true);
  const ensureHoverPill = () => {{
    let el = document.getElementById("vela-hover-url");
    if (!el && document.documentElement) {{
      el = document.createElement("div");
      el.id = "vela-hover-url";
      el.style.cssText = "position:fixed;left:8px;bottom:8px;z-index:2147483645;max-width:52vw;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;padding:4px 9px;border-radius:6px;background:rgba(15,15,15,0.9);color:#f6f1e7;font:600 11px/1.2 system-ui,sans-serif;pointer-events:none;opacity:0;transition:opacity 100ms;";
      document.documentElement.appendChild(el);
    }}
    return el;
  }};
  document.addEventListener("mouseover", (e) => {{
    const a = e.target && e.target.closest ? e.target.closest("a[href]") : null;
    const el = ensureHoverPill();
    if (!el) return;
    if (a && /^https?:\/\//i.test(a.href)) {{ el.textContent = a.href; el.style.opacity = "1"; }}
    else el.style.opacity = "0";
  }}, {{ passive: true }});
  document.addEventListener("mouseout", (e) => {{
    if (e.target && e.target.closest && e.target.closest("a[href]")) {{
      const el = document.getElementById("vela-hover-url");
      if (el) el.style.opacity = "0";
    }}
  }}, {{ passive: true }});
  if ({offer_fill}) {{
    let reportedForm = false;
    const reportLogin = () => {{
      if (reportedForm) return;
      if (document.querySelector('input[type="password"]') && window.ipc && typeof window.ipc.postMessage === "function") {{
        reportedForm = true;
        try {{ window.ipc.postMessage(JSON.stringify({{ vela_internal: "login_form", origin: location.href }})); }} catch {{}}
      }}
    }};
    setTimeout(reportLogin, 600);
    setTimeout(reportLogin, 1800);
    try {{
      let moTimer = 0;
      const mo = new MutationObserver(() => {{
        if (reportedForm || moTimer) return;
        moTimer = setTimeout(() => {{ moTimer = 0; reportLogin(); }}, 350);
      }});
      mo.observe(document.documentElement, {{ childList: true, subtree: true }});
    }} catch {{}}
  }}
  if ({offer_save}) {{
    let lastCredKey = "";
    const captureCreds = (scope) => {{
      const root = scope && scope.querySelector ? scope : document;
      const pw = root.querySelector('input[type="password"]');
      if (!pw || !pw.value) return;
      const u = root.querySelector('input[type="email"],input[name*="user" i],input[name*="mail" i],input[name*="login" i],input[type="text"]');
      const user = (u && u.value) || "";
      const key = location.origin + "|" + user + "|" + pw.value.length;
      if (key === lastCredKey) return;
      lastCredKey = key;
      if (window.ipc && typeof window.ipc.postMessage === "function") {{
        try {{ window.ipc.postMessage(JSON.stringify({{ vela_internal: "login_submit", origin: location.href, username: user, password: pw.value }})); }} catch {{}}
      }}
    }};
    document.addEventListener("submit", (e) => captureCreds(e.target), true);
    document.addEventListener("keydown", (e) => {{
      if (e.key === "Enter" && e.target && e.target.type === "password") {{
        captureCreds(e.target.form || document);
      }}
    }}, true);
  }}
}})();
"#
        ));
        #[cfg(not(target_os = "windows"))]
        {
            let sc_json = serde_json::to_string(&self.settings.shortcuts).unwrap_or_else(|_| "{}".to_string());
            s.push_str(&format!(
                r#"
(function(){{
  if (window.__velaCtxMenuInstalled) return;
  window.__velaCtxMenuInstalled = true;
  let hostEl = null;
  const closeMenu = () => {{ if (hostEl) {{ hostEl.remove(); hostEl = null; }} }};
  const send = (cmd, extra) => {{
    closeMenu();
    if (window.ipc && typeof window.ipc.postMessage === "function") {{
      try {{ window.ipc.postMessage(JSON.stringify(Object.assign({{ vela_internal: "page_ctx", cmd, page_url: location.href }}, extra || {{}}))); }} catch {{}}
    }}
  }};
  document.addEventListener("click", closeMenu, true);
  document.addEventListener("scroll", closeMenu, {{ capture: true, passive: true }});
  window.addEventListener("blur", closeMenu);
  window.addEventListener("keydown", (e) => {{ if (e.key === "Escape") closeMenu(); }}, true);
  document.addEventListener("contextmenu", (e) => {{
    if (e.defaultPrevented || e.shiftKey) return;
    const t = e.target;
    if (t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.isContentEditable)) return;
    const a = t && t.closest ? t.closest("a[href]") : null;
    const img = t && t.closest ? t.closest("img[src]") : null;
    const sel = String(window.getSelection ? window.getSelection().toString() : "").trim();
    const linkUrl = a && /^https?:\/\//i.test(a.href) ? a.href : "";
    const imgUrl = img && /^(https?:|data:image)/i.test(img.currentSrc || img.src || "") ? (img.currentSrc || img.src) : "";
    e.preventDefault();
    closeMenu();
    const items = [];
    if (linkUrl) {{
      items.push({{ label: "Open Link in New Tab", fn: () => send("open_link_tab", {{ url: linkUrl }}) }});
      items.push({{ label: "Open Link in Split View", fn: () => send("open_link_split", {{ url: linkUrl }}) }});
      items.push({{ label: "Peek Preview", fn: () => send("peek_link", {{ url: linkUrl }}) }});
      items.push({{ label: "Copy Link Address", fn: () => send("copy_link", {{ url: linkUrl }}) }});
      items.push({{ label: "Copy Clean Link", fn: () => send("copy_clean_link", {{ url: linkUrl }}) }});
      items.push({{ sep: true }});
    }}
    if (imgUrl) {{
      items.push({{ label: "Save Image As...", fn: () => send("save_image", {{ img_url: imgUrl }}) }});
      items.push({{ label: "Copy Image", fn: () => send("copy_image", {{ img_url: imgUrl }}) }});
      items.push({{ label: "Copy Image Address", fn: () => send("copy_link", {{ url: imgUrl }}) }});
      items.push({{ label: "Open Image in New Tab", fn: () => send("open_link_tab", {{ url: imgUrl }}) }});
      items.push({{ sep: true }});
    }}
    if (sel) {{
      const shortSel = sel.length > 26 ? sel.slice(0, 26) + "..." : sel;
      items.push({{ label: "Copy", fn: () => {{ try {{ navigator.clipboard.writeText(sel); }} catch {{ send("copy_text", {{ selection: sel }}); }} closeMenu(); }} }});
      items.push({{ label: 'Search Web for "' + shortSel + '"', fn: () => send("search_selection", {{ selection: sel }}) }});
      items.push({{ label: "Clip Selection to Note", fn: () => send("clip_selection", {{ selection: sel.slice(0, 3000) }}) }});
      items.push({{ sep: true }});
    }}
    items.push({{ label: "Back", fn: () => send("back") }});
    items.push({{ label: "Forward", fn: () => send("forward") }});
    items.push({{ label: "Reload", fn: () => send("reload") }});
    items.push({{ sep: true }});
    items.push({{ label: "Save Page As...", fn: () => send("save_page") }});
    items.push({{ label: "Print / Export PDF...", fn: () => send("print") }});
    items.push({{ label: "Inspect Element", fn: () => send("inspect") }});
    hostEl = document.createElement("div");
    hostEl.style.cssText = "all:initial;position:fixed;inset:0;z-index:2147483647;pointer-events:none;";
    const shadow = hostEl.attachShadow({{ mode: "open" }});
    const style = document.createElement("style");
    style.textContent = ".m{{position:fixed;min-width:210px;padding:6px;border-radius:10px;background:#171614;color:#f6f1e7;border:1px solid rgba(246,241,231,0.22);box-shadow:0 16px 40px rgba(0,0,0,0.52);font:600 12px/1.3 system-ui,-apple-system,sans-serif;pointer-events:auto;display:flex;flex-direction:column;gap:1px;}}button{{all:unset;display:flex;align-items:center;padding:7px 10px;border-radius:6px;cursor:pointer;color:#f6f1e7;white-space:nowrap;}}button:hover{{background:rgba(255,75,10,0.24);color:#ffffff;}}.sep{{height:1px;background:rgba(246,241,231,0.14);margin:3px 6px;}}";
    const menu = document.createElement("div");
    menu.className = "m";
    for (const it of items) {{
      if (it.sep) {{ const s = document.createElement("div"); s.className = "sep"; menu.appendChild(s); continue; }}
      const b = document.createElement("button");
      b.type = "button";
      b.textContent = it.label;
      b.addEventListener("mousedown", (ev) => ev.stopPropagation());
      b.addEventListener("click", (ev) => {{ ev.stopPropagation(); it.fn(); }});
      menu.appendChild(b);
    }}
    shadow.appendChild(style);
    shadow.appendChild(menu);
    document.documentElement.appendChild(hostEl);
    const mw = menu.offsetWidth || 220;
    const mh = menu.offsetHeight || 240;
    menu.style.left = Math.max(8, Math.min(e.clientX, window.innerWidth - mw - 8)) + "px";
    menu.style.top = Math.max(8, Math.min(e.clientY, window.innerHeight - mh - 8)) + "px";
  }}, false);
}})();
(function(){{
  if (window.__velaShortcutBridgeInstalled) return;
  window.__velaShortcutBridgeInstalled = true;
  const customMap = {sc_json};
  const fmt = (e) => {{
    const p = [];
    if (e.metaKey) p.push("Cmd");
    if (e.ctrlKey) p.push("Ctrl");
    if (e.altKey) p.push("Alt");
    if (e.shiftKey) p.push("Shift");
    const k = (e.key || "").length === 1 ? e.key.toUpperCase() : e.key;
    if (k && !["Meta","Control","Alt","Shift"].includes(k)) p.push(k);
    return p.join("+").toLowerCase();
  }};
  window.addEventListener("keydown", (e) => {{
    if (!window.ipc || typeof window.ipc.postMessage !== "function") return;
    const combo = fmt(e);
    for (const [act, raw] of Object.entries(customMap || {{}})) {{
      if (raw && String(raw).trim().toLowerCase().replace(/⌘/g,"cmd").replace(/⌥/g,"alt").replace(/⇧/g,"shift").replace(/⌃/g,"ctrl").replace(/\s+/g,"") === combo) {{
        e.preventDefault();
        e.stopPropagation();
        try {{ window.ipc.postMessage(JSON.stringify({{ vela_internal: "shortcut", cmd: act }})); }} catch {{}}
        return;
      }}
    }}
    const k = (e.key || "").toLowerCase();
    const code = e.code || "";
    let cmd = null;
    if ((e.ctrlKey || e.metaKey) && e.altKey) {{
      if (k === "=" || k === "+" || code === "Equal" || code === "NumpadAdd") cmd = "ui_zoom_in";
      else if (k === "-" || k === "_" || code === "Minus" || code === "NumpadSubtract") cmd = "ui_zoom_out";
      else if (k === "0" || code === "Digit0" || code === "Numpad0") cmd = "ui_zoom_reset";
      else if (k === "r" || code === "KeyR") cmd = "hard_reload";
      else if (k === "j" || code === "KeyJ") cmd = "open_console";
    }} else if ((e.ctrlKey || e.metaKey) && !e.altKey) {{
      if (k === "=" || k === "+" || code === "Equal" || code === "NumpadAdd") cmd = "zoom_in";
      else if (k === "-" || k === "_" || code === "Minus" || code === "NumpadSubtract") cmd = "zoom_out";
      else if (!e.shiftKey && (k === "0" || code === "Digit0" || code === "Numpad0")) cmd = "zoom_reset";
      else if (!e.shiftKey && k === "l") cmd = "focus_url";
      else if (!e.shiftKey && k === "o") cmd = "open_file";
      else if (!e.shiftKey && k === "s") cmd = "save_page_as";
      else if (!e.shiftKey && k === "t") cmd = "new_tab";
      else if (e.shiftKey && k === "t") cmd = "reopen_closed";
      else if (!e.shiftKey && k === "w") cmd = "close_tab";
      else if (!e.shiftKey && k === "k") cmd = "command_bar";
      else if (!e.shiftKey && k === "f") cmd = "open_find";
      else if (e.shiftKey && k === "f") cmd = "focus_mode";
      else if (!e.shiftKey && k === "d") cmd = "toggle_bookmark";
      else if (!e.shiftKey && k === "b") cmd = "toggle_sidebar";
      else if (!e.shiftKey && k === "r") cmd = "reload";
      else if (e.shiftKey && k === "r") cmd = "reader_mode";
      else if (e.shiftKey && k === "e") cmd = "switch_engine";
      else if (e.shiftKey && k === "n") cmd = "toggle_notes";
      else if (e.shiftKey && k === "p") cmd = "toggle_private_space";
      else if (e.shiftKey && k === "i") cmd = "inspect_element";
      else if (e.shiftKey && k === "j") cmd = "open_console";
      else if (e.shiftKey && e.key === "\\") cmd = "all_tabs";
      else if (!e.shiftKey && /^[1-9]$/.test(k)) cmd = "tab_" + k;
    }}
    if (cmd) {{
      e.preventDefault();
      e.stopPropagation();
      try {{ window.ipc.postMessage(JSON.stringify({{ vela_internal: "shortcut", cmd }})); }} catch {{}}
    }}
  }}, true);
}})();
"#
            ));
        }
        s
    }

    pub(crate) fn site_prefs_for_host(&self, host: &str) -> SitePrefs {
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

    pub(crate) fn apply_live_site_prefs(&self, tab_id: &str, prefs: &SitePrefs) {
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

    pub(crate) fn ensure_tab_loaded(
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
                let tid_load = tab_id.to_string();
                let tid_fail = tab_id.to_string();
                let tid_ipc = tab_id.to_string();
                let tid_dl = tab_id.to_string();
                let proxy_t = self.proxy.clone();
                let proxy_n = self.proxy.clone();
                let proxy_load = self.proxy.clone();
                let proxy_fail = self.proxy.clone();
                let proxy_nw = self.proxy.clone();
                let proxy_dl_s = self.proxy.clone();
                let proxy_dl_c = self.proxy.clone();
                let proxy_ipc = self.proxy.clone();
                let dl_cfg = Arc::clone(&self.download_config);
                let cur_page_url = Arc::new(Mutex::new(url.clone()));
                let cur_page_load = Arc::clone(&cur_page_url);
                #[cfg(not(target_os = "windows"))]
                let cur_page_perm = Arc::clone(&cur_page_url);
                #[cfg(not(target_os = "windows"))]
                let perm_cache_wk = Arc::clone(&self.perm_cache);
                let init_js = self.build_combined_init_script(&url);
                let shield_active_init = self.shield_active_for(&url);
                let shield_js_init = self.shield_script_for(&url, shield_active_init);
                let target = if url.is_empty() { "about:blank".to_string() } else { url.clone() };
                #[cfg(target_os = "windows")]
                let defer_http_nav = target.starts_with("http://") || target.starts_with("https://");
                #[cfg(not(target_os = "windows"))]
                let defer_http_nav = false;
                let initial_url = if defer_http_nav { "about:blank" } else { target.as_str() };
                let autoplay_on = self.settings.autoplay_policy == "allow";

                let mut builder = WebViewBuilder::new_with_web_context(&mut self.web_context)
                    .with_url(initial_url)
                    .with_autoplay(autoplay_on)
                    .with_initialization_script(&init_js)
                    .with_document_title_changed_handler(move |title| {
                        let _ = proxy_t.send_event(UserEvent::TabTitle { tab_id: tid_title.clone(), title });
                    })
                    .with_navigation_handler(move |next_url| {
                        if next_url.to_ascii_lowercase().starts_with("mailto:") {
                            let _ = proxy_n.send_event(UserEvent::MailtoLink { url: next_url });
                            return false;
                        }
                        // Never mutate URL/title/history here: subframes and failed navigations
                        // must not spoof the address bar or block main-frame sites.
                        true
                    })
                    .with_on_page_load_handler(move |ev, loaded_url| {
                        let prev = cur_page_load.lock().ok().map(|g| g.clone()).unwrap_or_default();
                        if !is_committable_main_frame_url(&prev, &loaded_url) {
                            return;
                        }
                        if let Ok(mut g) = cur_page_load.lock() {
                            *g = loaded_url.clone();
                        }
                        let finished = matches!(ev, wry::PageLoadEvent::Finished);
                        let _ = proxy_load.send_event(UserEvent::TabCommitted {
                            tab_id: tid_load.clone(),
                            url: loaded_url,
                            finished,
                        });
                    })
                    .with_new_window_req_handler(move |new_url, _features| {
                        if !new_url.is_empty() && new_url != "about:blank" {
                            let _ = proxy_nw.send_event(UserEvent::OpenUrlInNewTab(new_url));
                        }
                        wry::NewWindowResponse::Deny
                    })
                    .with_download_started_handler(move |dl_url, dl_path| {
                        let (dl_base, ask_each) = dl_cfg
                            .lock()
                            .ok()
                            .map(|g| (g.0.clone(), g.1))
                            .unwrap_or_else(|| (dirs::download_dir().unwrap_or_else(|| PathBuf::from(".")), false));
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
                        let final_dest = if ask_each {
                            let Some(chosen) = platform::save_path_native(&fname, Some(&dl_base), "Save Download As") else {
                                // Canceled by the user: tell the event loop first so the engine's
                                // follow-up failure callback (macOS) cannot claim another download.
                                let _ = proxy_dl_s.send_event(UserEvent::DownloadCanceled { url: dl_url });
                                return false;
                            };
                            PathBuf::from(chosen)
                        } else {
                            // Skips names taken by a finished file or another in-flight staging file.
                            vela_core::downloads::next_available_download_path(&dl_base, &fname)
                        };
                        let final_name = final_dest
                            .file_name()
                            .map(|f| f.to_string_lossy().to_string())
                            .unwrap_or(fname);
                        // Every platform (WebView2, WebKitGTK and macOS WKDownload) writes into
                        // `<final>.download`. The final name only appears after DownloadCompleted
                        // verifies and renames the file, so nobody can observe a partial file.
                        // macOS reports path=None on finish, so the event loop resolves the
                        // staging path from the DownloadEntry recorded here.
                        let staging_path = vela_core::downloads::staging_path_for(&final_dest);
                        // Never resume or append onto a stale partial left by an earlier run;
                        // WKDownload also refuses to start when the destination already exists.
                        if staging_path.is_file() {
                            let _ = std::fs::remove_file(&staging_path);
                        }
                        *dl_path = staging_path.clone();
                        // Uncompressed Content-Length captured from the response headers by the
                        // platform layer (WebView2 WebResourceResponseReceived, macOS decideDestination).
                        let expected_bytes = platform::take_expected_download_bytes(&dl_url);
                        let _ = proxy_dl_s.send_event(UserEvent::DownloadStarted {
                            url: dl_url,
                            filename: final_name,
                            path: staging_path.to_string_lossy().to_string(),
                            tab_id: tid_dl.clone(),
                            expected_bytes,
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
                                "login_outcome" => {
                                    let current_url = v.get("current_url").and_then(|x| x.as_str()).unwrap_or("").to_string();
                                    let has_visible_password = v.get("has_visible_password").and_then(|x| x.as_bool()).unwrap_or(false);
                                    let error_text = v.get("error_text").and_then(|x| x.as_str()).unwrap_or("").chars().take(500).collect();
                                    let _ = proxy_ipc.send_event(UserEvent::LoginOutcomeReported {
                                        tab_id: tid_ipc.clone(),
                                        current_url,
                                        has_visible_password,
                                        error_text,
                                    });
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
                                "dismiss_popups" => {
                                    let _ = proxy_ipc.send_event(UserEvent::DismissPopups);
                                }
                                "mailto" => {
                                    if let Some(u) = v.get("url").and_then(|x| x.as_str()) {
                                        let _ = proxy_ipc.send_event(UserEvent::MailtoLink { url: u.to_string() });
                                    }
                                }
                                "page_ctx" => {
                                    let cmd = v.get("cmd").and_then(|x| x.as_str()).unwrap_or("").to_string();
                                    if !cmd.is_empty() {
                                        let _ = proxy_ipc.send_event(UserEvent::PageContextAction {
                                            tab_id: tid_ipc.clone(),
                                            cmd,
                                            url: v.get("url").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                                            img_url: v.get("img_url").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                                            selection: v.get("selection").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                                            page_url: v.get("page_url").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                                        });
                                    }
                                }
                                "save_page_html" => {
                                    let title = v.get("title").and_then(|x| x.as_str()).unwrap_or("page").to_string();
                                    let html = v.get("html").and_then(|x| x.as_str()).unwrap_or("").to_string();
                                    let _ = proxy_ipc.send_event(UserEvent::SavePageHtml {
                                        tab_id: tid_ipc.clone(),
                                        title,
                                        html,
                                    });
                                }
                                "shortcut" => {
                                    if let Some(cmd) = v.get("cmd").and_then(|x| x.as_str())
                                        && !cmd.is_empty()
                                        && cmd.len() <= 32
                                    {
                                        let _ = proxy_ipc.send_event(UserEvent::Shortcut(cmd.to_string()));
                                    }
                                }
                                _ => {}
                            }
                        }
                    });

                #[cfg(target_os = "macos")]
                {
                    builder = builder.with_user_agent(SAFARI_UA);
                }

                #[cfg(not(target_os = "windows"))]
                {
                    builder = builder.with_permission_handler(move |kind| {
                        let perm_name = match kind {
                            wry::PermissionKind::Camera => "camera",
                            wry::PermissionKind::Microphone => "microphone",
                            _ => return wry::PermissionResponse::Default,
                        };
                        let cur = cur_page_perm.lock().ok().map(|g| g.clone()).unwrap_or_default();
                        let host = normalize_host(&cur);
                        if let Ok(map) = perm_cache_wk.lock()
                            && let Some(setting) = map.get(&(host, perm_name.to_string()))
                        {
                            return match setting.as_str() {
                                "allow" => wry::PermissionResponse::Allow,
                                "deny" => wry::PermissionResponse::Deny,
                                _ => wry::PermissionResponse::Default,
                            };
                        }
                        wry::PermissionResponse::Default
                    });
                }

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
                    None,
                )
                .map_err(|e| format!("{} WebView error: {e}", primary_core_label()))?;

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
                platform::apply_wk_content_rules_to_webview(&wv, shield_active_init);
                platform::webview_attach_download_metadata_handler(&wv);
                #[cfg(target_os = "windows")]
                {
                    let proxy_dl_i = self.proxy.clone();
                    platform::webview_attach_download_interrupt_handler(&wv, move |url| {
                        let _ = proxy_dl_i.send_event(UserEvent::DownloadInterrupted { url });
                    });
                    if defer_http_nav {
                        platform::webview_enable_network_then_navigate(&wv, &target);
                    }
                }
                // Fresh webview: drop any record left by a previous webview of this tab, then
                // register the replaceable shield script (private closure, no page globals).
                platform::unregister_shield_script(tab_id);
                platform::webview_set_shield_script(&wv, tab_id, &shield_js_init, false);
                platform::webview_attach_navigation_error_handler(&wv, move |failed_url, error| {
                    let _ = proxy_fail.send_event(UserEvent::TabNavFailed {
                        tab_id: tid_fail.clone(),
                        failed_url,
                        error,
                    });
                });
                let p_ab = self.proxy.clone();
                platform::webview_attach_adblock_handler(
                    &wv,
                    self.blocker.clone(),
                    cur_page_url.clone(),
                    move || {
                        let _ = p_ab.send_event(UserEvent::AdblockCountUpdated);
                    },
                );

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
                platform::webview_attach_context_menu(&wv, cm_spaces, true, move |action| {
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
                if self.gecko_setup.state != "ready" {
                    self.pending_gecko_tab_id = Some(tab_id.to_string());
                    if self.gecko_user_removed {
                        self.gecko_setup.state = "removed".to_string();
                        self.gecko_setup.user_removed = true;
                    } else {
                        self.start_gecko_setup(false);
                    }
                    self.overlay_view = Some("gecko_preparing".to_string());
                    self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                    self.push_overlay_js(
                        "view",
                        json!({ "view": "gecko_preparing", "snapshot": self.snapshot_json(window) }),
                    );
                    self.broadcast_state(window);
                    return Ok(());
                }
                if self.tabs[idx].sleep_state == TabSleepState::Active && self.firefox.has_tab(tab_id) {
                    self.tabs[idx].last_active_ms = now;
                    return Ok(());
                }
                let dock_ctx = Some(self.firefox_dock_ctx(window));
                self.firefox.set_preferred_source(self.gecko_setup.source.clone());
                self.firefox.open_or_navigate(tab_id, &url, &space_id, dock_ctx)?;
                if self.firefox.take_just_launched() {
                    self.maybe_show_gecko_window_notice();
                    // Refresh exact installed bytes after mark_health_check_passed ran.
                    if self.gecko_setup.source == "managed" {
                        let meta = vela_core::GeckoMeta::load(&self.data_dir);
                        if let Some(bytes) = meta.installed_bytes {
                            self.gecko_setup.installed_bytes = Some(bytes);
                            self.gecko_setup.installed_bytes_exact = true;
                        }
                        self.gecko_setup.update_pending_version = meta.pending_update_version;
                        if let Some(ver) = meta.installed_version {
                            self.gecko_setup.version = Some(ver);
                        }
                    }
                }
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

    pub(crate) fn activate_tab(
        &mut self,
        tab_id: &str,
        window: &Window,
        #[cfg(target_os = "linux")] gtk_fixed: &gtk::Fixed,
    ) -> Result<(), String> {
        self.hide_cmd_panel();
        let is_start_tab = self
            .tabs
            .iter()
            .find(|x| x.id == tab_id)
            .is_some_and(|t| t.url.is_empty() || t.url == "about:blank" || t.url == "vela://home");
        self.mark_onboarding_completed();
        if is_start_tab {
            self.active_tab_id = Some(tab_id.to_string());
            if self.split.active {
                self.split.primary_tab_id = Some(tab_id.to_string());
            }
            if let Some(t) = self.tabs.iter().find(|x| x.id == tab_id) {
                self.active_space_id = t.space_id.clone();
                self.space_last_tab.insert(t.space_id.clone(), tab_id.to_string());
            }
            self.overlay_view = Some("home".to_string());
            self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
            self.push_home_data();
            self.push_overlay_js(
                "view",
                json!({ "view": "home", "focus_search": false, "snapshot": self.snapshot_json(window) }),
            );
            self.refresh_ram();
            self.broadcast_state(window);
            return Ok(());
        }
        let needs_gecko_prep = self
            .tabs
            .iter()
            .find(|x| x.id == tab_id)
            .is_some_and(|t| t.engine == CoreEngine::Firefox && self.gecko_setup.state != "ready");
        if needs_gecko_prep {
            self.active_tab_id = Some(tab_id.to_string());
            if let Some(t) = self.tabs.iter().find(|x| x.id == tab_id) {
                self.active_space_id = t.space_id.clone();
                self.space_last_tab.insert(t.space_id.clone(), tab_id.to_string());
            }
            self.ensure_tab_loaded(tab_id, window, #[cfg(target_os = "linux")] gtk_fixed)?;
            return Ok(());
        }
        if self.overlay_view.take().is_some() {
            self.overlay_wv = None;
        }
        if self.settings.auto_pip_on_tab_switch
            && let Some(prev_id) = self.active_tab_id.clone()
            && prev_id != tab_id
        {
            self.eval_on_tab(
                &prev_id,
                "try{const v=Array.from(document.querySelectorAll('video')).find(x=>!x.paused&&!x.ended);if(v){if(typeof v.webkitSetPresentationMode==='function'){v.webkitSetPresentationMode('picture-in-picture');}else if(typeof v.requestPictureInPicture==='function'&&document.pictureInPictureElement!==v){v.requestPictureInPicture().catch(()=>{});}}}catch{}",
            );
        }
        self.ensure_tab_loaded(tab_id, window, #[cfg(target_os = "linux")] gtk_fixed)?;
        self.active_tab_id = Some(tab_id.to_string());
        let _ = self.db.set_setting_raw("last_active_tab_id", tab_id);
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

    pub(crate) fn is_focus_blocked(&self, url: &str) -> bool {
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

    pub(crate) fn sync_link_to_right_flags(&self) {
        let on = self.split.active && self.split.link_to_right;
        let primary = self.split.primary_tab_id.as_deref();
        for t in &self.tabs {
            let flag = on && Some(t.id.as_str()) == primary;
            let js = format!("try {{ window.__velaSetLinkToRight && window.__velaSetLinkToRight({flag}); }} catch {{}}");
            self.eval_on_tab(&t.id, &js);
        }
    }

    pub(crate) fn create_tab(
        &mut self,
        url: &str,
        engine: Option<CoreEngine>,
        group: TabGroupKind,
        window: &Window,
        #[cfg(target_os = "linux")] gtk_fixed: &gtk::Fixed,
    ) -> Result<String, String> {
        let engines = self.db.list_search_engines().unwrap_or_default();
        let mut resolved = if url.is_empty() {
            "about:blank".to_string()
        } else {
            vela_core::db::resolve_omnibox_input(url, &engines)
        };
        if self.settings.https_first && resolved.starts_with("http://") {
            let host = normalize_host(&resolved);
            let is_local = host.is_empty()
                || host == "localhost"
                || host == "127.0.0.1"
                || host == "[::1]"
                || host.ends_with(".local");
            if !is_local {
                resolved = format!("https://{}", &resolved["http://".len()..]);
            }
        }
        if self.is_focus_blocked(&resolved) {
            let h = normalize_host(&resolved);
            self.push_js(
                &self.sidebar_wv,
                "toast",
                json!({ "message": format!("Blocked by Focus Mode: {h} ({}+Shift+F to exit)", platform::modifier_key_label()) }),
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
            let label = if rule.engine == CoreEngine::Firefox { "Gecko" } else { primary_core_label() };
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

    pub(crate) fn switch_tab_engine(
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
            CoreEngine::Chrome => {
                if let Some(wv) = self.chrome_tabs.remove(tab_id) {
                    platform::unregister_navigation_error_handler(&wv);
                    platform::unregister_shield_script(tab_id);
                }
            }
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

    pub(crate) fn hibernate_tab(&mut self, tab_id: &str) {
        let Some(idx) = self.tabs.iter().position(|t| t.id == tab_id) else {
            return;
        };
        match self.tabs[idx].engine {
            CoreEngine::Chrome => {
                if let Some(wv) = self.chrome_tabs.remove(tab_id) {
                    platform::unregister_navigation_error_handler(&wv);
                    platform::unregister_shield_script(tab_id);
                }
            }
            CoreEngine::Firefox => { self.firefox.close_tab(tab_id); }
        }
        self.tabs[idx].sleep_state = TabSleepState::Hibernated;
        self.persist_tab(&self.tabs[idx]);
    }

    pub(crate) fn suspend_tab(&mut self, tab_id: &str, low_mem_only: bool) {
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

    pub(crate) fn trim_and_sleep_all_inactive(&mut self, window: &Window) -> usize {
        let mut protected: HashSet<String> = HashSet::new();
        if let Some(ref id) = self.active_tab_id { protected.insert(id.clone()); }
        if self.split.active {
            if let Some(ref id) = self.split.primary_tab_id { protected.insert(id.clone()); }
            if let Some(ref id) = self.split.secondary_tab_id { protected.insert(id.clone()); }
        }
        protected.extend(vela_core::downloads::active_download_tab_ids(&self.downloads));
        let ids: Vec<String> = self
            .tabs
            .iter()
            .filter(|t| !protected.contains(&t.id) && t.sleep_state != TabSleepState::Hibernated)
            .map(|t| t.id.clone())
            .collect();
        let hibernated_count = ids.len();
        for id in ids { self.hibernate_tab(&id); }
        if !self.firefox.has_awake_tabs() { self.firefox.shutdown(); }
        let mut trim_pids = vec![std::process::id()];
        trim_pids.extend(self.chrome_pids.iter().copied());
        ProcessMemoryInspector::trim_working_set(&ProcessMemoryInspector::collect_descendants(&trim_pids));
        self.refresh_ram();
        self.broadcast_state(window);
        hibernated_count
    }

    pub(crate) fn ensure_cmd_panel(
        &mut self,
        window: &Window,
        event_loop: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
    ) -> bool {
        if self.cmd_panel.is_some() {
            return true;
        }
        #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
        let mut wb = WindowBuilder::new()
            .with_title("Vela Command Bar")
            .with_decorations(false)
            .with_visible(false)
            .with_inner_size(LogicalSize::new(560.0, 350.0));
        #[cfg(target_os = "macos")]
        {
            wb = wb.with_transparent(true);
        }
        let Ok(cmd_window) = wb.build(event_loop) else {
            return false;
        };
        let cmd_raw = window_raw_handle_isize(&cmd_window);
        platform::set_window_owner(cmd_raw, window_raw_handle_isize(window));
        let is_dark = theme_is_dark(&self.settings.theme, &self.custom_themes);
        let eff_mat = effective_material(&self.settings.theme, &self.settings.window_material);
        let popup_mat = if eff_mat != "solid" { "acrylic" } else { "solid" };
        platform::apply_rounded_corners(cmd_raw);
        let cmd_glass = platform::apply_window_material(cmd_raw, popup_mat, is_dark);
        let (r, g, b) = theme_fallback_rgb(&self.settings.theme, &self.custom_themes);
        if !cmd_glass && !cfg!(target_os = "macos") {
            platform::set_window_bg_color(cmd_raw, r, g, b);
        }
        let chrome_rgba = if cmd_glass || cfg!(target_os = "macos") { (0, 0, 0, 0) } else { (r, g, b, 255) };
        let proxy_cmd = self.proxy.clone();
        let mut b = WebViewBuilder::new_with_web_context(&mut self.web_context)
            .with_custom_protocol("vela".into(), make_protocol_handler(self.appearance.clone()))
            .with_background_color(chrome_rgba)
            .with_url("vela://localhost/commandbar.html")
            .with_ipc_handler(move |req| {
                let _ = proxy_cmd.send_event(UserEvent::Ipc {
                    source: "commandbar".into(),
                    raw: req.body().clone(),
                });
            });
        #[cfg(target_os = "macos")]
        {
            b = b.with_transparent(true);
        }
        #[cfg(target_os = "windows")]
        {
            use wry::{Theme, WebViewBuilderExtWindows};
            b = b
                .with_additional_browser_args(SHARED_BROWSER_ARGS)
                .with_browser_extensions_enabled(true)
                .with_theme(if is_dark { Theme::Dark } else { Theme::Light });
        }
        #[cfg(target_os = "linux")]
        {
            use tao::platform::unix::WindowExtUnix;
            use wry::WebViewBuilderExtUnix;
            if let Some(vbox) = cmd_window.default_vbox()
                && let Ok(cmd_wv) = b.build_gtk(vbox)
            {
                let _ = cmd_wv.zoom(self.ui_zoom_scale());
                self.cmd_panel = Some((cmd_window, cmd_wv));
                return true;
            }
            return false;
        }
        #[cfg(not(target_os = "linux"))]
        if let Ok(cmd_wv) = b.build(&cmd_window) {
            let _ = cmd_wv.zoom(self.ui_zoom_scale());
            self.cmd_panel = Some((cmd_window, cmd_wv));
            return true;
        }
        false
    }

    pub(crate) fn hide_cmd_panel(&mut self) {
        self.omni_popup_open = false;
        self.cmd_visible = false;
        self.cmd_opened_at = None;
        if let Some((ref cw, ref wv)) = self.cmd_panel {
            cw.set_visible(false);
            platform::hide_window_native(window_raw_handle_isize(cw));
            platform::webview_set_low_memory(wv, true);
        }
    }

    /// Whether the shield is active for a page (URL or host). Decided in Rust only; the page
    /// never sees or influences this state.
    pub(crate) fn shield_active_for(&self, url_or_host: &str) -> bool {
        let norm = normalize_host(url_or_host);
        if !self.blocker.is_enabled() {
            return false;
        }
        if norm.is_empty() {
            return true;
        }
        let compat = self.site_prefs.iter().find(|p| p.host == norm).is_some_and(|p| p.compat_mode);
        !compat && !self.blocker.is_host_allowlisted(&norm)
    }

    /// Marker-tagged document-start shield script for a page. Inactive pages get the bare
    /// marker (no hooks, no globals); active pages get the private-closure hooks plus the
    /// host's cosmetic CSS. Paused hosts are also checked inside the closure, so a script
    /// that outlives a cross-host navigation never blocks on a paused site.
    pub(crate) fn shield_script_for(&self, url_or_host: &str, active: bool) -> String {
        if !active {
            return self.blocker.shield_script_for_state(false);
        }
        let host = normalize_host(url_or_host);
        let compat_hosts: Vec<String> = self
            .site_prefs
            .iter()
            .filter(|p| p.compat_mode)
            .map(|p| p.host.clone())
            .collect();
        let cosmetic_css = self.blocker.cosmetic_css_for_host(&host);
        let cosmetic = (!host.is_empty() && !cosmetic_css.is_empty()).then_some((host.as_str(), cosmetic_css.as_str()));
        self.blocker.shield_script_with_context(true, &compat_hosts, cosmetic)
    }

    /// Applies the current shield state to one tab: network rule lists plus the replaceable
    /// document-start script. `reload_after` reloads the page so the new state takes effect
    /// immediately (hooks already installed in the current document cannot be removed).
    pub(crate) fn apply_shield_to_tab(&self, tab_id: &str, url_or_host: &str, reload_after: bool) {
        let active = self.shield_active_for(url_or_host);
        if let Some(wv) = self.chrome_tabs.get(tab_id) {
            platform::apply_wk_content_rules_to_webview(wv, active);
            let js = self.shield_script_for(url_or_host, active);
            platform::webview_set_shield_script(wv, tab_id, &js, reload_after);
        } else if reload_after {
            self.eval_on_tab(tab_id, "location.reload();");
        }
    }

    /// Tab ids currently on screen (active tab plus split panes).
    pub(crate) fn visible_tab_ids(&self) -> HashSet<String> {
        let mut ids = HashSet::new();
        if let Some(ref id) = self.active_tab_id {
            ids.insert(id.clone());
        }
        if self.split.active {
            if let Some(ref id) = self.split.primary_tab_id {
                ids.insert(id.clone());
            }
            if let Some(ref id) = self.split.secondary_tab_id {
                ids.insert(id.clone());
            }
        }
        ids
    }

    /// Re-applies the shield to every tab after a global change. Visible tabs reload so the
    /// change is effective on screen at once; background tabs pick it up on next load.
    pub(crate) fn apply_shield_to_all_tabs(&self) {
        let visible = self.visible_tab_ids();
        for t in &self.tabs {
            self.apply_shield_to_tab(&t.id, &t.url, visible.contains(&t.id));
        }
    }

    pub(crate) fn push_cmd_open_payload(&self) {
        let Some((_, cmd_wv)) = self.cmd_panel.as_ref() else {
            return;
        };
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
                "firefox_available": self.firefox_available,
                "os_name": platform::os_display_name(),
                "mod_key": platform::modifier_key_label(),
                "theme": self.settings.theme,
                "window_material": self.settings.window_material,
                "ui_zoom_pct": self.settings.ui_zoom_pct,
                "supports_native_glass": platform::supports_native_glass(),
                "custom_theme": self.active_custom_theme()
            }),
        );
    }

    pub(crate) fn toggle_command_bar(
        &mut self,
        window: &Window,
        show: bool,
        event_loop: Option<&tao::event_loop::EventLoopWindowTarget<UserEvent>>,
    ) {
        self.cmd_visible = show;
        if show {
            if self.cmd_panel.is_none()
                && let Some(elwt) = event_loop
            {
                let _ = self.ensure_cmd_panel(window, elwt);
            }
            let Some((cmd_window, cmd_wv)) = self.cmd_panel.as_ref() else {
                self.cmd_visible = false;
                return;
            };
            self.omni_popup_open = false;
            self.cmd_opened_at = Some(std::time::Instant::now());
            platform::webview_set_low_memory(cmd_wv, false);
            let scale = window.scale_factor();
            let inner_pos = window
                .inner_position()
                .unwrap_or_else(|_| window.outer_position().unwrap_or_default());
            let win_size = window.inner_size().to_logical::<f64>(scale);
            let cw = (win_size.width - 32.0).clamp(320.0, 640.0);
            let ch = (win_size.height - 120.0).clamp(240.0, 420.0);
            let x = (inner_pos.x as f64 / scale) + ((win_size.width - cw) / 2.0).max(8.0);
            let y = (inner_pos.y as f64 / scale) + 84.0;
            cmd_window.set_inner_size(LogicalSize::new(cw, ch));
            let _ = cmd_wv.set_bounds(Rect {
                position: LogicalPosition::new(0, 0).into(),
                size: LogicalSize::new(cw, ch).into(),
            });
            cmd_window.set_outer_position(LogicalPosition::new(x, y));
            cmd_window.set_visible(true);
            cmd_window.set_focus();
            let _ = cmd_wv.focus();
            self.push_cmd_open_payload();
        } else {
            self.hide_cmd_panel();
        }
    }

    pub(crate) fn open_float_window(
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
        let bar_h = self.effective_float_bar_h(is_peek);
        let ppos = parent.outer_position().unwrap_or_default();
        let pscale = parent.scale_factor();
        let psize = parent.inner_size().to_logical::<f64>(pscale);
        let (w, h, title, bar_url) = if is_peek {
            let pw = (psize.width * 0.72).clamp(480.0, 920.0);
            let ph = (psize.height * 0.80).clamp(420.0, 660.0);
            (pw, ph, "Vela Peek", "vela://localhost/peek.html")
        } else {
            (520.0, 680.0, "Vela Mini", "vela://localhost/mini.html")
        };
        let sb_clear = if is_peek && !self.sidebar_collapsed && psize.width >= 760.0 {
            self.sidebar_width as f64 + 16.0
        } else {
            0.0
        };
        let content_w = (psize.width - sb_clear).max(w);
        let fx = (ppos.x as f64 / pscale) + sb_clear + (content_w - w) / 2.0;
        let fy = (ppos.y as f64 / pscale) + (psize.height - h) / 2.0;

        let mut fw_builder = WindowBuilder::new()
            .with_title(title)
            .with_always_on_top(true)
            .with_position(LogicalPosition::new(fx.max(40.0), fy.max(40.0)))
            .with_inner_size(LogicalSize::new(w, h));
        #[cfg(not(target_os = "macos"))]
        {
            fw_builder = fw_builder.with_decorations(false);
        }
        #[cfg(target_os = "macos")]
        {
            use tao::platform::macos::WindowBuilderExtMacOS;
            fw_builder = fw_builder
                .with_decorations(true)
                .with_titlebar_transparent(true)
                .with_title_hidden(true)
                .with_fullsize_content_view(true)
                .with_traffic_light_inset(LogicalPosition::new(12.0_f64, (bar_h - 16.0_f64).max(16.0_f64)));
        }
        let fw = fw_builder.build(event_loop).map_err(|e| e.to_string())?;
        let fw_raw = window_raw_handle_isize(&fw);
        let is_dark = theme_is_dark(&self.settings.theme, &self.custom_themes);
        let eff_mat = effective_material(&self.settings.theme, &self.settings.window_material);
        platform::apply_rounded_corners(fw_raw);
        let fw_glass = platform::apply_window_material(fw_raw, eff_mat, is_dark);
        let (r, g, b) = theme_fallback_rgb(&self.settings.theme, &self.custom_themes);
        if !fw_glass {
            platform::set_window_bg_color(fw_raw, r, g, b);
        }
        #[cfg(target_os = "macos")]
        {
            fw.set_theme(Some(if is_dark {
                tao::window::Theme::Dark
            } else {
                tao::window::Theme::Light
            }));
            if !fw_glass {
                fw.set_background_color(Some((r, g, b, 255)));
            }
        }
        let chrome_rgba = if fw_glass { (0, 0, 0, 0) } else { (r, g, b, 255) };

        let proxy_b = self.proxy.clone();
        let src = if is_peek { "peek" } else { "mini" };
        let bar_builder = WebViewBuilder::new_with_web_context(&mut self.web_context)
            .with_custom_protocol("vela".into(), make_protocol_handler(self.appearance.clone()))
            .with_background_color(chrome_rgba)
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
            use wry::{Theme, WebViewBuilderExtWindows};
            bar_builder
                .with_additional_browser_args(SHARED_BROWSER_ARGS)
                .with_browser_extensions_enabled(true)
                .with_theme(if is_dark { Theme::Dark } else { Theme::Light })
                .build_as_child(&fw)
                .map_err(|e| e.to_string())?
        };
        #[cfg(target_os = "macos")]
        let bar_wv = {
            let wv = bar_builder
                .with_transparent(true)
                .build_as_child(&fw)
                .map_err(|e| e.to_string())?;
            apply_chrome_webview_appearance(&wv, chrome_rgba, is_dark);
            wv
        };
        #[cfg(target_os = "linux")]
        let bar_wv = {
            use wry::WebViewBuilderExtUnix;
            bar_builder.build_gtk(&fw_fixed).map_err(|e| e.to_string())?
        };

        let content_builder = WebViewBuilder::new_with_web_context(&mut self.web_context)
            .with_url(&resolved)
            .with_autoplay(self.settings.autoplay_policy == "allow")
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
        let content_wv = content_builder
            .with_user_agent(SAFARI_UA)
            .build_as_child(&fw)
            .map_err(|e| e.to_string())?;
        #[cfg(target_os = "linux")]
        let content_wv = {
            use wry::WebViewBuilderExtUnix;
            content_builder.build_gtk(&fw_fixed).map_err(|e| e.to_string())?
        };

        let _ = bar_wv.zoom(self.ui_zoom_scale());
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

    pub(crate) fn run_governor_tick(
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
                        if let Some(wv) = self.chrome_tabs.remove(&t.id) {
                            platform::unregister_navigation_error_handler(&wv);
                            platform::unregister_shield_script(&t.id);
                        }
                        self.firefox.close_tab(&t.id);
                    }
                }
                self.tabs = self.db.list_tabs().unwrap_or_default();
                self.broadcast_state(window);
            }
        }

        // Check 24h background Gecko update (ONLY for managed copy, never user's Firefox).
        if self.gecko_setup.source == "managed"
            && !self.gecko_user_removed
            && !self.gecko_manager.is_busy()
        {
            let meta = vela_core::GeckoMeta::load(&self.data_dir);
            if now.saturating_sub(meta.last_update_check_ms) >= vela_core::gecko_setup::UPDATE_CHECK_INTERVAL_MS {
                self.start_gecko_update_check(false);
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
        // Suspending or hibernating a tab tears down its engine view and aborts any
        // in-flight download, so tabs that own an active download are skipped.
        let downloading_tabs = vela_core::downloads::active_download_tab_ids(&self.downloads);
        let mut changed = false;
        for act in actions {
            match act {
                RamGovernorAction::SoftSuspend { tab_id }
                | RamGovernorAction::LowMemoryTarget { tab_id }
                | RamGovernorAction::DeepHibernate { tab_id }
                    if downloading_tabs.contains(&tab_id) => {}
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

    pub(crate) fn start_gecko_setup(&mut self, override_metered: bool) {
        if self.gecko_setup.state == "ready" || self.gecko_manager.is_busy() {
            return;
        }
        self.gecko_auto_setup_started = true;
        let proxy = self.proxy.clone();
        let notice_shown = self.gecko_window_notice_shown;
        let started = self.gecko_manager.spawn_setup(
            Arc::clone(&self.rt),
            override_metered,
            notice_shown,
            move |status| {
                let _ = proxy.send_event(UserEvent::GeckoSetupUpdated(status));
            },
        );
        if started {
            self.gecko_setup.state = "checking".to_string();
            self.gecko_setup.error_message = None;
            self.gecko_setup.user_removed = false;
        }
    }

    pub(crate) fn start_gecko_update_check(&mut self, force: bool) {
        if self.gecko_setup.source != "managed" || self.gecko_user_removed {
            return;
        }
        if !force && self.gecko_manager.is_busy() {
            return;
        }
        let proxy = self.proxy.clone();
        let notice_shown = self.gecko_window_notice_shown;
        self.gecko_manager.spawn_update_check(notice_shown, move |status| {
            let _ = proxy.send_event(UserEvent::GeckoSetupUpdated(status));
        });
    }

    pub(crate) fn maybe_show_gecko_window_notice(&mut self) {
        if !vela_core::separate_window_platform() || self.gecko_window_notice_shown {
            return;
        }
        self.gecko_window_notice_shown = true;
        self.gecko_setup.window_notice_shown = true;
        let _ = self.db.set_setting_raw("gecko_window_notice_shown", "true");
        let os_label = if cfg!(target_os = "macos") { "macOS" } else { "Linux" };
        self.push_js(
            &self.sidebar_wv,
            "toast",
            json!({
                "message": format!("Gecko opens in a separate window on {os_label}, synced with Vela tabs and Spaces.")
            }),
        );
    }

    pub(crate) fn on_gecko_setup_updated(
        &mut self,
        mut status: GeckoSetupStatus,
        window: &Window,
        #[cfg(target_os = "linux")] gtk_fixed: &gtk::Fixed,
    ) {
        status.window_notice_shown = self.gecko_window_notice_shown;
        status.user_removed = self.gecko_user_removed && status.state == "removed";
        if status.state == "ready" {
            self.firefox.set_preferred_source(status.source.clone());
        }
        self.gecko_setup = status.clone();
        if self.overlay_view.as_deref() == Some("gecko_preparing") {
            self.push_overlay_js("gecko_setup", serde_json::to_value(&status).unwrap_or_else(|_| json!({})));
        }
        if status.state == "ready"
            && let Some(tid) = self.pending_gecko_tab_id.take()
            && self.tabs.iter().any(|t| t.id == tid && t.engine == CoreEngine::Firefox)
        {
            if self.overlay_view.as_deref() == Some("gecko_preparing") {
                self.overlay_view = None;
                self.overlay_wv = None;
            }
            let _ = self.activate_tab(&tid, window, #[cfg(target_os = "linux")] gtk_fixed);
            return;
        }
        self.broadcast_state(window);
    }

}

#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod assets;
mod automation;
mod cli;
mod distiller_client;
mod engines;
mod ipc;
mod platform;
mod state;

use assets::{
    AppearanceSnapshot, PRIVATE_SPACE_ID, TOPBAR_H, build_styled_webview, effective_material,
    is_safe_zap_selector, make_protocol_handler, normalize_theme_id, theme_fallback_rgb,
    theme_is_dark, window_raw_handle_isize,
};
use automation::{SharedTelemetry, start_mcp_server};
use chrono::Utc;
use cli::{
    UserEvent, parse_cli, start_single_instance_listener, try_forward_to_existing_instance,
};
use distiller_client::run_external_distiller;
use dpi::{LogicalPosition, LogicalSize};
use engines::FirefoxCoreHost;
use serde_json::{Value, json};
use state::{VelaState, apply_chrome_webview_appearance};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use tokio::runtime::Runtime;
use uuid::Uuid;
use vela_core::adblock::{is_committable_main_frame_url, normalize_host};
use vela_core::models::*;
use vela_core::{
    LoginOutcomeObservation, LoginOutcomeVerdict, ProcessMemoryInspector, TrackerBlocker,
    VelaDatabase, detect_firefox_binary, evaluate_login_outcome,
};
use wry::{Rect, WebContext, WebViewBuilder};

fn main() {
    if std::env::args().any(|a| a == "--probe-macos-apis") {
        platform::run_macos_api_probe();
        return;
    }
    let cli = parse_cli();
    if !cli.no_single_instance && try_forward_to_existing_instance(&cli.data_dir, &cli.open_urls, &cli.mini_url) {
        return;
    }
    if let Err(err) = platform::ensure_healthy_webview2_runtime() {
        platform::show_webview2_fatal_error(&err);
        std::process::exit(1);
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
    #[cfg(target_os = "macos")]
    let _macos_menu = platform::init_macos_menu(proxy.clone());

    let init_w = settings.window_width.clamp(640, 3840) as f64;
    let init_h = settings.window_height.clamp(480, 2160) as f64;
    let init_sb_w = settings.sidebar_width.clamp(200, 360);
    let init_sb_collapsed = settings.sidebar_collapsed;

    let mut win_builder = WindowBuilder::new()
        .with_title("Vela")
        .with_inner_size(LogicalSize::new(init_w, init_h))
        .with_min_inner_size(LogicalSize::new(400.0, 480.0));
    #[cfg(not(target_os = "macos"))]
    {
        win_builder = win_builder.with_decorations(false);
    }
    #[cfg(target_os = "macos")]
    {
        use tao::platform::macos::WindowBuilderExtMacOS;
        let init_tbh = ((TOPBAR_H as f64) * (clamp_ui_zoom_pct(settings.ui_zoom_pct) as f64 / 100.0_f64))
            .round()
            .clamp(29.0_f64, 58.0_f64);
        let init_tl_y = if init_tbh < 34.0_f64 {
            (init_tbh - 18.0_f64).max(9.0_f64)
        } else {
            (init_tbh - 16.0_f64).max(12.0_f64)
        };
        win_builder = win_builder
            .with_decorations(true)
            .with_titlebar_transparent(true)
            .with_title_hidden(true)
            .with_fullsize_content_view(true)
            .with_traffic_light_inset(LogicalPosition::new(12.0_f64, init_tl_y));
    }
    if let (Some(wx), Some(wy)) = (settings.window_x, settings.window_y)
        && (-2000..=8000).contains(&wx) && (-100..=4000).contains(&wy)
    {
        win_builder = win_builder.with_position(LogicalPosition::new(wx as f64, wy as f64));
    }
    let window = win_builder.build(&event_loop).expect("main window");
    if settings.window_maximized {
        window.set_maximized(true);
    }
    let custom_themes = db.list_custom_themes().unwrap_or_default();
    let raw_hwnd = window_raw_handle_isize(&window);
    platform::apply_rounded_corners(raw_hwnd);
    let init_dark = theme_is_dark(&settings.theme, &custom_themes);
    let (init_r, init_g, init_b) = theme_fallback_rgb(&settings.theme, &custom_themes);
    let init_eff_mat = effective_material(&settings.theme, &settings.window_material);
    let init_glass_on = platform::apply_window_material(raw_hwnd, init_eff_mat, init_dark);
    if !init_glass_on {
        platform::set_window_bg_color(raw_hwnd, init_r, init_g, init_b);
    }
    #[cfg(target_os = "macos")]
    {
        window.set_theme(Some(if init_dark {
            tao::window::Theme::Dark
        } else {
            tao::window::Theme::Light
        }));
        if !init_glass_on {
            window.set_background_color(Some((init_r, init_g, init_b, 255)));
        }
    }
    let init_chrome_rgba = if init_glass_on {
        (0, 0, 0, 0)
    } else {
        (init_r, init_g, init_b, 255)
    };
    let appearance = Arc::new(Mutex::new(AppearanceSnapshot {
        theme: normalize_theme_id(&settings.theme).to_string(),
        material: init_eff_mat.to_string(),
        native_glass: platform::supports_native_glass(),
    }));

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
    let sidebar_wv = match build_styled_webview(
        WebViewBuilder::new_with_web_context(&mut web_context)
            .with_custom_protocol("vela".into(), make_protocol_handler(appearance.clone()))
            .with_url("vela://localhost/sidebar.html")
            .with_ipc_handler(move |req| {
                let _ = proxy_sb.send_event(UserEvent::Ipc { source: "sidebar".into(), raw: req.body().clone() });
            }),
        &window,
        #[cfg(target_os = "linux")]
        &gtk_fixed,
        Rect { position: LogicalPosition::new(0, 0).into(), size: LogicalSize::new(256, 820).into() },
        Some(init_chrome_rgba),
    ) {
        Ok(wv) => wv,
        Err(e) => {
            platform::show_webview2_fatal_error(&format!("Could not initialize sidebar WebView: {e}"));
            std::process::exit(1);
        }
    };
    apply_chrome_webview_appearance(&sidebar_wv, init_chrome_rgba, init_dark);
    if let Ok(exts) = db.list_extensions() {
        for ext in exts {
            if ext.enabled
                && ext.kind == "chrome_unpacked"
                && let Some(ref p) = ext.install_path
                && std::path::Path::new(p).is_dir()
            {
                let _ = platform::webview_add_extension(&sidebar_wv, p);
            }
        }
    }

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
    let topbar_wv = match build_styled_webview(
        WebViewBuilder::new_with_web_context(&mut web_context)
            .with_custom_protocol("vela".into(), make_protocol_handler(appearance.clone()))
            .with_url("vela://localhost/topbar.html")
            .with_ipc_handler(move |req| {
                let _ = proxy_tb.send_event(UserEvent::Ipc { source: "topbar".into(), raw: req.body().clone() });
            }),
        &window,
        #[cfg(target_os = "linux")]
        &gtk_fixed,
        Rect { position: LogicalPosition::new(256, 0).into(), size: LogicalSize::new(1024, TOPBAR_H).into() },
        Some(init_chrome_rgba),
    ) {
        Ok(wv) => wv,
        Err(e) => {
            platform::show_webview2_fatal_error(&format!("Could not initialize topbar WebView: {e}"));
            std::process::exit(1);
        }
    };
    apply_chrome_webview_appearance(&topbar_wv, init_chrome_rgba, init_dark);

    let p_tb_sc = proxy.clone();
    platform::webview_attach_accelerators(
        &topbar_wv,
        fullscreen_flag.clone(),
        custom_shortcuts.clone(),
        move |cmd| {
            let _ = p_tb_sc.send_event(UserEvent::Shortcut(cmd.to_string()));
        },
    );

    let ff_bin = detect_firefox_binary();
    let gecko_user_removed = matches!(
        db.get_setting_raw("gecko_user_removed").ok().flatten().as_deref(),
        Some("true") | Some("1")
    );
    let gecko_window_notice_shown = matches!(
        db.get_setting_raw("gecko_window_notice_shown").ok().flatten().as_deref(),
        Some("true") | Some("1")
    );
    let gecko_manager = Arc::new(vela_core::GeckoSetupManager::new(cli.data_dir.clone()));
    let gecko_setup = gecko_manager.initial_status(gecko_user_removed, gecko_window_notice_shown);
    let spaces = db.list_spaces().unwrap_or_default();
    let folders = db.list_folders().unwrap_or_default();
    let tabs = db.list_tabs().unwrap_or_default();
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
    let chrome_ok = true;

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

    if !gecko_user_removed && gecko_setup.state == "idle" {
        let proxy_gecko = proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(3));
            let _ = proxy_gecko.send_event(UserEvent::GeckoStartAutoSetup);
        });
    }

    let mut chrome_pids = HashSet::new();
    if let Some(pid) = platform::webview_browser_pid(&sidebar_wv) {
        chrome_pids.insert(pid);
    }

    let rt_for_state = Arc::clone(&rt);
    let mut firefox = FirefoxCoreHost::new(rt, cli.data_dir.clone());
    if gecko_setup.state == "ready" {
        firefox.set_preferred_source(gecko_setup.source.clone());
    }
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
    let dl_init_dir = if !settings.download_dir.trim().is_empty() {
        std::path::PathBuf::from(settings.download_dir.trim())
    } else {
        dirs::download_dir().unwrap_or_else(|| cli.data_dir.join("downloads"))
    };
    let download_config = Arc::new(Mutex::new((dl_init_dir, settings.ask_download_location)));
    blocker.set_strict(settings.strict_tracking_protection);
    if !settings.custom_filter_rules.trim().is_empty() {
        let _ = blocker.load_custom_rules(&settings.custom_filter_rules);
    }
    let last_active_tab_saved = db.get_setting_raw("last_active_tab_id").ok().flatten();
    let auto_update_enabled = settings.auto_update_check;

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
        firefox_available: true,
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
        pending_download_cancels: Vec::new(),
        zap_armed_tab_id: None,
        clip_armed_tab_id: None,
        clip_mode: "raw".to_string(),
        is_fullscreen: false,
        html_fullscreen: false,
        always_on_top: false,
        fullscreen_flag,
        custom_shortcuts,
        perm_cache,
        pending_autofill: None,
        pending_save_login: None,
        pending_login_candidate: None,
        login_candidate_gen: 0,
        last_ab_broadcast: std::time::Instant::now(),
        parity_report: None,
        focus_mode: false,
        pending_auto_heal: None,
        omni_popup_open: false,
        last_navigate_at: None,
        last_geom_save: std::time::Instant::now(),
        instance_port_file,
        prev_non_private_space_id,
        mcp_handle,
        appearance,
        find_open: false,
        download_config,
        custom_tab_titles: HashSet::new(),
        save_page_armed_tab_id: None,
        failed_tab_ids: HashSet::new(),
        rt: rt_for_state,
        gecko_setup,
        gecko_manager,
        gecko_user_removed,
        gecko_window_notice_shown,
        gecko_auto_setup_started: false,
        pending_gecko_tab_id: None,
        update_status: None,
        update_install: vela_core::updater::UpdateInstallState::idle(),
        update_cancel: Arc::new(AtomicBool::new(false)),
    };

    {
        let p_ab_ready = state.proxy.clone();
        platform::sync_network_adblock_rules(&state.blocker, move |_count| {
            let _ = p_ab_ready.send_event(UserEvent::AdblockRulesReady);
        });
    }

    if auto_update_enabled {
        let p_upd = state.proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(4));
            let res = vela_core::updater::check_latest_release(env!("CARGO_PKG_VERSION"));
            if res.status == "update_available" {
                let _ = p_upd.send_event(UserEvent::UpdateCheckFinished(res));
            }
        });
    }

    state.apply_theme_to_window(&window);
    state.apply_ui_zoom(&window, #[cfg(target_os = "linux")] &gtk_fixed);
    state.refresh_ram();
    state.broadcast_state(&window);

    let pending_mini = cli.mini_url;
    let pending_open_urls = cli.open_urls;
    let mut mini_opened = false;
    let mut startup_urls_opened = false;
    let mut startup_restore_done = false;

    event_loop.run(move |event, elwt, control_flow| {
        #[cfg(target_os = "macos")]
        let _ = &_macos_menu;
        *control_flow = ControlFlow::Wait;
        if !startup_restore_done {
            startup_restore_done = true;
            if state.onboarding_completed
                && state.settings.startup_behavior == "restore"
                && pending_open_urls.is_empty()
                && pending_mini.is_none()
            {
                let restore_tid = last_active_tab_saved
                    .as_deref()
                    .filter(|id| state.tabs.iter().any(|t| t.id == *id && !t.url.is_empty() && t.url != "about:blank" && t.url != "vela://home"))
                    .map(str::to_string)
                    .or_else(|| {
                        state.tabs.iter()
                            .find(|t| t.space_id == state.active_space_id && !t.url.is_empty() && t.url != "about:blank" && t.url != "vela://home")
                            .map(|t| t.id.clone())
                    });
                if let Some(tid) = restore_tid {
                    let _ = state.activate_tab(&tid, &window, #[cfg(target_os = "linux")] &gtk_fixed);
                }
            }
        }
        if !mini_opened && let Some(ref u) = pending_mini {
            mini_opened = true;
            let _ = state.open_float_window(false, u, state.settings.default_engine, elwt, &window);
        }
        if !startup_urls_opened && !pending_open_urls.is_empty() {
            startup_urls_opened = true;
            for u in &pending_open_urls {
                if state.settings.external_links_mini {
                    let _ = state.open_float_window(false, u, state.settings.default_engine, elwt, &window);
                } else {
                    let _ = state.create_tab(u, None, TabGroupKind::Today, &window, #[cfg(target_os = "linux")] &gtk_fixed);
                }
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
                    if state.omni_popup_open {
                        state.hide_cmd_panel();
                    }
                    state.layout_viewports(&window, #[cfg(target_os = "linux")] &gtk_fixed);
                    if state.last_geom_save.elapsed() > Duration::from_millis(1200) {
                        state.last_geom_save = std::time::Instant::now();
                        state.persist_window_geometry(&window);
                    }
                } else if let Some(ref pk) = state.peek_win
                    && pk.window.id() == window_id
                {
                    let scale = pk.window.scale_factor();
                    let sz = pk.window.inner_size().to_logical::<f64>(scale);
                    let w = sz.width.max(200.0);
                    let h = sz.height.max(160.0);
                    let bar_h = state.effective_float_bar_h(true);
                    let _ = pk.bar_wv.set_bounds(Rect {
                        position: LogicalPosition::new(0.0, 0.0).into(),
                        size: LogicalSize::new(w, bar_h).into(),
                    });
                    let _ = pk.content_wv.set_bounds(Rect {
                        position: LogicalPosition::new(0.0, bar_h).into(),
                        size: LogicalSize::new(w, (h - bar_h).max(100.0)).into(),
                    });
                } else if let Some(ref mn) = state.mini_win
                    && mn.window.id() == window_id
                {
                    let scale = mn.window.scale_factor();
                    let sz = mn.window.inner_size().to_logical::<f64>(scale);
                    let w = sz.width.max(200.0);
                    let h = sz.height.max(160.0);
                    let bar_h = state.effective_float_bar_h(false);
                    let _ = mn.bar_wv.set_bounds(Rect {
                        position: LogicalPosition::new(0.0, 0.0).into(),
                        size: LogicalSize::new(w, bar_h).into(),
                    });
                    let _ = mn.content_wv.set_bounds(Rect {
                        position: LogicalPosition::new(0.0, bar_h).into(),
                        size: LogicalSize::new(w, (h - bar_h).max(100.0)).into(),
                    });
                }
            }
            Event::WindowEvent { window_id, event: WindowEvent::Focused(true), .. } => {
                if window_id == window.id() {
                    state.apply_theme_to_window(&window);
                }
            }
            Event::WindowEvent { window_id, event: WindowEvent::Focused(false), .. } => {
                if window_id == window.id() && state.omni_popup_open {
                    let cmd_fg = state
                        .cmd_panel
                        .as_ref()
                        .is_some_and(|(cw, _)| platform::is_window_foreground(window_raw_handle_isize(cw)));
                    if !cmd_fg {
                        state.hide_cmd_panel();
                    }
                } else if state.cmd_panel.as_ref().is_some_and(|(w, _)| w.id() == window_id) {
                    if state.omni_popup_open {
                        state.hide_cmd_panel();
                    } else if state.cmd_visible
                        && state.cmd_opened_at.is_none_or(|t| t.elapsed() > Duration::from_millis(500))
                    {
                        state.toggle_command_bar(&window, false, None);
                    }
                }
            }
            Event::UserEvent(UserEvent::Ipc { raw, .. }) => {
                if let Ok(val) = serde_json::from_str::<Value>(&raw)
                    && let Some(action) = val.get("action").and_then(|v| v.as_str())
                {
                    let _ = state.handle_action(action, &val, &window, elwt, #[cfg(target_os = "linux")] &gtk_fixed);
                }
            }
            Event::UserEvent(UserEvent::DismissPopups) => {
                if state.omni_popup_open {
                    state.hide_cmd_panel();
                }
            }
            Event::UserEvent(UserEvent::TabTitle { tab_id, title }) => {
                if state.custom_tab_titles.contains(&tab_id) {
                    // Preserve user-renamed title until the tab navigates elsewhere.
                } else if state.failed_tab_ids.contains(&tab_id) {
                    // Preserve explicit failure title while error page is shown.
                } else if let Some(t) = state.tabs.iter_mut().find(|x| x.id == tab_id) {
                    let trimmed = title.trim();
                    let next_title = if trimmed.is_empty() {
                        if t.url.starts_with("http://") || t.url.starts_with("https://") {
                            let h = normalize_host(&t.url);
                            if h.is_empty() { t.url.clone() } else { h }
                        } else {
                            t.title.clone()
                        }
                    } else {
                        trimmed.to_string()
                    };
                    if !next_title.is_empty() && t.title != next_title {
                        t.title = next_title;
                        if t.space_id != PRIVATE_SPACE_ID {
                            let _ = state.db.upsert_tab(t);
                            let _ = state.db.update_history_title(&t.url, &t.title);
                        }
                        state.broadcast_state(&window);
                    }
                }
            }
            Event::UserEvent(UserEvent::TabCommitted { tab_id, url, .. }) => {
                let is_failed_err_doc =
                    state.failed_tab_ids.contains(&tab_id) && url.trim().eq_ignore_ascii_case("about:blank");
                if is_failed_err_doc {
                    // Ignore loadHTMLString's about:blank commit for our native error page.
                } else if let Some(idx) = state.tabs.iter().position(|x| x.id == tab_id) {
                    let prev_url = state.tabs[idx].url.clone();
                    if is_committable_main_frame_url(&prev_url, &url) {
                        state.failed_tab_ids.remove(&tab_id);
                        let is_priv = state.tabs[idx].space_id == PRIVATE_SPACE_ID;
                        let url_changed = prev_url != url;
                        if url_changed {
                            state.custom_tab_titles.remove(&tab_id);
                        }
                        let old_host = normalize_host(&prev_url);
                        let new_host = normalize_host(&url);
                        state.tabs[idx].url = url.clone();
                        let title_is_raw_url = state.tabs[idx].title.starts_with("http://")
                            || state.tabs[idx].title.starts_with("https://");
                        let title_is_error = state.tabs[idx].title.starts_with("Unable to load ");
                        if (url.starts_with("http://") || url.starts_with("https://"))
                            && !new_host.is_empty()
                            && ((url_changed && !old_host.is_empty() && new_host != old_host)
                                || state.tabs[idx].title.trim().is_empty()
                                || state.tabs[idx].title == "New Tab"
                                || title_is_raw_url
                                || title_is_error)
                        {
                            state.tabs[idx].title = new_host.clone();
                        }
                        state.tabs[idx].last_active_ms = Utc::now().timestamp_millis();
                        if !is_priv && (url.starts_with("http://") || url.starts_with("https://")) {
                            let _ = state.db.upsert_tab(&state.tabs[idx]);
                            let hist_title = if url_changed { new_host.clone() } else { state.tabs[idx].title.clone() };
                            let _ = state.db.record_visit(&url, &hist_title, None, None);
                        }
                        state.apply_shield_to_tab(&tab_id, &url, false);
                        if url_changed
                            && let Some(ref cand) = state.pending_login_candidate
                            && cand.tab_id == tab_id
                            && cand.submitted_at.elapsed() < Duration::from_secs(20)
                        {
                            let p_chk = state.proxy.clone();
                            let t_chk = tab_id.clone();
                            let g_chk = cand.generation;
                            std::thread::spawn(move || {
                                std::thread::sleep(Duration::from_millis(700));
                                let _ = p_chk.send_event(UserEvent::LoginOutcomeCheck {
                                    tab_id: t_chk,
                                    generation: g_chk,
                                });
                            });
                        }
                        state.broadcast_state(&window);
                    }
                }
                if !state.gecko_auto_setup_started
                    && !state.gecko_user_removed
                    && state.gecko_setup.state == "idle"
                {
                    state.start_gecko_setup(false);
                }
            }
            Event::UserEvent(UserEvent::TabNavFailed { tab_id, failed_url, .. }) => {
                let low = failed_url.trim().to_ascii_lowercase();
                if low.is_empty()
                    || low.starts_with("about:")
                    || low.starts_with("data:")
                    || low.starts_with("vela:")
                    || low.starts_with("blob:")
                {
                    // Ignore internal/blank/download-interrupt URLs so we never clobber real tabs.
                } else {
                    state.failed_tab_ids.insert(tab_id.clone());
                    if let Some(t) = state.tabs.iter_mut().find(|x| x.id == tab_id) {
                        t.url = failed_url.clone();
                        let h = normalize_host(&t.url);
                        t.title = if h.is_empty() {
                            "Unable to load page".to_string()
                        } else {
                            format!("Unable to load {h}")
                        };
                    }
                    state.broadcast_state(&window);
                }
            }
            Event::UserEvent(UserEvent::AdblockRulesReady) => {
                for (tid, wv) in &state.chrome_tabs {
                    let h = state
                        .tabs
                        .iter()
                        .find(|t| &t.id == tid)
                        .map(|t| normalize_host(&t.url))
                        .unwrap_or_default();
                    let compat = state.site_prefs.iter().find(|p| p.host == h).is_some_and(|p| p.compat_mode);
                    let shield_on = !compat && state.blocker.is_enabled() && !state.blocker.is_host_allowlisted(&h);
                    platform::apply_wk_content_rules_to_webview(wv, shield_on);
                }
                state.broadcast_state(&window);
            }
            Event::UserEvent(UserEvent::ExtensionInstallCompleted { ext, ok, error }) => {
                if ok {
                    let _ = state.db.upsert_extension(&ext);
                    let items = state.db.list_extensions().unwrap_or_default();
                    state.push_overlay_js("extensions_data", json!({ "items": items }));
                    state.push_overlay_js("toast", json!({ "message": format!("Installed {}", ext.name) }));
                    state.broadcast_state(&window);
                } else {
                    if let Some(ref p) = ext.install_path {
                        let pb = std::path::Path::new(p);
                        if pb.is_dir() {
                            let _ = std::fs::remove_dir_all(pb);
                        }
                    }
                    let msg = error.unwrap_or_else(|| "Extension install failed".to_string());
                    state.push_overlay_js("ext_error", json!({ "message": msg }));
                    state.push_overlay_js("toast", json!({ "message": msg }));
                }
            }
            Event::UserEvent(UserEvent::TabNavigated { tab_id, url }) => {
                if let Some(t) = state.tabs.iter_mut().find(|x| x.id == tab_id) {
                    let is_priv = t.space_id == PRIVATE_SPACE_ID;
                    let url_changed = t.url != url;
                    if url_changed {
                        state.custom_tab_titles.remove(&tab_id);
                    }
                    let old_host = normalize_host(&t.url);
                    let new_host = normalize_host(&url);
                    t.url = url.clone();
                    let title_is_raw_url = t.title.starts_with("http://") || t.title.starts_with("https://");
                    if url_changed
                        && ((!new_host.is_empty() && !old_host.is_empty() && new_host != old_host)
                            || t.title.trim().is_empty()
                            || t.title == "New Tab"
                            || title_is_raw_url)
                        && !new_host.is_empty()
                    {
                        t.title = new_host.clone();
                    }
                    t.last_active_ms = Utc::now().timestamp_millis();
                    if !is_priv {
                        let _ = state.db.upsert_tab(t);
                        let hist_title = if url_changed { new_host } else { t.title.clone() };
                        let _ = state.db.record_visit(&url, &hist_title, None, None);
                    }
                    if url_changed
                        && let Some(ref cand) = state.pending_login_candidate
                        && cand.tab_id == tab_id
                        && cand.submitted_at.elapsed() < Duration::from_secs(20)
                    {
                        let p_chk = state.proxy.clone();
                        let t_chk = tab_id.clone();
                        let g_chk = cand.generation;
                        std::thread::spawn(move || {
                            std::thread::sleep(Duration::from_millis(700));
                            let _ = p_chk.send_event(UserEvent::LoginOutcomeCheck {
                                tab_id: t_chk,
                                generation: g_chk,
                            });
                        });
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
                    if state.settings.external_links_mini {
                        let _ = state.open_float_window(false, &u, state.settings.default_engine, elwt, &window);
                    } else {
                        let _ = state.create_tab(&u, None, TabGroupKind::Today, &window, #[cfg(target_os = "linux")] &gtk_fixed);
                    }
                }
            }
            Event::UserEvent(UserEvent::MailtoLink { url }) => {
                if let Some(web_url) = vela_core::adblock::build_mailto_web_url(&state.settings.mailto_handler, &url) {
                    let _ = state.create_tab(&web_url, None, TabGroupKind::Today, &window, #[cfg(target_os = "linux")] &gtk_fixed);
                } else {
                    let _ = platform::open_external_url(&url);
                }
            }
            Event::UserEvent(UserEvent::SavePageHtml { tab_id, title, html }) => {
                if state.save_page_armed_tab_id.as_deref() == Some(tab_id.as_str()) {
                    state.save_page_armed_tab_id = None;
                    let safe: String = title
                        .chars()
                        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ' ' { c } else { '_' })
                        .collect::<String>()
                        .trim()
                        .chars()
                        .take(64)
                        .collect();
                    let fname = format!("{}.html", if safe.is_empty() { "page" } else { &safe });
                    let dl_base = state.download_config.lock().ok().map(|g| g.0.clone())
                        .unwrap_or_else(|| dirs::download_dir().unwrap_or_else(|| state.data_dir.join("downloads")));
                    let _ = std::fs::create_dir_all(&dl_base);
                    if let Some(dest_str) = platform::save_path_native(&fname, Some(&dl_base), "Save Page As") {
                        let dest = std::path::PathBuf::from(&dest_str);
                        if std::fs::write(&dest, html.as_bytes()).is_ok() {
                            let saved_name = dest.file_name().and_then(|n| n.to_str()).unwrap_or(&fname).to_string();
                            let size_bytes = std::fs::metadata(&dest).ok().filter(|m| m.is_file()).map(|m| m.len());
                            state.downloads.insert(0, DownloadEntry {
                                id: format!("save-{}", Uuid::new_v4().simple()),
                                url: state.tabs.iter().find(|t| t.id == tab_id).map(|t| t.url.clone()).unwrap_or_default(),
                                filename: saved_name.clone(),
                                path: dest_str,
                                status: "completed".to_string(),
                                started_ms: Utc::now().timestamp_millis(),
                                size_bytes,
                                tab_id: None,
                                expected_bytes: None,
                            });
                            vela_core::downloads::trim_download_history(&mut state.downloads, 50);
                            state.push_js(&state.sidebar_wv, "toast", json!({ "message": format!("Saved {saved_name}") }));
                            state.broadcast_state(&window);
                        }
                    }
                }
            }
            Event::UserEvent(UserEvent::PageContextAction { tab_id, cmd, url, img_url, selection, page_url }) => {
                match cmd.as_str() {
                    "back" => { let _ = state.handle_action("nav_back", &json!({}), &window, elwt, #[cfg(target_os = "linux")] &gtk_fixed); }
                    "forward" => { let _ = state.handle_action("nav_forward", &json!({}), &window, elwt, #[cfg(target_os = "linux")] &gtk_fixed); }
                    "reload" => { let _ = state.handle_action("nav_reload", &json!({}), &window, elwt, #[cfg(target_os = "linux")] &gtk_fixed); }
                    "open_link_tab" => {
                        if !url.is_empty() {
                            let _ = state.create_tab(&url, None, TabGroupKind::Today, &window, #[cfg(target_os = "linux")] &gtk_fixed);
                        }
                    }
                    "open_link_split" => {
                        if !url.is_empty() {
                            let primary = state.active_tab_id.clone();
                            if let Ok(new_id) = state.create_tab(&url, None, TabGroupKind::Today, &window, #[cfg(target_os = "linux")] &gtk_fixed)
                                && let Some(pid) = primary
                            {
                                state.split.active = true;
                                state.split.primary_tab_id = Some(pid);
                                state.split.secondary_tab_id = Some(new_id);
                                state.layout_viewports(&window, #[cfg(target_os = "linux")] &gtk_fixed);
                                state.broadcast_state(&window);
                            }
                        }
                    }
                    "peek_link" => {
                        if !url.is_empty() {
                            state.peek_win = None;
                            let eng = state.settings.default_engine;
                            let _ = state.open_float_window(true, &url, eng, elwt, &window);
                        }
                    }
                    "copy_link" => {
                        if !url.is_empty() {
                            let _ = state.handle_action("copy_active_url", &json!({ "url": url }), &window, elwt, #[cfg(target_os = "linux")] &gtk_fixed);
                        }
                    }
                    "copy_clean_link" => {
                        if !url.is_empty() {
                            let _ = state.handle_action("copy_clean_url", &json!({ "url": url }), &window, elwt, #[cfg(target_os = "linux")] &gtk_fixed);
                        }
                    }
                    "copy_text" => {
                        if !selection.is_empty() {
                            assets::copy_to_clipboard(&selection);
                            state.push_js(&state.sidebar_wv, "toast", json!({ "message": "Copied selection" }));
                        }
                    }
                    "search_selection" => {
                        if !selection.is_empty() {
                            let engines = state.db.list_search_engines().unwrap_or_default();
                            let resolved = vela_core::db::resolve_omnibox_input(&selection, &engines);
                            let _ = state.create_tab(&resolved, None, TabGroupKind::Today, &window, #[cfg(target_os = "linux")] &gtk_fixed);
                        }
                    }
                    "clip_selection" => {
                        if !selection.is_empty() {
                            let sp = if state.active_space_id == PRIVATE_SPACE_ID {
                                state.prev_non_private_space_id.clone()
                            } else {
                                state.active_space_id.clone()
                            };
                            let host = normalize_host(&page_url);
                            let title = if host.is_empty() { "Clipped Selection".to_string() } else { format!("Clip from {host}") };
                            let _ = state.proxy.send_event(UserEvent::DistilledNoteReady {
                                space_id: sp,
                                tab_id: Some(tab_id),
                                title,
                                content: format!("Source: {page_url}\n\n{selection}\n"),
                            });
                        }
                    }
                    "save_image" => {
                        if img_url.starts_with("http://") || img_url.starts_with("https://") {
                            let fname = url::Url::parse(&img_url)
                                .ok()
                                .and_then(|u| u.path_segments()?.next_back().map(|s| s.to_string()))
                                .filter(|s| !s.is_empty() && s.contains('.'))
                                .unwrap_or_else(|| format!("image-{}.png", Utc::now().timestamp()));
                            let dl_base = state.download_config.lock().ok().map(|g| g.0.clone())
                                .unwrap_or_else(|| dirs::download_dir().unwrap_or_else(|| state.data_dir.join("downloads")));
                            let _ = std::fs::create_dir_all(&dl_base);
                            if let Some(dest_str) = platform::save_path_native(&fname, Some(&dl_base), "Save Image As") {
                                let p_dl = state.proxy.clone();
                                let img_u = img_url.clone();
                                let dest = std::path::PathBuf::from(&dest_str);
                                let staging = vela_core::downloads::staging_path_for(&dest);
                                if staging.is_file() {
                                    let _ = std::fs::remove_file(&staging);
                                }
                                let staging_str = staging.to_string_lossy().to_string();
                                let _ = p_dl.send_event(UserEvent::DownloadStarted {
                                    url: img_u.clone(),
                                    filename: dest.file_name().and_then(|n| n.to_str()).unwrap_or(&fname).to_string(),
                                    path: staging_str.clone(),
                                    tab_id: tab_id.clone(),
                                    expected_bytes: None,
                                });
                                std::thread::spawn(move || {
                                    let ok = std::process::Command::new("curl")
                                        .args(["-fsSL", "--max-time", "20", "-o", &staging_str, &img_u])
                                        .status()
                                        .is_ok_and(|s| s.success());
                                    let _ = p_dl.send_event(UserEvent::DownloadCompleted {
                                        url: img_u,
                                        path: Some(staging_str),
                                        success: ok,
                                    });
                                });
                            }
                        }
                    }
                    "copy_image" => {
                        if img_url.starts_with("http://") || img_url.starts_with("https://") {
                            let tmp = std::env::temp_dir().join(format!("vela-img-{}.png", Uuid::new_v4().simple()));
                            let p_dl = state.proxy.clone();
                            let img_u = img_url.clone();
                            std::thread::spawn(move || {
                                let ok = std::process::Command::new("curl")
                                    .args(["-fsSL", "--max-time", "15", "-o", &tmp.to_string_lossy(), &img_u])
                                    .status()
                                    .is_ok_and(|s| s.success())
                                    && platform::copy_image_file_native(&tmp);
                                let _ = std::fs::remove_file(&tmp);
                                let _ = p_dl.send_event(UserEvent::PageCaptured {
                                    path: String::new(),
                                    title: String::new(),
                                    url: img_u,
                                    attach_to_note: false,
                                    ok: false,
                                    error: Some(if ok { "Copied image to clipboard".to_string() } else { "Could not copy image".to_string() }),
                                });
                            });
                        }
                    }
                    "save_page" => { let _ = state.handle_action("save_page_as", &json!({}), &window, elwt, #[cfg(target_os = "linux")] &gtk_fixed); }
                    "print" => { let _ = state.handle_action("print_page", &json!({}), &window, elwt, #[cfg(target_os = "linux")] &gtk_fixed); }
                    "inspect" => { let _ = state.handle_action("open_devtools", &json!({ "inspect": true }), &window, elwt, #[cfg(target_os = "linux")] &gtk_fixed); }
                    _ => {}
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
                            state.login_candidate_gen = state.login_candidate_gen.wrapping_add(1);
                            let cand_gen = state.login_candidate_gen;
                            state.pending_save_login = None;
                            state.pending_login_candidate = Some(state::PendingLoginCandidate {
                                tab_id: tab_id.clone(),
                                host,
                                origin_url: origin.clone(),
                                submitted_url: origin,
                                username,
                                password,
                                generation: cand_gen,
                                submitted_at: std::time::Instant::now(),
                            });
                            let p_chk = state.proxy.clone();
                            let t_chk = tab_id.clone();
                            std::thread::spawn(move || {
                                std::thread::sleep(Duration::from_millis(1200));
                                let _ = p_chk.send_event(UserEvent::LoginOutcomeCheck {
                                    tab_id: t_chk,
                                    generation: cand_gen,
                                });
                            });
                            let p_chk2 = state.proxy.clone();
                            let t_chk2 = tab_id;
                            std::thread::spawn(move || {
                                std::thread::sleep(Duration::from_millis(2800));
                                let _ = p_chk2.send_event(UserEvent::LoginOutcomeCheck {
                                    tab_id: t_chk2,
                                    generation: cand_gen,
                                });
                            });
                            state.broadcast_state(&window);
                        }
                    }
                }
            }
            Event::UserEvent(UserEvent::LoginOutcomeCheck { tab_id, generation }) => {
                let matches = state
                    .pending_login_candidate
                    .as_ref()
                    .is_some_and(|c| c.tab_id == tab_id && c.generation == generation);
                if matches {
                    let js = r#"(function(){
  if (document.readyState !== 'complete') return;
  const hasVisiblePw = Array.from(document.querySelectorAll('input[type="password"]')).some(el => {
    const st = getComputedStyle(el);
    const r = el.getBoundingClientRect();
    return st.display !== 'none' && st.visibility !== 'hidden' && r.width > 0 && r.height > 0;
  });
  const errSels = '[role="alert"], .error, .flash.error, #flash.error, .alert-danger, .alert-error, [class*="error" i], [id*="error" i], [aria-invalid="true"]';
  const errParts = [];
  for (const el of document.querySelectorAll(errSels)) {
    const st = getComputedStyle(el);
    const r = el.getBoundingClientRect();
    if (st.display === 'none' || st.visibility === 'hidden' || r.width === 0 || r.height === 0) continue;
    const t = (el.innerText || el.textContent || '').trim();
    if (t) errParts.push(t.slice(0, 180));
    if (errParts.length >= 4) break;
  }
  const errorText = errParts.join(' | ').slice(0, 400);
  if (window.ipc && typeof window.ipc.postMessage === 'function') {
    try { window.ipc.postMessage(JSON.stringify({ vela_internal: 'login_outcome', current_url: location.href, has_visible_password: hasVisiblePw, error_text: errorText })); } catch {}
  }
})();"#;
                    state.eval_on_tab(&tab_id, js);
                }
            }
            Event::UserEvent(UserEvent::LoginOutcomeReported { tab_id, current_url, has_visible_password, error_text }) => {
                let verdict_opt = state.pending_login_candidate.as_ref().and_then(|c| {
                    if c.tab_id != tab_id {
                        return None;
                    }
                    Some(evaluate_login_outcome(&LoginOutcomeObservation {
                        submitted_url: c.submitted_url.clone(),
                        current_url,
                        has_visible_password_input: has_visible_password,
                        visible_error_text: error_text,
                    }))
                });
                if let Some(verdict) = verdict_opt {
                    match verdict {
                        LoginOutcomeVerdict::Success => {
                            if let Some(cand) = state.pending_login_candidate.take() {
                                state.pending_save_login = Some((
                                    PendingSaveLoginMeta {
                                        tab_id: cand.tab_id,
                                        host: cand.host,
                                        origin_url: cand.origin_url,
                                        username: cand.username,
                                    },
                                    cand.password,
                                    std::time::Instant::now(),
                                ));
                                state.broadcast_state(&window);
                            }
                        }
                        LoginOutcomeVerdict::Failed => {
                            state.pending_login_candidate = None;
                        }
                        LoginOutcomeVerdict::Uncertain => {
                            if state
                                .pending_login_candidate
                                .as_ref()
                                .is_some_and(|c| c.submitted_at.elapsed() > Duration::from_secs(6))
                            {
                                state.pending_login_candidate = None;
                            }
                        }
                    }
                }
            }
            Event::UserEvent(UserEvent::AdblockCountUpdated) => {
                if state.last_ab_broadcast.elapsed() >= Duration::from_millis(350) {
                    state.last_ab_broadcast = std::time::Instant::now();
                    state.ram.blocked_requests = state.blocker.blocked_count();
                    state.broadcast_state(&window);
                }
            }
            Event::UserEvent(UserEvent::PdfExported { path, ok, error }) => {
                let msg = if ok {
                    let name = std::path::Path::new(&path)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(&path);
                    format!("Exported PDF: {name}")
                } else {
                    error.unwrap_or_else(|| "PDF export failed".to_string())
                };
                state.push_js(&state.sidebar_wv, "toast", json!({ "message": msg }));
                state.push_overlay_js("toast", json!({ "message": msg }));
            }
            Event::UserEvent(UserEvent::VaultAuthCompleted { ok, error, action, id }) => {
                if !ok {
                    let msg = format!("Authentication cancelled: {}", error.unwrap_or_else(|| "denied".to_string()));
                    state.push_js(&state.sidebar_wv, "toast", json!({ "message": msg }));
                    state.push_overlay_js("toast", json!({ "message": msg }));
                } else if action == "copy" {
                    if let Ok(Some(pw)) = state.db.reveal_vault_password(&id) {
                        assets::copy_to_clipboard(&pw);
                        state.push_overlay_js("toast", json!({ "message": "Password copied to clipboard" }));
                    }
                } else if action == "autofill" {
                    let _ = state.handle_action(
                        "autofill_vault_login",
                        &json!({ "id": id, "os_auth_passed": true }),
                        &window,
                        elwt,
                        #[cfg(target_os = "linux")] &gtk_fixed,
                    );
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
                if state.split.active
                    && let Some(sec_id) = state.split.secondary_tab_id.clone()
                {
                    let _ = state.handle_action(
                        "navigate",
                        &json!({ "tab_id": sec_id, "url": url }),
                        &window,
                        elwt,
                        #[cfg(target_os = "linux")] &gtk_fixed,
                    );
                }
            }
            Event::UserEvent(UserEvent::TrackerBlocked { page_host, tracker_host }) => {
                if state.blocker.is_enabled() && !state.blocker.is_host_allowlisted(&page_host) {
                    state.blocker.record_js_block(&page_host, &tracker_host);
                    if state.last_ab_broadcast.elapsed() >= Duration::from_millis(350) {
                        state.last_ab_broadcast = std::time::Instant::now();
                        state.ram.blocked_requests = state.blocker.blocked_count();
                        state.broadcast_state(&window);
                    }
                }
            }
            Event::UserEvent(UserEvent::UpdateCheckFinished(res)) => {
                state.update_status = Some(res.clone());
                let payload = serde_json::to_value(&res).unwrap_or_else(|_| json!({}));
                state.push_overlay_js("update_status", payload);
                state.broadcast_state(&window);
                let toast_msg = if res.status == "update_available" {
                    let tag = res.latest_version.as_deref().unwrap_or("new version");
                    format!("Vela {tag} is available. Open Settings > Updates to install.")
                } else {
                    res.message
                };
                state.push_js(&state.sidebar_wv, "toast", json!({ "message": toast_msg }));
            }
            Event::UserEvent(UserEvent::UpdateInstallProgress(st)) => {
                state.update_install = st.clone();
                let payload = serde_json::to_value(&st).unwrap_or_else(|_| json!({}));
                state.push_overlay_js("update_install", payload);
                state.broadcast_state(&window);
                if st.state == "error" || st.state == "ready_manual" {
                    let msg = st.error_message.as_deref().unwrap_or(&st.message);
                    state.push_js(&state.sidebar_wv, "toast", json!({ "message": msg }));
                }
            }
            Event::UserEvent(UserEvent::UpdateReadyToRestart) => {
                state.push_js(
                    &state.sidebar_wv,
                    "toast",
                    json!({ "message": "Installing update and restarting Vela..." }),
                );
                let _ = state.proxy.send_event(UserEvent::Quit);
            }
            Event::UserEvent(UserEvent::GeckoStartAutoSetup) => {
                if !state.gecko_auto_setup_started
                    && !state.gecko_user_removed
                    && state.gecko_setup.state == "idle"
                {
                    state.start_gecko_setup(false);
                }
            }
            Event::UserEvent(UserEvent::GeckoSetupUpdated(status)) => {
                state.on_gecko_setup_updated(status, &window, #[cfg(target_os = "linux")] &gtk_fixed);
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
                    platform::ContextMenuAction::OpenLinkInSplit(u) => {
                        let primary = state.active_tab_id.clone();
                        if let Ok(new_id) = state.create_tab(&u, None, TabGroupKind::Today, &window, #[cfg(target_os = "linux")] &gtk_fixed)
                            && let Some(pid) = primary
                        {
                            state.split.active = true;
                            state.split.primary_tab_id = Some(pid);
                            state.split.secondary_tab_id = Some(new_id);
                            state.layout_viewports(&window, #[cfg(target_os = "linux")] &gtk_fixed);
                            state.broadcast_state(&window);
                        }
                    }
                    platform::ContextMenuAction::CopyCleanLink(u) => {
                        let _ = state.handle_action("copy_clean_url", &json!({ "url": u }), &window, elwt, #[cfg(target_os = "linux")] &gtk_fixed);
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
            Event::UserEvent(UserEvent::DownloadStarted { url, filename, path, tab_id, expected_bytes }) => 'started: {
                // WebView2 may re-fire DownloadStarting while retrying an interrupted transfer
                // with the same URL and staging path; coalesce into the live entry instead of
                // piling up duplicate rows.
                if let Some(existing) = state
                    .downloads
                    .iter_mut()
                    .find(|d| d.status == "downloading" && d.url == url && d.path == path)
                {
                    if existing.expected_bytes.is_none() {
                        existing.expected_bytes = expected_bytes;
                    }
                    state.broadcast_state(&window);
                    break 'started;
                }
                let entry = DownloadEntry {
                    id: format!("dl-{}", Uuid::new_v4().simple()),
                    url,
                    filename: filename.clone(),
                    path,
                    status: "downloading".to_string(),
                    started_ms: Utc::now().timestamp_millis(),
                    size_bytes: None,
                    tab_id: Some(tab_id),
                    expected_bytes,
                };
                state.downloads.insert(0, entry);
                vela_core::downloads::trim_download_history(&mut state.downloads, 50);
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
                        size_bytes: std::fs::metadata(&path).ok().filter(|m| m.is_file()).map(|m| m.len()),
                        tab_id: None,
                        expected_bytes: None,
                    });
                    vela_core::downloads::trim_download_history(&mut state.downloads, 50);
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
            Event::UserEvent(UserEvent::DownloadCanceled { url }) => {
                // The user dismissed "Save Download As": nothing was created on disk. macOS
                // still echoes a failed completion without a path; it is consumed silently.
                state.pending_download_cancels.push(vela_core::downloads::PendingDownloadCancel {
                    url,
                    at_ms: Utc::now().timestamp_millis(),
                });
                state.push_js(&state.sidebar_wv, "toast", json!({ "message": "Download canceled" }));
            }
            Event::UserEvent(UserEvent::DownloadInterrupted { url }) => {
                // WebView2 re-fires DownloadStarting with a non-zero InterruptReason (such as
                // SERVER_CONTENT_LENGTH_MISMATCH) without transitioning StateChanged.
                if let Some(i) = state
                    .downloads
                    .iter()
                    .position(|d| d.status == "downloading" && d.url == url)
                {
                    let e = &mut state.downloads[i];
                    if e.expected_bytes.is_none() {
                        e.expected_bytes = platform::take_expected_download_bytes(&e.url);
                    }
                    vela_core::downloads::discard_partial_download(std::path::Path::new(&e.path));
                    e.status = "failed".to_string();
                    e.size_bytes = None;
                    let fname = e.filename.clone();
                    state.push_js(
                        &state.sidebar_wv,
                        "toast",
                        json!({ "message": format!("Download failed: {fname}") }),
                    );
                    state.broadcast_state(&window);
                }
            }
            Event::UserEvent(UserEvent::DownloadCompleted { url, path, success }) => 'completed: {
                use vela_core::downloads::{
                    discard_partial_download, finalize_staged_download, match_download_entry, take_pending_cancel,
                };
                if take_pending_cancel(
                    &mut state.pending_download_cancels,
                    &url,
                    path.as_deref(),
                    success,
                    Utc::now().timestamp_millis(),
                ) {
                    // Echo of a canceled save prompt: no entry and no file belong to it.
                    break 'completed;
                }
                let entry_idx = match_download_entry(&state.downloads, &url, path.as_deref());

                // macOS WKDownload reports path=None, so fall back to the recorded staging path.
                let src = path
                    .clone()
                    .filter(|p| !p.is_empty())
                    .or_else(|| entry_idx.map(|i| state.downloads[i].path.clone()))
                    .filter(|p| !p.is_empty())
                    .map(std::path::PathBuf::from);
                let fallback_name = entry_idx.map(|i| state.downloads[i].filename.clone()).or_else(|| {
                    src.as_ref()
                        .and_then(|p| vela_core::downloads::final_path_from_staging(p).or_else(|| Some(p.clone())))
                        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
                });

                // Uncompressed Content-Length: recorded at start, or (WebView2 may report the
                // response after the download started) looked up once more now.
                let expected_bytes = entry_idx.and_then(|i| {
                    let known = state.downloads[i].expected_bytes;
                    let resolved = known.or_else(|| platform::take_expected_download_bytes(&state.downloads[i].url));
                    state.downloads[i].expected_bytes = resolved;
                    resolved
                });
                let outcome = match src.as_ref() {
                    Some(s) => finalize_staged_download(s, success, expected_bytes),
                    None => Err("download path unknown".to_string()),
                };
                let toast_msg = match outcome {
                    Ok(done) => {
                        let fname = done
                            .path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .or(fallback_name)
                            .unwrap_or_else(|| "download".to_string());
                        if let Some(i) = entry_idx {
                            let e = &mut state.downloads[i];
                            e.path = done.path.to_string_lossy().to_string();
                            e.filename = fname.clone();
                            e.size_bytes = Some(done.size_bytes);
                            e.status = "completed".to_string();
                        }
                        format!("Downloaded {fname} ({})", format_bytes(done.size_bytes))
                    }
                    Err(_) => {
                        // Ignore a duplicate path-less failure echo after DownloadInterrupted
                        // already failed this URL (WebView2 retry cancellation).
                        let already_failed = entry_idx.is_none()
                            && path.as_deref().is_none_or(str::is_empty)
                            && state.downloads.iter().any(|d| d.status == "failed" && d.url == url);
                        if already_failed {
                            break 'completed;
                        }
                        // Never leave a truncated file behind, whichever path the engine reported.
                        if let Some(i) = entry_idx {
                            let e = &mut state.downloads[i];
                            discard_partial_download(std::path::Path::new(&e.path));
                            e.status = "failed".to_string();
                            e.size_bytes = None;
                        }
                        match fallback_name {
                            Some(name) => format!("Download failed: {name}"),
                            None => "Download failed".to_string(),
                        }
                    }
                };
                state.push_js(
                    &state.sidebar_wv,
                    "toast",
                    json!({ "message": toast_msg }),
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
                                if state.shield_active_for(target_url) {
                                    let shield = state.shield_script_for(target_url, true);
                                    let _ = state.firefox.eval_tab_script(&tid, &shield);
                                }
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

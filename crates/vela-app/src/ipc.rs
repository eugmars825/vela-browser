use crate::assets::{
    MINI_SIDEBAR_W, NOTES_W, PRIVATE_SPACE_ID, build_styled_webview, copy_to_clipboard,
    make_protocol_handler, theme_is_dark, window_raw_handle_isize,
};
use crate::automation::start_mcp_server;
use crate::cli::UserEvent;
use crate::platform;
use crate::state::{VelaState, apply_chrome_webview_appearance, primary_core_label};
use chrono::Utc;
use dpi::{LogicalPosition, LogicalSize};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Duration;
use tao::window::{ResizeDirection, Window};
use uuid::Uuid;
use vela_core::adblock::normalize_host;
use vela_core::db::match_domain_route;
use vela_core::extensions::{
    install_chrome_unpacked, install_firefox_xpi, install_from_chrome_store,
    install_from_firefox_amo,
};
use vela_core::models::*;
use vela_core::{MigrationOrchestrator, ProcessMemoryInspector, TrackerBlocker, VelaDatabase};
use wry::{Rect, WebViewBuilder};

impl VelaState {
    pub(crate) fn handle_action(
        &mut self,
        action: &str,
        msg: &Value,
        window: &Window,
        event_loop: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
        #[cfg(target_os = "linux")] gtk_fixed: &gtk::Fixed,
    ) -> Value {
        match action {
            "init" | "get_state" => {
                if action == "init" && clamp_ui_zoom_pct(self.settings.ui_zoom_pct) != 100 {
                    let scale = self.ui_zoom_scale();
                    let _ = self.sidebar_wv.zoom(scale);
                    let _ = self.topbar_wv.zoom(scale);
                }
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
            "window_drag" => {
                let target = msg.get("target").and_then(|v| v.as_str()).unwrap_or("");
                match target {
                    "peek" => {
                        if let Some(ref pk) = self.peek_win {
                            let _ = pk.window.drag_window();
                        }
                    }
                    "mini" => {
                        if let Some(ref mn) = self.mini_win {
                            let _ = mn.window.drag_window();
                        }
                    }
                    _ => {
                        let _ = window.drag_window();
                    }
                }
                json!({ "ok": true })
            }
            "window_minimize" => { window.set_minimized(true); json!({ "ok": true }) }
            "window_toggle_maximize" => {
                let target = msg.get("target").and_then(|v| v.as_str()).unwrap_or("");
                match target {
                    "peek" => {
                        let mut next = false;
                        if let Some(ref pk) = self.peek_win {
                            next = !pk.window.is_maximized();
                            pk.window.set_maximized(next);
                        }
                        json!({ "ok": true, "maximized": next })
                    }
                    "mini" => {
                        let mut next = false;
                        if let Some(ref mn) = self.mini_win {
                            next = !mn.window.is_maximized();
                            mn.window.set_maximized(next);
                        }
                        json!({ "ok": true, "maximized": next })
                    }
                    _ => {
                        let next = !window.is_maximized();
                        window.set_maximized(next);
                        self.persist_window_geometry(window);
                        self.broadcast_state(window);
                        json!({ "ok": true, "maximized": next })
                    }
                }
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
                        let recently_navigated = self
                            .last_navigate_at
                            .is_some_and(|t| t.elapsed() < Duration::from_millis(250));
                        if results.is_empty() || recently_navigated {
                            self.hide_cmd_panel();
                        } else {
                            let _ = self.ensure_cmd_panel(window, event_loop);
                            if let Some((cmd_win, cmd_wv)) = self.cmd_panel.as_ref() {
                                self.omni_popup_open = true;
                                self.cmd_visible = false;
                                platform::webview_set_low_memory(cmd_wv, false);
                                let scale = window.scale_factor();
                                let inner_pos = window
                                    .inner_position()
                                    .unwrap_or_else(|_| window.outer_position().unwrap_or_default());
                                let win_w = (window.inner_size().width as f64 / scale).round() as i32;
                                let win_h = (window.inner_size().height as f64 / scale).round() as i32;
                                let ui_scale = self.ui_zoom_scale();
                                let sb_w = self.effective_sidebar_w(win_w);
                                let topbar_x = if cfg!(target_os = "macos") && self.sidebar_collapsed { 0 } else { sb_w };
                                let topbar_h = self.effective_topbar_h();
                                let (raw_x, raw_w) = match (
                                    msg.pointer("/url_rect/left").and_then(|v| v.as_f64()),
                                    msg.pointer("/url_rect/width").and_then(|v| v.as_f64()),
                                ) {
                                    (Some(l), Some(w)) if w > 40.0 => (topbar_x + (l * ui_scale).round() as i32, (w * ui_scale).round() as i32),
                                    _ => (topbar_x + (114.0 * ui_scale).round() as i32, (win_w - topbar_x - 220).clamp(240, 560)),
                                };
                                let avail_w = (win_w - topbar_x - 16).max(200);
                                let pop_w_log = raw_w.clamp(200, avail_w.min((640.0 * ui_scale).round() as i32));
                                let max_x_log = (win_w - pop_w_log - 8).max(8);
                                let pop_x_log = raw_x.clamp(8, max_x_log);
                                let max_h_log = (win_h - topbar_h - 20).clamp(120, (380.0 * ui_scale).round() as i32);
                                let row_h_log = (56.0 * ui_scale).round() as i32;
                                let pop_h_log = ((results.len() as i32 * row_h_log) + 14).clamp(70, max_h_log);
                                let pop_x = inner_pos.x + (pop_x_log as f64 * scale).round() as i32;
                                let pop_y = inner_pos.y + ((topbar_h + 4) as f64 * scale).round() as i32;
                                let pop_w_px = (pop_w_log as f64 * scale).round() as i32;
                                let pop_h_px = (pop_h_log as f64 * scale).round() as i32;
                                platform::show_window_no_activate(window_raw_handle_isize(cmd_win), pop_x, pop_y, pop_w_px, pop_h_px);
                                let _ = cmd_wv.set_bounds(Rect {
                                    position: LogicalPosition::new(0, 0).into(),
                                    size: LogicalSize::new(pop_w_log, pop_h_log).into(),
                                });
                                self.push_js(cmd_wv, "omni_mode", json!({
                                    "results": results,
                                    "firefox_available": self.firefox_available,
                                    "theme": self.settings.theme,
                                    "window_material": self.settings.window_material,
                                    "ui_zoom_pct": self.settings.ui_zoom_pct,
                                    "supports_native_glass": platform::supports_native_glass(),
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
            "omni_preview" => {
                if self.omni_popup_open {
                    self.push_js(&self.topbar_wv, "omni_preview", msg.clone());
                }
                json!({ "ok": true })
            }
            "omnibox_close" => {
                self.hide_cmd_panel();
                json!({ "ok": true })
            }
            "autofill_vault_login" => {
                let Some(id) = msg.get("id").and_then(|v| v.as_str()) else {
                    return json!({ "ok": false });
                };
                let auth_passed = msg.get("os_auth_passed").and_then(|v| v.as_bool()).unwrap_or(false);
                if !auth_passed && self.settings.vault_require_os_auth && platform::vault_os_auth_capability().0 {
                    let p_auth = self.proxy.clone();
                    let id_own = id.to_string();
                    platform::prompt_vault_os_auth("Unlock Vela Vault to fill your saved login", move |res| {
                        let _ = p_auth.send_event(UserEvent::VaultAuthCompleted {
                            ok: res.is_ok(),
                            error: res.err(),
                            action: "autofill".to_string(),
                            id: id_own,
                        });
                    });
                    return json!({ "ok": true, "auth_pending": true });
                }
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
                        fmt(&rep.chrome, primary_core_label()),
                        fmt(&rep.firefox, "Gecko")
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
            "cmd_ready" => {
                if self.cmd_visible && !self.omni_popup_open {
                    self.push_cmd_open_payload();
                }
                json!({ "ok": true })
            }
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
                let from_omni = self.omni_popup_open;
                self.hide_cmd_panel();
                self.last_navigate_at = Some(std::time::Instant::now());
                if let Some(tid) = msg.get("tab_id").and_then(|v| v.as_str()) {
                    let _ = self.activate_tab(tid, window, #[cfg(target_os = "linux")] gtk_fixed);
                    return json!({ "ok": true, "tab_id": tid });
                }
                let url = msg.get("url").and_then(|v| v.as_str()).unwrap_or("");
                if from_omni {
                    return self.handle_action(
                        "navigate",
                        &json!({ "url": url }),
                        window,
                        event_loop,
                        #[cfg(target_os = "linux")]
                        gtk_fixed,
                    );
                }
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
            "copy_active_url_markdown" => {
                let active_tab = self
                    .active_tab_id
                    .as_ref()
                    .and_then(|id| self.tabs.iter().find(|t| &t.id == id));
                let u = msg
                    .get("url")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .or_else(|| active_tab.map(|t| t.url.clone()))
                    .unwrap_or_default();
                let title = msg
                    .get("title")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
                    .map(|s| s.to_string())
                    .or_else(|| active_tab.map(|t| t.title.clone()))
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| u.clone());
                if !u.is_empty() {
                    let md = format!("[{}]({})", title.replace(']', "\\]"), u);
                    copy_to_clipboard(&md);
                    self.push_js(&self.sidebar_wv, "toast", json!({ "message": "Copied Markdown link" }));
                    return json!({ "ok": true, "markdown": md });
                }
                json!({ "ok": false })
            }
            "copy_clean_url" => {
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
                    let (cleaned, stripped) = clean_tracking_url(&u);
                    copy_to_clipboard(&cleaned);
                    let msg_txt = if stripped > 0 {
                        format!("Copied clean link (removed {stripped} tracker{})", if stripped == 1 { "" } else { "s" })
                    } else {
                        "Copied clean link".to_string()
                    };
                    self.push_js(&self.sidebar_wv, "toast", json!({ "message": msg_txt }));
                    return json!({ "ok": true, "url": cleaned, "stripped": stripped });
                }
                json!({ "ok": false })
            }
            "paste_and_go" => {
                let Some(raw) = platform::read_text_native() else {
                    self.push_js(&self.sidebar_wv, "toast", json!({ "message": "Clipboard is empty" }));
                    return json!({ "ok": false, "error": "empty clipboard" });
                };
                let trimmed = raw.trim().to_string();
                if trimmed.is_empty() {
                    self.push_js(&self.sidebar_wv, "toast", json!({ "message": "Clipboard is empty" }));
                    return json!({ "ok": false, "error": "empty clipboard" });
                }
                self.handle_action(
                    "navigate",
                    &json!({ "url": trimmed }),
                    window,
                    event_loop,
                    #[cfg(target_os = "linux")]
                    gtk_fixed,
                )
            }
            "close_tabs_above" | "close_tabs_below" => {
                let target_id = msg
                    .get("tab_id")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .or_else(|| self.active_tab_id.clone());
                let Some(tid) = target_id else {
                    return json!({ "ok": false });
                };
                let space_today: Vec<String> = self
                    .tabs
                    .iter()
                    .filter(|t| t.space_id == self.active_space_id && t.group_kind == TabGroupKind::Today)
                    .map(|t| t.id.clone())
                    .collect();
                let Some(pos) = space_today.iter().position(|id| id == &tid) else {
                    return json!({ "ok": true, "closed": 0 });
                };
                let to_close: Vec<String> = if action == "close_tabs_above" {
                    space_today[..pos].to_vec()
                } else {
                    space_today[pos + 1..].to_vec()
                };
                let count = to_close.len();
                for id in to_close {
                    self.close_tab_by_id(&id, window, #[cfg(target_os = "linux")] gtk_fixed);
                }
                if count > 0 {
                    self.push_js(
                        &self.sidebar_wv,
                        "toast",
                        json!({ "message": format!("Closed {count} tab{}", if count == 1 { "" } else { "s" }), "undo_action": "reopen_closed_tab" }),
                    );
                }
                json!({ "ok": true, "closed": count })
            }
            "toggle_always_on_top" => {
                self.always_on_top = !self.always_on_top;
                window.set_always_on_top(self.always_on_top);
                let msg_txt = if self.always_on_top {
                    "Window pinned on top"
                } else {
                    "Window unpinned"
                };
                self.push_js(&self.sidebar_wv, "toast", json!({ "message": msg_txt }));
                self.broadcast_state(window);
                json!({ "ok": true, "always_on_top": self.always_on_top })
            }
            "new_tab" => {
                self.hide_cmd_panel();
                let url = msg.get("url").and_then(|v| v.as_str()).unwrap_or("about:blank");
                let eng = msg.get("engine").and_then(|v| v.as_str()).map(CoreEngine::from_str_lossy);
                let group = msg.get("group").and_then(|v| v.as_str()).map(TabGroupKind::from_str_lossy).unwrap_or(TabGroupKind::Today);
                if self.overlay_view.as_deref() == Some("home")
                    && !url.is_empty()
                    && url != "about:blank"
                    && url != "vela://home"
                    && eng.is_none()
                    && group == TabGroupKind::Today
                    && let Some(blank_id) = self.active_tab_id.as_ref().and_then(|id| {
                        self.tabs
                            .iter()
                            .find(|t| &t.id == id && (t.url.is_empty() || t.url == "about:blank" || t.url == "vela://home"))
                            .map(|t| t.id.clone())
                    })
                {
                    return self.handle_action(
                        "navigate",
                        &json!({ "tab_id": blank_id, "url": url }),
                        window,
                        event_loop,
                        #[cfg(target_os = "linux")]
                        gtk_fixed,
                    );
                }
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
                    json!({ "message": if next {
                        format!("Focus Curtain active (Esc or {}+Shift+F to exit)", platform::modifier_key_label())
                    } else {
                        "Focus Curtain off".to_string()
                    } }),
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
                        json!({ "message": format!("Switched to {}{}", if next_eng == CoreEngine::Firefox { "Gecko" } else { primary_core_label() }, if remember { " (rule saved)" } else { "" }) }),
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
                let right_eng = if msg.get("dual_core").and_then(|v| v.as_bool()).unwrap_or(false) {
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
                self.hide_cmd_panel();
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
                self.hide_cmd_panel();
                if let Some(tid) = self.active_tab_id.clone() {
                    self.close_tab_by_id(&tid, window, #[cfg(target_os = "linux")] gtk_fixed);
                }
                json!({ "ok": true })
            }
            "navigate" => {
                self.hide_cmd_panel();
                self.last_navigate_at = Some(std::time::Instant::now());
                let url_in = msg.get("url").and_then(|v| v.as_str()).unwrap_or("").trim();
                if url_in.is_empty() {
                    return json!({ "ok": false, "error": "empty url" });
                }
                if let Some(rest) = url_in.strip_prefix("vela://") {
                    let route = rest.split(['/', '?', '#']).next().unwrap_or("").trim().to_ascii_lowercase();
                    let mapped = match route.as_str() {
                        "settings" => Some("settings"),
                        "themes" => Some("themes"),
                        "extensions" => Some("extensions"),
                        "ram" | "memory" => Some("ram"),
                        "home" => Some("home"),
                        "tabs" => Some("tabs"),
                        "downloads" => Some("downloads"),
                        "history" => Some("history"),
                        "vault" => Some("vault"),
                        "migrate" => Some("migrate"),
                        "site" => Some("site"),
                        "welcome" => Some("welcome"),
                        "whatsnew" => Some("whatsnew"),
                        "parity" => Some("parity"),
                        _ => None,
                    };
                    if let Some(view) = mapped {
                        return self.handle_action(
                            "open_overlay",
                            &json!({ "view": view }),
                            window,
                            event_loop,
                            #[cfg(target_os = "linux")]
                            gtk_fixed,
                        );
                    }
                }
                let engines = self.db.list_search_engines().unwrap_or_default();
                let mut resolved = vela_core::db::resolve_omnibox_input(url_in, &engines);
                if self.settings.https_first && resolved.starts_with("http://") {
                    let h = normalize_host(&resolved);
                    if !matches!(h.as_str(), "localhost" | "127.0.0.1" | "::1" | "[::1]") && !h.ends_with(".local") {
                        resolved = format!("https://{}", &resolved[7..]);
                    }
                }
                if self.is_focus_blocked(&resolved) {
                    let h = normalize_host(&resolved);
                    self.push_js(
                        &self.sidebar_wv,
                        "toast",
                        json!({ "message": format!("Blocked by Focus Mode: {h} ({}+Shift+F to exit)", platform::modifier_key_label()) }),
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
                    let cur_eng = self.tabs[idx].engine;
                    if let Some(rule) = match_domain_route(&resolved, &self.domain_routes).cloned()
                        && rule.engine != cur_eng
                    {
                        let prev_url = self.tabs[idx].url.clone();
                        if prev_url != resolved {
                            let host = normalize_host(&resolved);
                            self.tabs[idx].title = if host.is_empty() { resolved.clone() } else { host };
                        }
                        self.tabs[idx].url = resolved.clone();
                        if let Some(ref sp_id) = rule.space_id
                            && self.spaces.iter().any(|s| &s.id == sp_id)
                        {
                            self.tabs[idx].space_id = sp_id.clone();
                            self.active_space_id = sp_id.clone();
                        }
                        if let Err(e) = self.switch_tab_engine(&tid, rule.engine, true, window, #[cfg(target_os = "linux")] gtk_fixed) {
                            return json!({ "ok": false, "error": e });
                        }
                        let label = if rule.engine == CoreEngine::Firefox { "Gecko" } else { primary_core_label() };
                        self.push_js(&self.sidebar_wv, "toast", json!({ "message": format!("Routed to {label} ({})", rule.pattern) }));
                        return json!({ "ok": true, "url": resolved, "routed_engine": rule.engine.as_str() });
                    }
                    let eng = cur_eng;
                    if eng == CoreEngine::Chrome {
                        if let Some(wv) = self.chrome_tabs.get(&tid) {
                            // Do NOT overwrite URL, title, or history before the main page commits
                            // so failed navigations never spoof the address bar or HTTPS lock.
                            platform::webview_resume(wv);
                            platform::webview_set_low_memory(wv, false);
                            let _ = wv.load_url(&resolved);
                        } else {
                            self.tabs[idx].url = resolved.clone();
                            let host = normalize_host(&resolved);
                            if !host.is_empty() {
                                self.tabs[idx].title = host;
                            }
                            self.tabs[idx].sleep_state = TabSleepState::Active;
                            self.tabs[idx].last_active_ms = Utc::now().timestamp_millis();
                            if self.tabs[idx].space_id != PRIVATE_SPACE_ID {
                                let _ = self.db.upsert_tab(&self.tabs[idx]);
                            }
                            if let Err(e) = self.ensure_tab_loaded(&tid, window, #[cfg(target_os = "linux")] gtk_fixed) {
                                return json!({ "ok": false, "error": e });
                            }
                        }
                    } else {
                        let prev_url = self.tabs[idx].url.clone();
                        if prev_url != resolved {
                            let host = normalize_host(&resolved);
                            self.tabs[idx].title = if host.is_empty() { resolved.clone() } else { host };
                        }
                        self.tabs[idx].url = resolved.clone();
                        self.tabs[idx].sleep_state = TabSleepState::Active;
                        self.tabs[idx].last_active_ms = Utc::now().timestamp_millis();
                        let sp_id = self.tabs[idx].space_id.clone();
                        let dock_ctx = Some(self.firefox_dock_ctx(window));
                        if let Err(e) = self.firefox.open_or_navigate(&tid, &resolved, &sp_id, dock_ctx) {
                            return json!({ "ok": false, "error": e });
                        }
                        let prefs = self.site_prefs_for_host(&normalize_host(&resolved));
                        self.apply_live_site_prefs(&tid, &prefs);
                        self.firefox.activate_tab(&tid);
                        self.schedule_firefox_dock_retries();
                        if self.tabs[idx].space_id != PRIVATE_SPACE_ID {
                            let _ = self.db.upsert_tab(&self.tabs[idx]);
                            let _ = self.db.record_visit(&resolved, &self.tabs[idx].title, None, None);
                        }
                    }
                }
                self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                        self.refresh_ram();
                self.broadcast_state(window);
                json!({ "ok": true, "url": resolved })
            }
            "nav_back" => {
                self.hide_cmd_panel();
                if self
                    .overlay_view
                    .as_deref()
                    .is_some_and(|v| matches!(v, "settings" | "themes" | "extensions" | "ram"))
                {
                    self.push_overlay_js("settings_back", json!({}));
                    return json!({ "ok": true, "overlay_back": true });
                }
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
                self.hide_cmd_panel();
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
                self.hide_cmd_panel();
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
                self.hide_cmd_panel();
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
                self.hide_cmd_panel();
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
                self.hide_cmd_panel();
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
                self.hide_cmd_panel();
                self.notes_open = !self.notes_open;
                if self.notes_open && self.notes_wv.is_none() {
                    let chrome_rgba = self.chrome_bg_rgba();
                    let is_dark = theme_is_dark(&self.settings.theme, &self.custom_themes);
                    let proxy_n = self.proxy.clone();
                    let topbar_h = self.effective_topbar_h();
                    let nb = WebViewBuilder::new_with_web_context(&mut self.web_context)
                        .with_custom_protocol("vela".into(), make_protocol_handler(self.appearance.clone()))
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
                            position: LogicalPosition::new(900, topbar_h).into(),
                            size: LogicalSize::new(NOTES_W, 600).into(),
                        },
                        Some(chrome_rgba),
                    ) {
                        apply_chrome_webview_appearance(&wv, chrome_rgba, is_dark);
                        let _ = wv.zoom(self.ui_zoom_scale());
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
                if ok
                    && self.notes_open
                    && note.space_id == self.active_space_id
                    && let Some(ref nw) = self.notes_wv
                {
                    let items = self.db.list_notes(&self.active_space_id).unwrap_or_default();
                    self.push_js(nw, "notes_data", json!({ "items": items }));
                }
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
            "set_window_material" => {
                let mat = msg.get("material").and_then(|v| v.as_str()).unwrap_or("");
                if !matches!(mat, "mica" | "mica-alt" | "acrylic" | "solid") {
                    return json!({ "ok": false, "error": "invalid material" });
                }
                self.settings.window_material = mat.to_string();
                let _ = self.db.save_settings(&self.settings);
                self.apply_theme_to_window(window);
                self.broadcast_state(window);
                json!({ "ok": true, "window_material": self.settings.window_material })
            }
            "toggle_theme" => {
                self.settings.theme = match self.settings.theme.as_str() {
                    "dust-slant" => "glass-dark".to_string(),
                    "glass-dark" | "dark" => "glass-light".to_string(),
                    "glass-light" | "light" => "night-sky".to_string(),
                    "night-sky" => "warm-paper".to_string(),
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
                        if ext.kind == "chrome_unpacked"
                            && let Some(ref p) = ext.install_path
                        {
                            let p_ext = self.proxy.clone();
                            let ext_cb = ext.clone();
                            platform::webview_add_extension_with_cb(&self.sidebar_wv, p, move |res| {
                                let _ = p_ext.send_event(UserEvent::ExtensionInstallCompleted {
                                    ext: ext_cb,
                                    ok: res.is_ok(),
                                    error: res.err(),
                                });
                            });
                            return json!({ "ok": true, "installing": true });
                        }
                        let _ = self.db.upsert_extension(&ext);
                        if ext.kind == "firefox_xpi"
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
                        if let Some(ref p) = ext.install_path {
                            let p_ext = self.proxy.clone();
                            let ext_cb = ext.clone();
                            platform::webview_add_extension_with_cb(&self.sidebar_wv, p, move |res| {
                                let _ = p_ext.send_event(UserEvent::ExtensionInstallCompleted {
                                    ext: ext_cb,
                                    ok: res.is_ok(),
                                    error: res.err(),
                                });
                            });
                            return json!({ "ok": true, "installing": true });
                        }
                        self.push_overlay_js("ext_error", json!({ "message": "Missing extension install path" }));
                        json!({ "ok": false, "error": "Missing extension install path" })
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
                if self.notes_open
                    && let Some(ref nw) = self.notes_wv
                {
                    let items = self.db.list_notes(&sp.id).unwrap_or_default();
                    self.push_js(nw, "notes_data", json!({ "items": items }));
                }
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
                self.hide_cmd_panel();
                if let Some(sp) = msg.get("space_id").and_then(|v| v.as_str()) {
                    self.active_space_id = sp.to_string();
                    let _ = self.db.set_setting_raw("active_space_id", sp);
                    let target = self
                        .space_last_tab
                        .get(sp)
                        .filter(|tid| self.tabs.iter().any(|t| &t.id == *tid && t.space_id == sp))
                        .cloned()
                        .or_else(|| self.tabs.iter().find(|t| t.space_id == sp).map(|t| t.id.clone()));
                    if self.notes_open
                        && let Some(ref nw) = self.notes_wv
                    {
                        let items = self.db.list_notes(sp).unwrap_or_default();
                        self.push_js(nw, "notes_data", json!({ "items": items }));
                    }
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
                self.hide_cmd_panel();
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
                    if t.engine == CoreEngine::Chrome
                        && let Some(wv) = self.chrome_tabs.remove(&t.id)
                    {
                        platform::unregister_navigation_error_handler(&wv);
                        platform::unregister_shield_script(&t.id);
                    }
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
                let count = self.trim_and_sleep_all_inactive(window);
                let message = if count > 0 {
                    format!("Trimmed RAM · hibernated {count} idle tab(s)")
                } else {
                    "RAM trimmed · 0 idle tabs to hibernate".to_string()
                };
                self.push_js(&self.sidebar_wv, "toast", json!({ "message": message }));
                json!({ "ok": true, "hibernated_count": count, "ram": self.ram })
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
                self.hide_cmd_panel();
                let view = msg.get("view").and_then(|v| v.as_str()).unwrap_or("home");
                let step = msg.get("step").and_then(|v| v.as_u64());
                let filter = msg.get("filter").and_then(|v| v.as_str());
                self.overlay_view = Some(view.to_string());
                self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                if view == "home" {
                    self.push_home_data();
                } else if view == "extensions" {
                    let exts = self.db.list_extensions().unwrap_or_default();
                    let scripts = self.db.list_user_scripts().unwrap_or_default();
                    self.push_overlay_js("extensions_data", json!({ "items": exts }));
                    self.push_overlay_js("user_scripts_data", json!({ "items": scripts }));
                }
                let mut payload = json!({ "view": view, "snapshot": self.snapshot_json(window) });
                if let Some(st) = step {
                    payload["step"] = json!(st);
                }
                if let Some(flt) = filter {
                    payload["filter"] = json!(flt);
                }
                self.push_overlay_js("view", payload);
                self.broadcast_state(window);
                json!({ "ok": true, "view": view })
            }
            "sync_overlay_view" => {
                let view = msg.get("view").and_then(|v| v.as_str()).unwrap_or("home");
                if !view.is_empty() && view.len() <= 24 {
                    self.overlay_view = Some(view.to_string());
                    if view == "home" {
                        self.push_home_data();
                    }
                    self.broadcast_state(window);
                }
                json!({ "ok": true, "view": view })
            }
            "pick_file" => {
                let folder = msg.get("folder").and_then(|v| v.as_bool()).unwrap_or(false);
                let title = msg.get("title").and_then(|v| v.as_str()).unwrap_or(if folder { "Choose folder" } else { "Choose file" });
                let target_id = msg.get("target_id").and_then(|v| v.as_str()).unwrap_or("");
                if target_id.is_empty() {
                    return json!({ "ok": false });
                }
                if let Some(picked) = platform::pick_path_native(folder, title) {
                    self.push_overlay_js("picked_file", json!({ "target_id": target_id, "path": picked }));
                    json!({ "ok": true, "path": picked })
                } else {
                    json!({ "ok": false, "cancelled": true })
                }
            }
            "close_overlay" => {
                if self.overlay_view.as_deref() == Some("welcome") {
                    self.mark_onboarding_completed();
                }
                let active_has_page = self.active_tab_id.as_ref().is_some_and(|id| {
                    self.tabs
                        .iter()
                        .any(|t| &t.id == id && !t.url.is_empty() && t.url != "about:blank" && t.url != "vela://home")
                });
                if active_has_page {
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
            "set_ui_zoom" => {
                let next = if msg.get("reset").and_then(|v| v.as_bool()) == Some(true) {
                    100
                } else if let Some(pct) = msg.get("zoom_pct").and_then(|v| v.as_u64()) {
                    clamp_ui_zoom_pct(pct as u32)
                } else if let Some(delta) = msg.get("delta").and_then(|v| v.as_i64()) {
                    step_ui_zoom(self.settings.ui_zoom_pct, delta as i32)
                } else {
                    clamp_ui_zoom_pct(self.settings.ui_zoom_pct)
                };
                self.settings.ui_zoom_pct = next;
                let _ = self.db.save_settings(&self.settings);
                self.apply_ui_zoom(window, #[cfg(target_os = "linux")] gtk_fixed);
                self.broadcast_state(window);
                self.push_js(&self.sidebar_wv, "toast", json!({ "message": format!("Interface zoom: {next}%") }));
                json!({ "ok": true, "ui_zoom_pct": next })
            }
            "smart_zoom" => {
                let delta = msg.get("delta").and_then(|v| v.as_i64()).unwrap_or(0);
                if self.overlay_view.is_some() || self.active_tab_id.is_none() {
                    let payload = if delta > 0 {
                        json!({ "delta": 1 })
                    } else if delta < 0 {
                        json!({ "delta": -1 })
                    } else {
                        json!({ "reset": true })
                    };
                    self.handle_action("set_ui_zoom", &payload, window, event_loop, #[cfg(target_os = "linux")] gtk_fixed)
                } else if let Some(tid) = self.active_tab_id.clone()
                    && let Some(t) = self.tabs.iter().find(|x| x.id == tid)
                {
                    let host = normalize_host(&t.url);
                    if host.is_empty() {
                        json!({ "ok": false })
                    } else {
                        let prefs = self.site_prefs_for_host(&host);
                        let next_z = if delta > 0 {
                            (prefs.zoom_pct + 10).min(200)
                        } else if delta < 0 {
                            prefs.zoom_pct.saturating_sub(10).max(50)
                        } else {
                            100
                        };
                        self.handle_action(
                            "update_site_prefs",
                            &json!({ "host": host, "zoom_pct": next_z }),
                            window,
                            event_loop,
                            #[cfg(target_os = "linux")]
                            gtk_fixed,
                        )
                    }
                } else {
                    json!({ "ok": false })
                }
            }
            "update_settings" => {
                let mut dl_changed = false;
                if let Some(p) = msg.get("preset").and_then(|v| v.as_str()) {
                    self.settings.apply_preset(match p {
                        "balanced" => RamPreset::Balanced,
                        "performance" => RamPreset::Performance,
                        _ => RamPreset::UltraLow,
                    });
                }
                if let Some(v) = msg.get("adblock_enabled").and_then(|v| v.as_bool()) {
                    self.settings.adblock_enabled = v;
                    self.blocker.set_enabled(v);
                    let p_ab = self.proxy.clone();
                    platform::sync_network_adblock_rules(&self.blocker, move |_| {
                        let _ = p_ab.send_event(UserEvent::AdblockRulesReady);
                    });
                    self.apply_shield_to_all_tabs();
                }
                if let Some(v) = msg.get("protect_audio_tabs").and_then(|v| v.as_bool()) { self.settings.protect_audio_tabs = v; }
                if let Some(v) = msg.get("max_total_ram_mb").and_then(|v| v.as_u64()) { self.settings.max_total_ram_mb = v.clamp(256, 8192); }
                if let Some(v) = msg.get("auto_archive_hours").and_then(|v| v.as_u64()) { self.settings.auto_archive_hours = v; }
                if let Some(v) = msg.get("default_engine").and_then(|v| v.as_str()) {
                    self.settings.default_engine = CoreEngine::from_str_lossy(v);
                }
                if let Some(v) = msg.get("startup_behavior").and_then(|v| v.as_str()) {
                    self.settings.startup_behavior = if v == "restore" { "restore".to_string() } else { "home".to_string() };
                }
                if let Some(v) = msg.get("download_dir").and_then(|v| v.as_str()) {
                    self.settings.download_dir = v.trim().to_string();
                    dl_changed = true;
                }
                if let Some(v) = msg.get("ask_download_location").and_then(|v| v.as_bool()) {
                    self.settings.ask_download_location = v;
                    dl_changed = true;
                }
                if let Some(v) = msg.get("https_first").and_then(|v| v.as_bool()) {
                    self.settings.https_first = v;
                }
                if let Some(v) = msg.get("strict_tracking_protection").and_then(|v| v.as_bool()) {
                    self.settings.strict_tracking_protection = v;
                    self.blocker.set_strict(v);
                    let p_ab = self.proxy.clone();
                    platform::sync_network_adblock_rules(&self.blocker, move |_| {
                        let _ = p_ab.send_event(UserEvent::AdblockRulesReady);
                    });
                }
                if let Some(arr) = msg.get("custom_filter_urls").and_then(|v| v.as_array()) {
                    self.settings.custom_filter_urls = arr
                        .iter()
                        .filter_map(|x| x.as_str())
                        .map(|s| s.trim().to_string())
                        .filter(|s| s.starts_with("https://"))
                        .collect();
                } else if let Some(raw) = msg.get("custom_filter_urls").and_then(|v| v.as_str()) {
                    self.settings.custom_filter_urls = raw
                        .lines()
                        .map(|s| s.trim().to_string())
                        .filter(|s| s.starts_with("https://"))
                        .collect();
                }
                if let Some(v) = msg.get("custom_filter_rules").and_then(|v| v.as_str()) {
                    self.settings.custom_filter_rules = v.to_string();
                    let _ = self.blocker.load_custom_rules(v);
                    let p_ab = self.proxy.clone();
                    platform::sync_network_adblock_rules(&self.blocker, move |_| {
                        let _ = p_ab.send_event(UserEvent::AdblockRulesReady);
                    });
                }
                if let Some(v) = msg.get("password_offer_save").and_then(|v| v.as_bool()) {
                    self.settings.password_offer_save = v;
                }
                if let Some(v) = msg.get("password_autofill").and_then(|v| v.as_bool()) {
                    self.settings.password_autofill = v;
                }
                if let Some(v) = msg.get("auto_update_check").and_then(|v| v.as_bool()) {
                    self.settings.auto_update_check = v;
                }
                if let Some(v) = msg.get("vault_require_os_auth").and_then(|v| v.as_bool()) {
                    self.settings.vault_require_os_auth = v;
                }
                if let Some(v) = msg.get("default_page_zoom_pct").and_then(|v| v.as_u64()) {
                    self.settings.default_page_zoom_pct = (v as u32).clamp(50, 200);
                }
                if let Some(v) = msg.get("autoplay_policy").and_then(|v| v.as_str()) {
                    self.settings.autoplay_policy = match v {
                        "muted" => "muted".to_string(),
                        "block" => "block".to_string(),
                        _ => "allow".to_string(),
                    };
                }
                if let Some(v) = msg.get("auto_pip_on_tab_switch").and_then(|v| v.as_bool()) {
                    self.settings.auto_pip_on_tab_switch = v;
                }
                if let Some(v) = msg.get("external_links_mini").and_then(|v| v.as_bool()) {
                    self.settings.external_links_mini = v;
                }
                if let Some(v) = msg.get("mailto_handler").and_then(|v| v.as_str()) {
                    self.settings.mailto_handler = match v {
                        "gmail" | "outlook" | "fastmail" | "proton" => v.to_string(),
                        _ => "system".to_string(),
                    };
                }
                if dl_changed && let Ok(mut g) = self.download_config.lock() {
                    let dir = if !self.settings.download_dir.is_empty() {
                        PathBuf::from(&self.settings.download_dir)
                    } else {
                        dirs::download_dir().unwrap_or_else(|| self.data_dir.join("downloads"))
                    };
                    *g = (dir, self.settings.ask_download_location);
                }
                if let Some(v) = msg.get("ui_zoom_pct").and_then(|v| v.as_u64()) {
                    self.settings.ui_zoom_pct = clamp_ui_zoom_pct(v as u32);
                    self.apply_ui_zoom(window, #[cfg(target_os = "linux")] gtk_fixed);
                }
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
                let mut compat_changed = false;
                if let Some(c) = msg.get("compat_mode").and_then(|v| v.as_bool()) {
                    compat_changed = prefs.compat_mode != c;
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
                if compat_changed {
                    for t in &self.tabs {
                        if normalize_host(&t.url) == host {
                            self.apply_shield_to_tab(&t.id, &host, true);
                        }
                    }
                }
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
                    for t in &self.tabs {
                        if normalize_host(&t.url) == host {
                            self.apply_shield_to_tab(&t.id, &host, true);
                        }
                    }
                    self.broadcast_state(window);
                    return json!({ "ok": true, "host": host, "allowlisted": allowlisted });
                }
                json!({ "ok": false, "error": "host required" })
            }
            "reset_site_permissions" => {
                let host_opt = msg.get("host").and_then(|v| v.as_str()).map(normalize_host).filter(|s| !s.is_empty());
                let removed = self.db.clear_permissions(host_opt.as_deref()).unwrap_or(0);
                if let Ok(mut cache) = self.perm_cache.lock() {
                    if let Some(ref h) = host_opt {
                        cache.retain(|(origin, _), _| origin != h);
                    } else {
                        cache.clear();
                    }
                }
                let msg_txt = if let Some(h) = host_opt {
                    format!("Reset permissions for {h}")
                } else {
                    format!("Reset all site permissions ({removed})")
                };
                self.push_js(&self.sidebar_wv, "toast", json!({ "message": msg_txt }));
                self.push_overlay_js("toast", json!({ "message": msg_txt }));
                self.broadcast_state(window);
                json!({ "ok": true, "removed": removed })
            }
            "gecko_status" => {
                json!({ "ok": true, "gecko_setup": self.gecko_setup })
            }
            "gecko_retry_setup" => {
                let override_metered = msg
                    .get("override_metered")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                if self.gecko_user_removed {
                    self.gecko_user_removed = false;
                    self.gecko_setup.user_removed = false;
                    let _ = self.db.set_setting_raw("gecko_user_removed", "false");
                }
                if self.gecko_setup.state != "ready" {
                    self.gecko_setup.error_message = None;
                    self.start_gecko_setup(override_metered);
                }
                self.broadcast_state(window);
                json!({ "ok": true, "gecko_setup": self.gecko_setup })
            }
            "gecko_open_in_primary" => {
                let target_tid = self
                    .pending_gecko_tab_id
                    .take()
                    .or_else(|| self.active_tab_id.clone());
                if self.overlay_view.as_deref() == Some("gecko_preparing") {
                    self.overlay_view = None;
                    self.overlay_wv = None;
                }
                if let Some(tid) = target_tid {
                    let _ = self.switch_tab_engine(
                        &tid,
                        CoreEngine::Chrome,
                        false,
                        window,
                        #[cfg(target_os = "linux")]
                        gtk_fixed,
                    );
                } else {
                    self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
                    self.broadcast_state(window);
                }
                json!({ "ok": true, "gecko_setup": self.gecko_setup })
            }
            "gecko_remove_managed" => {
                self.firefox.shutdown();
                self.gecko_manager.cancel();
                if let Err(err) = vela_core::remove_managed_gecko(&self.data_dir) {
                    self.gecko_setup.error_message = Some(err.clone());
                    self.push_js(
                        &self.sidebar_wv,
                        "toast",
                        json!({ "message": format!("Could not remove managed Gecko: {err}") }),
                    );
                    self.broadcast_state(window);
                    return json!({ "ok": false, "error": err, "gecko_setup": self.gecko_setup });
                }
                self.gecko_user_removed = true;
                self.gecko_auto_setup_started = true;
                self.pending_gecko_tab_id = None;
                let _ = self.db.set_setting_raw("gecko_user_removed", "true");
                self.gecko_setup = GeckoSetupStatus {
                    state: "removed".to_string(),
                    source: "none".to_string(),
                    version: None,
                    progress_pct: 0,
                    downloaded_bytes: 0,
                    download_bytes: None,
                    installed_bytes: None,
                    installed_bytes_exact: false,
                    update_pending_version: None,
                    error_message: None,
                    user_removed: true,
                    separate_window_platform: vela_core::separate_window_platform(),
                    window_notice_shown: self.gecko_window_notice_shown,
                };
                self.firefox.set_preferred_source("none".to_string());
                self.push_js(
                    &self.sidebar_wv,
                    "toast",
                    json!({ "message": "Removed Vela's managed Gecko copy" }),
                );
                self.broadcast_state(window);
                json!({ "ok": true, "gecko_setup": self.gecko_setup })
            }
            "gecko_dismiss_window_notice" => {
                self.gecko_window_notice_shown = true;
                self.gecko_setup.window_notice_shown = true;
                let _ = self.db.set_setting_raw("gecko_window_notice_shown", "true");
                self.broadcast_state(window);
                json!({ "ok": true, "gecko_setup": self.gecko_setup })
            }
            "gecko_check_update" => {
                self.start_gecko_update_check(true);
                json!({ "ok": true, "gecko_setup": self.gecko_setup })
            }
            "rescan_firefox" => {
                // Backward-compatible harmless alias: never touches or migrates tabs.
                self.broadcast_state(window);
                json!({
                    "ok": true,
                    "firefox_available": true,
                    "gecko_setup": self.gecko_setup
                })
            }
            "rename_tab" => {
                let Some(tid) = msg.get("tab_id").and_then(|v| v.as_str()) else {
                    return json!({ "ok": false, "error": "missing tab_id" });
                };
                let new_title = msg.get("title").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                if let Some(t) = self.tabs.iter_mut().find(|x| x.id == tid) {
                    if new_title.is_empty() {
                        self.custom_tab_titles.remove(tid);
                        let h = normalize_host(&t.url);
                        t.title = if h.is_empty() { "New Tab".to_string() } else { h };
                    } else {
                        self.custom_tab_titles.insert(tid.to_string());
                        t.title = new_title;
                    }
                    let t_clone = t.clone();
                    self.persist_tab(&t_clone);
                    self.broadcast_state(window);
                    return json!({ "ok": true, "title": t_clone.title });
                }
                json!({ "ok": false })
            }
            "rename_active_tab" => {
                if let Some(tid) = self.active_tab_id.clone() {
                    self.push_js(&self.sidebar_wv, "rename_active_tab", json!({ "tab_id": tid }));
                    return json!({ "ok": true, "tab_id": tid });
                }
                json!({ "ok": false })
            }
            "toggle_pin_tab" => {
                if let Some(tid) = self.active_tab_id.clone()
                    && let Some(t) = self.tabs.iter().find(|x| x.id == tid)
                {
                    let next_g = if t.group_kind == TabGroupKind::Pinned { "today" } else { "pinned" };
                    return self.handle_action("move_tab", &json!({ "tab_id": tid, "group": next_g }), window, event_loop, #[cfg(target_os = "linux")] gtk_fixed);
                }
                json!({ "ok": false })
            }
            "sleep_active_tab" => {
                if let Some(tid) = self.active_tab_id.clone() {
                    return self.handle_action("sleep_tab", &json!({ "tab_id": tid }), window, event_loop, #[cfg(target_os = "linux")] gtk_fixed);
                }
                json!({ "ok": false })
            }
            "open_file" => {
                if let Some(path) = platform::pick_path_native(false, "Open File")
                    && let Ok(url) = url::Url::from_file_path(&path)
                {
                    return match self.create_tab(url.as_str(), None, TabGroupKind::Today, window, #[cfg(target_os = "linux")] gtk_fixed) {
                        Ok(id) => json!({ "ok": true, "tab_id": id }),
                        Err(e) => json!({ "ok": false, "error": e }),
                    };
                }
                json!({ "ok": false, "cancelled": true })
            }
            "save_page_as" => {
                if let Some(tid) = self.active_tab_id.clone() {
                    self.save_page_armed_tab_id = Some(tid.clone());
                    self.eval_on_tab(
                        &tid,
                        "try{const html='<!doctype html>\\n'+document.documentElement.outerHTML;window.ipc.postMessage(JSON.stringify({vela_internal:'save_page_html',title:document.title||location.hostname||'page',html}));}catch{}",
                    );
                    return json!({ "ok": true });
                }
                json!({ "ok": false, "error": "no active tab" })
            }
            "export_pdf" => {
                if let Some(tid) = self.active_tab_id.clone()
                    && let Some(wv) = self.chrome_tabs.get(&tid)
                {
                    let tab_title = self
                        .tabs
                        .iter()
                        .find(|t| t.id == tid)
                        .map(|t| t.title.clone())
                        .unwrap_or_else(|| "page".to_string());
                    let safe_stem: String = tab_title
                        .chars()
                        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
                        .take(48)
                        .collect();
                    let trimmed_stem = safe_stem.trim_matches('-');
                    let stem = if trimmed_stem.is_empty() { "vela-page" } else { trimmed_stem };
                    let default_name = format!("{stem}.pdf");
                    let dl_base = self
                        .download_config
                        .lock()
                        .ok()
                        .map(|g| g.0.clone())
                        .unwrap_or_else(|| dirs::download_dir().unwrap_or_else(|| self.data_dir.clone()));
                    if let Some(dest) = platform::save_path_native(&default_name, Some(&dl_base), "Export Page as PDF") {
                        let p_pdf = self.proxy.clone();
                        let dest_str = dest.clone();
                        platform::webview_export_pdf(wv, PathBuf::from(dest), move |res| match res {
                            Ok(p) => {
                                let _ = p_pdf.send_event(UserEvent::PdfExported {
                                    path: p.to_string_lossy().to_string(),
                                    ok: true,
                                    error: None,
                                });
                            }
                            Err(err) => {
                                let _ = p_pdf.send_event(UserEvent::PdfExported {
                                    path: dest_str,
                                    ok: false,
                                    error: Some(err),
                                });
                            }
                        });
                        return json!({ "ok": true, "exporting": true });
                    }
                    return json!({ "ok": false, "cancelled": true });
                }
                self.handle_action("print_page", &json!({}), window, event_loop, #[cfg(target_os = "linux")] gtk_fixed)
            }
            "share_email" => {
                let tab = self.active_tab_id.as_ref().and_then(|id| self.tabs.iter().find(|t| &t.id == id));
                if let Some(t) = tab {
                    let enc = |s: &str| -> String {
                        s.bytes().flat_map(|b| match b {
                            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => vec![b as char],
                            b' ' => vec!['+'],
                            _ => format!("%{b:02X}").chars().collect(),
                        }).collect()
                    };
                    let mailto = format!("mailto:?subject={}&body={}", enc(&t.title), enc(&t.url));
                    let _ = self.proxy.send_event(UserEvent::MailtoLink { url: mailto });
                    return json!({ "ok": true });
                }
                json!({ "ok": false })
            }
            "export_bookmarks" => {
                let dl_base = self.download_config.lock().ok().map(|g| g.0.clone())
                    .unwrap_or_else(|| dirs::download_dir().unwrap_or_else(|| self.data_dir.clone()));
                if let Some(dest) = platform::save_path_native("vela-bookmarks.html", Some(&dl_base), "Export Bookmarks") {
                    match self.db.export_bookmarks_html(Path::new(&dest)) {
                        Ok(n) => {
                            let m = format!("Exported {n} bookmark(s) to {dest}");
                            self.push_js(&self.sidebar_wv, "toast", json!({ "message": m }));
                            self.push_overlay_js("toast", json!({ "message": m }));
                            return json!({ "ok": true, "count": n, "path": dest });
                        }
                        Err(e) => return json!({ "ok": false, "error": e.to_string() }),
                    }
                }
                json!({ "ok": false, "cancelled": true })
            }
            "export_history" => {
                let dl_base = self.download_config.lock().ok().map(|g| g.0.clone())
                    .unwrap_or_else(|| dirs::download_dir().unwrap_or_else(|| self.data_dir.clone()));
                if let Some(dest) = platform::save_path_native("vela-history.csv", Some(&dl_base), "Export History") {
                    match self.db.export_history_csv(Path::new(&dest)) {
                        Ok(n) => {
                            let m = format!("Exported {n} history entries to {dest}");
                            self.push_js(&self.sidebar_wv, "toast", json!({ "message": m }));
                            self.push_overlay_js("toast", json!({ "message": m }));
                            return json!({ "ok": true, "count": n, "path": dest });
                        }
                        Err(e) => return json!({ "ok": false, "error": e.to_string() }),
                    }
                }
                json!({ "ok": false, "cancelled": true })
            }
            "nav_hard_reload" => {
                if let Some(tid) = self.active_tab_id.clone() {
                    self.eval_on_tab(&tid, "try { location.reload(true); } catch { location.reload(); }");
                    return json!({ "ok": true });
                }
                json!({ "ok": false })
            }
            "toggle_pip" => {
                if let Some(tid) = self.active_tab_id.clone() {
                    self.eval_on_tab(
                        &tid,
                        "try{const v=Array.from(document.querySelectorAll('video')).find(x=>!x.ended);if(v){if(typeof v.webkitSetPresentationMode==='function'){v.webkitSetPresentationMode(v.webkitPresentationMode==='picture-in-picture'?'inline':'picture-in-picture');}else if(document.pictureInPictureElement){document.exitPictureInPicture().catch(()=>{});}else if(typeof v.requestPictureInPicture==='function'){v.requestPictureInPicture().catch(()=>{});}}}catch{}",
                    );
                    return json!({ "ok": true });
                }
                json!({ "ok": false })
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
                // Keep in-flight entries: their completion must still find the staging
                // path to finalize or delete it.
                self.downloads.retain(|d| d.status == "downloading");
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
                self.push_js(
                    &self.sidebar_wv,
                    "toast",
                    json!({ "message": format!("Dual-Core Mirror Split: {} | Firefox (cookies synced)", primary_core_label()) }),
                );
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
                        self.push_js(&self.sidebar_wv, "toast", json!({ "message": format!("DevTools shortcut works on {} tabs", primary_core_label()) }));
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
                let c_cache = msg.get("cache").and_then(|v| v.as_bool()).unwrap_or(false);
                let range = msg.get("time_range").and_then(|v| v.as_str()).unwrap_or("all");
                let now_ms = Utc::now().timestamp_millis();
                let since_ms = match range {
                    "1h" => Some(now_ms - 3_600_000),
                    "24h" => Some(now_ms - 86_400_000),
                    "7d" => Some(now_ms - 604_800_000),
                    _ => None,
                };
                let _ = self.db.clear_browsing_data_since(since_ms, c_hist, c_arch, c_prefs, c_ck);
                if c_prefs {
                    self.site_prefs = self.db.list_site_prefs().unwrap_or_default();
                }
                if c_cache || c_ck {
                    for wv in self.chrome_tabs.values() {
                        let _ = wv.clear_all_browsing_data();
                    }
                    if let Some(ref ov) = self.overlay_wv {
                        let _ = ov.clear_all_browsing_data();
                    }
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
                self.find_open = true;
                self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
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
                self.find_open = false;
                self.layout_viewports(window, #[cfg(target_os = "linux")] gtk_fixed);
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
                match TrackerBlocker::update_filter_lists_with_extras(&filters_dir, &self.settings.custom_filter_urls) {
                    Ok(added) => {
                        let _ = self.blocker.load_custom_rules(&self.settings.custom_filter_rules);
                        let _ = self.blocker.load_filter_dir(&filters_dir);
                        let p_ab = self.proxy.clone();
                        platform::sync_network_adblock_rules(&self.blocker, move |compiled| {
                            let _ = p_ab.send_event(UserEvent::AdblockRulesReady);
                            let _ = compiled;
                        });
                        let active = platform::active_network_adblock_rule_count(&self.blocker);
                        self.push_overlay_js( "toast", json!({ "message": format!("Updated filter lists: {added} pure domains ({active} active network rules)") }));
                        self.broadcast_state(window);
                        json!({ "ok": true, "added": added, "filter_rule_count": active })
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
            "download_and_install_update" => {
                if self.update_install.is_active() {
                    return json!({ "ok": false, "error": "An update is already in progress." });
                }
                self.update_cancel.store(false, Ordering::Relaxed);
                let cached = self.update_status.clone();
                let init_state = vela_core::updater::UpdateInstallState {
                    state: "downloading".to_string(),
                    target_version: cached.as_ref().and_then(|r| r.latest_version.clone()),
                    progress_pct: 0,
                    downloaded_bytes: 0,
                    total_bytes: cached.as_ref().and_then(|r| r.asset_size),
                    staged_path: None,
                    message: "Preparing update download...".to_string(),
                    error_message: None,
                };
                self.update_install = init_state;
                self.broadcast_state(window);

                let p = self.proxy.clone();
                let data_dir = self.data_dir.clone();
                let cancel_flag = self.update_cancel.clone();
                std::thread::spawn(move || {
                    let release = match cached {
                        Some(r) if r.status == "update_available" => r,
                        _ => {
                            let scanned =
                                vela_core::updater::check_latest_release(env!("CARGO_PKG_VERSION"));
                            let _ = p.send_event(UserEvent::UpdateCheckFinished(scanned.clone()));
                            scanned
                        }
                    };
                    if release.status != "update_available" {
                        let msg = if release.message.is_empty() {
                            "Vela is already up to date.".to_string()
                        } else {
                            release.message.clone()
                        };
                        let _ = p.send_event(UserEvent::UpdateInstallProgress(
                            vela_core::updater::UpdateInstallState {
                                state: "error".to_string(),
                                target_version: release.latest_version.clone(),
                                progress_pct: 0,
                                downloaded_bytes: 0,
                                total_bytes: None,
                                staged_path: None,
                                message: msg.clone(),
                                error_message: Some(msg),
                            },
                        ));
                        return;
                    }
                    if release.asset_url.is_none() || release.checksums_url.is_none() {
                        let msg = "This release is missing a verified download asset or SHA256SUMS.txt."
                            .to_string();
                        let _ = p.send_event(UserEvent::UpdateInstallProgress(
                            vela_core::updater::UpdateInstallState {
                                state: "error".to_string(),
                                target_version: release.latest_version.clone(),
                                progress_pct: 0,
                                downloaded_bytes: 0,
                                total_bytes: release.asset_size,
                                staged_path: None,
                                message: msg.clone(),
                                error_message: Some(msg),
                            },
                        ));
                        return;
                    }

                    let target_ver = release
                        .latest_version
                        .clone()
                        .unwrap_or_else(|| "latest".to_string());
                    let p_dl = p.clone();
                    let staged_res = vela_core::updater::download_and_verify_update(
                        &data_dir,
                        &release,
                        &cancel_flag,
                        move |st| {
                            let _ = p_dl.send_event(UserEvent::UpdateInstallProgress(st));
                        },
                    );
                    let staged_path = match staged_res {
                        Ok(path) => path,
                        Err(err) => {
                            if cancel_flag.load(Ordering::Relaxed)
                                || err.to_ascii_lowercase().contains("cancel")
                            {
                                let mut idle = vela_core::updater::UpdateInstallState::idle();
                                idle.message = "Update download canceled.".to_string();
                                let _ = p.send_event(UserEvent::UpdateInstallProgress(idle));
                            } else {
                                let _ = p.send_event(UserEvent::UpdateInstallProgress(
                                    vela_core::updater::UpdateInstallState {
                                        state: "error".to_string(),
                                        target_version: Some(target_ver),
                                        progress_pct: 0,
                                        downloaded_bytes: 0,
                                        total_bytes: release.asset_size,
                                        staged_path: None,
                                        message: err.clone(),
                                        error_message: Some(err),
                                    },
                                ));
                            }
                            return;
                        }
                    };

                    let staged_str = staged_path.to_string_lossy().to_string();
                    let _ = p.send_event(UserEvent::UpdateInstallProgress(
                        vela_core::updater::UpdateInstallState {
                            state: "installing".to_string(),
                            target_version: Some(target_ver.clone()),
                            progress_pct: 100,
                            downloaded_bytes: release.asset_size.unwrap_or(0),
                            total_bytes: release.asset_size,
                            staged_path: Some(staged_str.clone()),
                            message: format!("Preparing Vela {target_ver} installer..."),
                            error_message: None,
                        },
                    ));

                    match vela_core::updater::stage_and_launch_update(
                        &data_dir,
                        &staged_path,
                        &target_ver,
                    ) {
                        Ok(vela_core::updater::UpdateLaunchOutcome::Restarting { message }) => {
                            let _ = p.send_event(UserEvent::UpdateInstallProgress(
                                vela_core::updater::UpdateInstallState {
                                    state: "restarting".to_string(),
                                    target_version: Some(target_ver),
                                    progress_pct: 100,
                                    downloaded_bytes: release.asset_size.unwrap_or(0),
                                    total_bytes: release.asset_size,
                                    staged_path: Some(staged_str),
                                    message,
                                    error_message: None,
                                },
                            ));
                            let _ = p.send_event(UserEvent::UpdateReadyToRestart);
                        }
                        Ok(vela_core::updater::UpdateLaunchOutcome::ManualFallback {
                            path,
                            message,
                        }) => {
                            let _ = p.send_event(UserEvent::UpdateInstallProgress(
                                vela_core::updater::UpdateInstallState {
                                    state: "ready_manual".to_string(),
                                    target_version: Some(target_ver),
                                    progress_pct: 100,
                                    downloaded_bytes: release.asset_size.unwrap_or(0),
                                    total_bytes: release.asset_size,
                                    staged_path: Some(path.to_string_lossy().to_string()),
                                    message,
                                    error_message: None,
                                },
                            ));
                        }
                        Err(err) => {
                            let _ = p.send_event(UserEvent::UpdateInstallProgress(
                                vela_core::updater::UpdateInstallState {
                                    state: "error".to_string(),
                                    target_version: Some(target_ver),
                                    progress_pct: 100,
                                    downloaded_bytes: release.asset_size.unwrap_or(0),
                                    total_bytes: release.asset_size,
                                    staged_path: Some(staged_str),
                                    message: err.clone(),
                                    error_message: Some(err),
                                },
                            ));
                        }
                    }
                });
                json!({ "ok": true, "started": true })
            }
            "cancel_update_download" => {
                self.update_cancel.store(true, Ordering::Relaxed);
                json!({ "ok": true })
            }
            "toggle_adblock" => {
                self.settings.adblock_enabled = !self.settings.adblock_enabled;
                self.blocker.set_enabled(self.settings.adblock_enabled);
                let _ = self.db.save_settings(&self.settings);
                let p_ab = self.proxy.clone();
                platform::sync_network_adblock_rules(&self.blocker, move |_| {
                    let _ = p_ab.send_event(UserEvent::AdblockRulesReady);
                });
                self.apply_shield_to_all_tabs();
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
                if let Some(id) = msg.get("id").and_then(|v| v.as_str()) {
                    if self.settings.vault_require_os_auth && platform::vault_os_auth_capability().0 {
                        let p_auth = self.proxy.clone();
                        let id_own = id.to_string();
                        platform::prompt_vault_os_auth("Unlock Vela Vault to copy your saved password", move |res| {
                            let _ = p_auth.send_event(UserEvent::VaultAuthCompleted {
                                ok: res.is_ok(),
                                error: res.err(),
                                action: "copy".to_string(),
                                id: id_own,
                            });
                        });
                        return json!({ "ok": true, "auth_pending": true });
                    }
                    if let Ok(Some(pw)) = self.db.reveal_vault_password(id) {
                        copy_to_clipboard(&pw);
                        self.push_overlay_js( "toast", json!({ "message": "Password copied to clipboard" }));
                        return json!({ "ok": true });
                    }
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

pub(crate) fn clean_tracking_url(raw: &str) -> (String, usize) {
    let Ok(mut parsed) = url::Url::parse(raw) else {
        return (raw.to_string(), 0);
    };
    let is_tracker = |k: &str| {
        let low = k.to_ascii_lowercase();
        low.starts_with("utm_")
            || matches!(
                low.as_str(),
                "fbclid"
                    | "gclid"
                    | "dclid"
                    | "msclkid"
                    | "mc_cid"
                    | "mc_eid"
                    | "igshid"
                    | "si"
                    | "mkt_tok"
                    | "_hsenc"
                    | "_hsmi"
                    | "yclid"
                    | "ref_src"
                    | "ref_url"
                    | "spm"
                    | "feature"
            )
    };
    let orig_pairs: Vec<(String, String)> = parsed
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    if orig_pairs.is_empty() {
        return (raw.to_string(), 0);
    }
    let kept: Vec<(String, String)> = orig_pairs
        .iter()
        .filter(|(k, _)| !is_tracker(k))
        .cloned()
        .collect();
    let stripped = orig_pairs.len() - kept.len();
    if stripped == 0 {
        return (raw.to_string(), 0);
    }
    if kept.is_empty() {
        parsed.set_query(None);
    } else {
        let mut ser = parsed.query_pairs_mut();
        ser.clear();
        for (k, v) in kept {
            ser.append_pair(&k, &v);
        }
    }
    (parsed.to_string(), stripped)
}

#[cfg(test)]
mod tests {
    use super::clean_tracking_url;

    #[test]
    fn clean_tracking_url_strips_trackers_and_keeps_real_params() {
        let (out, n) = clean_tracking_url("https://example.com/watch?v=abc123&utm_source=news&utm_campaign=fall&fbclid=xyz");
        assert_eq!(out, "https://example.com/watch?v=abc123");
        assert_eq!(n, 3);
        let (out2, n2) = clean_tracking_url("https://example.com/post?gclid=123&si=456");
        assert_eq!(out2, "https://example.com/post");
        assert_eq!(n2, 2);
        let (out3, n3) = clean_tracking_url("https://example.com/docs?page=2");
        assert_eq!(out3, "https://example.com/docs?page=2");
        assert_eq!(n3, 0);
    }
}

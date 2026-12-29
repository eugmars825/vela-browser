use crate::platform::{FirefoxDock, ProcessGuard, ViewportRect};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;
use tokio::runtime::Runtime;
use vela_core::bidi::{BiDiEvent, FirefoxBiDiClient};
use vela_core::gecko::{
    GeckoProfileManager, detect_managed_firefox_binary, detect_system_firefox_binary,
};
use vela_core::models::{DockMode, PortableCookie};

/// Manages the strictly lazy-spawned Gecko process (0 MB when idle),
/// its WebDriver BiDi connection, 1:1 tab -> context map, and platform docking.
pub struct FirefoxCoreHost {
    rt: Arc<Runtime>,
    data_dir: PathBuf,
    guard: Option<ProcessGuard>,
    child: Option<Child>,
    root_pid: Option<u32>,
    bidi: Option<Arc<FirefoxBiDiClient>>,
    port: Option<u16>,
    /// tab_id -> BiDi browsingContext UUID
    tab_contexts: HashMap<String, String>,
    /// space_id -> BiDi userContext UUID (for isolated Work/Dev/Private Space containers)
    space_user_contexts: HashMap<String, String>,
    on_channel_msg: Option<Arc<dyn Fn(String, String) + Send + Sync>>,
    dock: FirefoxDock,
    last_dock_ctx: Option<(isize, ViewportRect, bool, DockMode)>,
    idle_since_ms: Option<i64>,
    last_error: Option<String>,
    preferred_source: String,
    just_launched: bool,
}

impl FirefoxCoreHost {
    pub fn new(rt: Arc<Runtime>, data_dir: PathBuf) -> Self {
        Self {
            rt,
            data_dir,
            guard: ProcessGuard::new(),
            child: None,
            root_pid: None,
            bidi: None,
            port: None,
            tab_contexts: HashMap::new(),
            space_user_contexts: HashMap::new(),
            on_channel_msg: None,
            dock: FirefoxDock::default(),
            last_dock_ctx: None,
            idle_since_ms: None,
            last_error: None,
            preferred_source: "none".to_string(),
            just_launched: false,
        }
    }

    pub fn set_preferred_source(&mut self, source: String) {
        self.preferred_source = source;
    }

    pub fn take_just_launched(&mut self) -> bool {
        let v = self.just_launched;
        self.just_launched = false;
        v
    }

    fn resolve_firefox_binary(&self) -> Option<PathBuf> {
        match self.preferred_source.as_str() {
            "managed" => detect_managed_firefox_binary(&self.data_dir)
                .or_else(detect_system_firefox_binary),
            "system" => detect_system_firefox_binary()
                .or_else(|| detect_managed_firefox_binary(&self.data_dir)),
            _ => detect_managed_firefox_binary(&self.data_dir)
                .or_else(detect_system_firefox_binary),
        }
    }

    pub fn set_channel_callback(
        &mut self,
        cb: Arc<dyn Fn(String, String) + Send + Sync>,
    ) {
        self.on_channel_msg = Some(cb);
    }

    pub fn is_running(&mut self) -> bool {
        let job_pids = self.guard.as_ref().map(|g| g.pids()).unwrap_or_default();
        if let Some(child) = self.child.as_mut() {
            match child.try_wait() {
                Ok(None) => return true,
                _ => {
                    // Windows launcher stub may exit with 0 after handing off to the real browser PID inside our Job Object.
                    if !job_pids.is_empty() {
                        self.child = None;
                        self.root_pid = job_pids.first().copied();
                        return true;
                    }
                    self.child = None;
                    self.root_pid = None;
                    self.bidi = None;
                    self.port = None;
                    self.tab_contexts.clear();
                    self.space_user_contexts.clear();
                    self.dock.reset();
                    return false;
                }
            }
        }
        if !job_pids.is_empty() {
            self.root_pid = job_pids.first().copied();
            return true;
        }
        if self.bidi.is_some() || self.dock.hwnd().is_some() {
            self.root_pid = None;
            self.bidi = None;
            self.port = None;
            self.tab_contexts.clear();
            self.space_user_contexts.clear();
            self.dock.reset();
        }
        false
    }

    pub fn root_pids(&mut self) -> Vec<u32> {
        if !self.is_running() {
            return Vec::new();
        }
        let mut pids: Vec<u32> = self.guard.as_ref().map(|g| g.pids()).unwrap_or_default();
        if let Some(pid) = self.root_pid
            && !pids.contains(&pid)
        {
            pids.push(pid);
        }
        pids
    }

    pub fn idle_since_ms(&self) -> Option<i64> {
        self.idle_since_ms
    }

    pub fn mark_idle_now(&mut self, now_ms: i64) {
        if self.idle_since_ms.is_none() {
            self.idle_since_ms = Some(now_ms);
        }
    }

    pub fn clear_idle(&mut self) {
        self.idle_since_ms = None;
    }

    #[allow(dead_code)]
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub fn is_embedded(&self) -> bool {
        self.dock.is_embedded()
    }

    pub fn dock_hwnd(&self) -> Option<isize> {
        self.dock.hwnd()
    }

    pub fn firefox_profile_dir(&self) -> PathBuf {
        self.data_dir.join("profiles").join("firefox-core")
    }

    pub fn ensure_started(
        &mut self,
        dock_ctx: Option<(isize, ViewportRect, bool, DockMode)>,
    ) -> Result<(), String> {
        match self.ensure_started_once(dock_ctx) {
            Ok(()) => Ok(()),
            Err(first_err) => {
                // If an update swap was awaiting its first BiDi health check, roll back immediately
                // and retry the restored previous Gecko copy once.
                if let Some(bad_ver) = vela_core::gecko_setup::rollback_failed_update(&self.data_dir) {
                    eprintln!("Gecko update {bad_ver} failed health check ({first_err}); rolled back.");
                    return self.ensure_started_once(dock_ctx);
                }
                Err(first_err)
            }
        }
    }

    fn ensure_started_once(
        &mut self,
        dock_ctx: Option<(isize, ViewportRect, bool, DockMode)>,
    ) -> Result<(), String> {
        if dock_ctx.is_some() {
            self.last_dock_ctx = dock_ctx;
        }
        if self.is_running() && self.bidi.is_some() {
            if let Some((parent_raw, rect, visible, mode)) = self.last_dock_ctx {
                let _ = self.sync_dock(parent_raw, rect, visible, mode);
            }
            return Ok(());
        }
        // Apply any staged verified update ONLY while Gecko is stopped (Change #6).
        let _ = vela_core::gecko_setup::apply_pending_update_if_stopped(&self.data_dir);

        let Some(bin) = self.resolve_firefox_binary() else {
            let msg = "Gecko is not ready yet. Please wait while Vela finishes setting up Gecko.".to_string();
            self.last_error = Some(msg.clone());
            return Err(msg);
        };
        let profile = GeckoProfileManager::prepare_profile(&self.data_dir)
            .map_err(|e| e.to_string())?;
        let port = GeckoProfileManager::pick_free_port().map_err(|e| e.to_string())?;

        let mut args: Vec<String> = vec!["--no-remote".to_string()];
        #[cfg(target_os = "windows")]
        args.push("--wait-for-browser".to_string());
        args.extend([
            "--profile".to_string(),
            profile.to_string_lossy().to_string(),
            "--remote-debugging-port".to_string(),
            port.to_string(),
            "--remote-allow-hosts".to_string(),
            "localhost,127.0.0.1".to_string(),
            "about:blank".to_string(),
        ]);

        #[cfg(target_os = "windows")]
        {
            let spawned = if let Some(ref guard) = self.guard {
                guard.spawn_hidden_in_job(
                    &bin,
                    &args,
                    &[("MOZ_NO_REMOTE", "1"), ("MOZ_DISABLE_LAUNCHER_PROCESS", "1")],
                )
            } else {
                Command::new(&bin)
                    .env("MOZ_NO_REMOTE", "1")
                    .env("MOZ_DISABLE_LAUNCHER_PROCESS", "1")
                    .args(&args)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .map(|c| {
                        let id = c.id();
                        self.child = Some(c);
                        id
                    })
                    .map_err(|e| e.to_string())
            };
            let pid = spawned.map_err(|e| {
                let msg = format!("Failed to spawn Gecko: {e}");
                self.last_error = Some(msg.clone());
                msg
            })?;
            self.child = None;
            self.root_pid = Some(pid);
        }

        #[cfg(not(target_os = "windows"))]
        {
            let mut cmd = Command::new(&bin);
            cmd.env("MOZ_NO_REMOTE", "1")
                .env("MOZ_DISABLE_LAUNCHER_PROCESS", "1")
                .args(&args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());

            #[cfg(target_os = "linux")]
            {
                use std::os::unix::process::CommandExt;
                unsafe {
                    cmd.pre_exec(|| {
                        libc::setpgid(0, 0);
                        libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                        Ok(())
                    });
                }
            }
            #[cfg(target_os = "macos")]
            {
                use std::os::unix::process::CommandExt;
                unsafe {
                    cmd.pre_exec(|| {
                        libc::setpgid(0, 0);
                        Ok(())
                    });
                }
            }

            let child = cmd.spawn().map_err(|e| {
                let msg = format!("Failed to spawn Gecko: {e}");
                self.last_error = Some(msg.clone());
                msg
            })?;
            let pid = child.id();
            if let Some(guard) = &self.guard {
                guard.attach(&child);
            }
            self.child = Some(child);
            self.root_pid = Some(pid);
        }

        self.port = Some(port);

        // Connect and pre-dock concurrently via tokio::select! so MozillaWindowClass is captured while hidden.
        // Finish session.new() uncancelled; aborting mid-flight leaks an active session slot.
        let ws_url = format!("ws://127.0.0.1:{port}/session");
        let rt = Arc::clone(&self.rt);
        let started_at = std::time::Instant::now();
        let timeout = Duration::from_secs(18);
        let dock_ctx_opt = self.last_dock_ctx;
        let guard_ref = self.guard.as_ref();
        let root_pid_opt = self.root_pid;
        let dock = &mut self.dock;
        let collect_roots = || -> Vec<u32> {
            let mut roots = guard_ref.map(|g| g.pids()).unwrap_or_default();
            if let Some(pid) = root_pid_opt
                && !roots.contains(&pid)
            {
                roots.push(pid);
            }
            roots
        };

        let connect_res = rt.block_on(async {
            let mut tick = tokio::time::interval(Duration::from_millis(25));
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

            let last_err = Arc::new(std::sync::Mutex::new(String::new()));
            let last_err_bg = Arc::clone(&last_err);
            let connect_fut = async {
                let mut attempt: u64 = 0;
                loop {
                    let attempt_ms = (500 + attempt * 200).min(2000);
                    match tokio::time::timeout(
                        Duration::from_millis(attempt_ms),
                        FirefoxBiDiClient::connect(&ws_url),
                    )
                    .await
                    {
                        Ok(Ok((client, rx))) => return Ok::<(FirefoxBiDiClient, tokio::sync::mpsc::UnboundedReceiver<BiDiEvent>), String>((client, rx)),
                        Ok(Err(e)) => {
                            if let Ok(mut g) = last_err_bg.lock() {
                                *g = e.to_string();
                            }
                        }
                        Err(_) => {
                            if let Ok(mut g) = last_err_bg.lock() {
                                *g = "BiDi connect attempt timed out".to_string();
                            }
                        }
                    }
                    attempt += 1;
                    tokio::time::sleep(Duration::from_millis(80)).await;
                }
            };
            tokio::pin!(connect_fut);
            let deadline = tokio::time::sleep(timeout);
            tokio::pin!(deadline);

            let (client, evt_rx) = loop {
                tokio::select! {
                    c = &mut connect_fut => break c,
                    _ = &mut deadline => {
                        let detail = last_err
                            .lock()
                            .map(|g| g.clone())
                            .unwrap_or_default();
                        return Err(format!(
                            "Timed out connecting to Firefox BiDi at {ws_url} after {}s: {detail}",
                            timeout.as_secs()
                        ));
                    }
                    _ = tick.tick() => {
                        if let Some((parent_raw, rect, visible, mode)) = dock_ctx_opt {
                            let roots = collect_roots();
                            if dock.hwnd().is_none() {
                                let _ = dock.try_find_and_attach(&roots, parent_raw, rect, mode, visible);
                            } else {
                                dock.sync_bounds(parent_raw, rect, visible);
                            }
                        }
                    }
                }
            }?;

            let remaining = timeout
                .saturating_sub(started_at.elapsed())
                .max(Duration::from_secs(6));
            let session_res: Result<(), String> = {
                let fail_forced = std::env::var("VELA_GECKO_FORCE_UPDATE_FAIL_HANDSHAKE")
                    .ok()
                    .as_deref()
                    == Some("1")
                    && vela_core::GeckoMeta::load(&self.data_dir)
                        .pending_health_check
                        .is_some();
                let session_fut = async {
                    if fail_forced {
                        return Err("Simulated update health-check failure".to_string());
                    }
                    client.session_new().await.map_err(|e| e.to_string())?;
                    let _ = client.subscribe_default_events().await;
                    let preload_fn = r#"(ch) => {
  try {
    window.__velaReportZap = (sel) => { try { ch(JSON.stringify({ kind: "zap", selector: String(sel || "") })); } catch {} };
    window.__velaReportClip = (title, url, excerpt) => { try { ch(JSON.stringify({ kind: "clip", title: String(title || ""), url: String(url || ""), excerpt: String(excerpt || "") })); } catch {} };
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
        try { ch(JSON.stringify({ kind: "scroll", ratio })); } catch {}
      }, 45);
    }, { passive: true });
    document.addEventListener("click", (e) => {
      if (!e.shiftKey || e.button !== 0 || e.ctrlKey || e.metaKey || e.altKey) return;
      const a = e.target && e.target.closest ? e.target.closest("a[href]") : null;
      if (a && /^https?:\/\//i.test(a.href)) {
        e.preventDefault();
        e.stopPropagation();
        try { ch(JSON.stringify({ kind: "peek", url: a.href })); } catch {}
      }
    }, true);
    document.addEventListener("fullscreenchange", () => {
      try { ch(JSON.stringify({ kind: "fullscreen", active: Boolean(document.fullscreenElement) })); } catch {}
    }, true);
    let _audioTimer = null;
    const reportAudio = () => {
      if (_audioTimer) return;
      _audioTimer = setTimeout(() => {
        _audioTimer = null;
        try {
          let playing = false;
          let allMuted = true;
          let sawMedia = false;
          const els = document.querySelectorAll("audio,video");
          for (const el of els) {
            sawMedia = true;
            if (!el.paused && !el.ended) {
              playing = true;
              if (!el.muted && el.volume > 0) allMuted = false;
            }
          }
          ch(JSON.stringify({ kind: "audio", playing, muted: sawMedia && playing && allMuted }));
        } catch {}
      }, 150);
    };
    for (const ev of ["play", "pause", "ended", "volumechange"]) {
      document.addEventListener(ev, reportAudio, true);
    }
    window.__velaErrCount = 0;
    window.__velaBrokenSent = false;
    const onRuntimeErr = () => {
      window.__velaErrCount++;
      if (window.__velaErrCount >= 3 && !window.__velaBrokenSent) {
        window.__velaBrokenSent = true;
        try { ch(JSON.stringify({ kind: "page_broken", origin: location.href, errors: window.__velaErrCount })); } catch {}
      }
    };
    window.addEventListener("error", onRuntimeErr);
    window.addEventListener("unhandledrejection", onRuntimeErr);
    window.__velaLinkToRight = false;
    window.__velaSetLinkToRight = (on) => { window.__velaLinkToRight = Boolean(on); };
    document.addEventListener("click", (e) => {
      if (!window.__velaLinkToRight || e.button !== 0 || e.shiftKey || e.ctrlKey || e.metaKey || e.altKey) return;
      const a = e.target && e.target.closest ? e.target.closest("a[href]") : null;
      if (a && /^https?:\/\//i.test(a.href)) {
        e.preventDefault();
        e.stopPropagation();
        try { ch(JSON.stringify({ kind: "link_to_right", url: a.href })); } catch {}
      }
    }, true);
    window.__velaFindResult = (current, total) => {
      try { ch(JSON.stringify({ kind: "find_count", current, total })); } catch {}
    };
    window.__velaReportParity = (metrics) => {
      try { ch(JSON.stringify(Object.assign({ kind: "parity" }, metrics))); } catch {}
    };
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
    const scanLogin = () => {
      if (document.querySelector('input[type="password"]')) {
        try { ch(JSON.stringify({ kind: "login_form", origin: location.href })); } catch {}
      }
    };
    setTimeout(scanLogin, 600);
    document.addEventListener("submit", (e) => {
      const f = e.target;
      if (!f || !f.querySelector) return;
      const pw = f.querySelector('input[type="password"]');
      if (!pw || !pw.value) return;
      const u = f.querySelector('input[type="email"],input[name*="user" i],input[name*="mail" i],input[type="text"]');
      try { ch(JSON.stringify({ kind: "login_submit", origin: location.href, username: (u && u.value) || "", password: pw.value })); } catch {}
    }, true);
    window.addEventListener("keydown", (e) => {
      const k = (e.key || "").toLowerCase();
      const code = e.code || "";
      let cmd = null;
      if (e.key === "Escape" && !e.ctrlKey && !e.altKey && !e.shiftKey && window.__velaManualFullscreen) {
        cmd = "exit_fullscreen";
      } else if (e.key === "F5" && !e.altKey) cmd = "reload";
      else if (e.key === "F11" && !e.altKey) cmd = "toggle_fullscreen";
      else if (e.key === "F12" && !e.altKey) cmd = "devtools";
      else if (e.altKey && !e.ctrlKey && !e.metaKey) {
        if (e.key === "ArrowLeft") cmd = "nav_back";
        else if (e.key === "ArrowRight") cmd = "nav_forward";
        else if (k === "d") cmd = "focus_url";
        else if (k === "n") cmd = "open_mini";
      } else if ((e.ctrlKey || e.metaKey) && e.altKey) {
        if (k === "=" || k === "+" || code === "Equal" || code === "NumpadAdd") cmd = "ui_zoom_in";
        else if (k === "-" || k === "_" || code === "Minus" || code === "NumpadSubtract") cmd = "ui_zoom_out";
        else if (k === "0" || code === "Digit0" || code === "Numpad0") cmd = "ui_zoom_reset";
      } else if ((e.ctrlKey || e.metaKey) && !e.altKey) {
        if (!e.shiftKey && k === "l") cmd = "focus_url";
        else if (!e.shiftKey && k === "n") cmd = "new_window";
        else if (!e.shiftKey && k === "t") cmd = "new_tab";
        else if (e.shiftKey && k === "t") cmd = "reopen_closed";
        else if (!e.shiftKey && k === "w") cmd = "close_tab";
        else if (!e.shiftKey && k === "k") cmd = "command_bar";
        else if (!e.shiftKey && k === "f") cmd = "open_find";
        else if (e.shiftKey && k === "f") cmd = "focus_mode";
        else if (!e.shiftKey && k === "d") cmd = "toggle_bookmark";
        else if (!e.shiftKey && k === "b") cmd = "toggle_sidebar";
        else if (!e.shiftKey && k === "p") cmd = "print_page";
        else if (!e.shiftKey && k === "r") cmd = "reload";
        else if (e.shiftKey && k === "r") cmd = "reader_mode";
        else if (e.shiftKey && k === "s") cmd = "capture_page";
        else if (e.shiftKey && k === "e") cmd = "switch_engine";
        else if (e.shiftKey && k === "i") cmd = "devtools";
        else if (e.shiftKey && k === "n") cmd = "toggle_notes";
        else if (e.shiftKey && k === "p") cmd = "toggle_private_space";
        else if (e.shiftKey && k === "c") cmd = "copy_url";
        else if (e.shiftKey && e.key === "\\") cmd = "all_tabs";
        else if (!e.shiftKey && /^[1-9]$/.test(k)) cmd = "tab_" + k;
        else if (k === "=" || k === "+" || code === "Equal" || code === "NumpadAdd") cmd = "zoom_in";
        else if (k === "-" || code === "Minus" || code === "NumpadSubtract") cmd = "zoom_out";
        else if (!e.shiftKey && (k === "0" || code === "Digit0" || code === "Numpad0")) cmd = "zoom_reset";
      }
      if (cmd) {
        e.preventDefault();
        e.stopPropagation();
        try { ch(JSON.stringify({ kind: "shortcut", cmd })); } catch {}
      }
    }, true);
  } catch {}
}"#;
                    let _ = client.add_preload_script(preload_fn, Some("vela-fx")).await;
                    Ok::<(), String>(())
                };
                tokio::pin!(session_fut);
                let session_deadline = tokio::time::sleep(remaining);
                tokio::pin!(session_deadline);

                loop {
                    tokio::select! {
                        r = &mut session_fut => break r,
                        _ = &mut session_deadline => break Err("BiDi session.new timed out".to_string()),
                        _ = tick.tick() => {
                            if let Some((parent_raw, rect, visible, mode)) = dock_ctx_opt {
                                let roots = collect_roots();
                                if dock.hwnd().is_none() {
                                    let _ = dock.try_find_and_attach(&roots, parent_raw, rect, mode, visible);
                                } else {
                                    dock.sync_bounds(parent_raw, rect, visible);
                                }
                            }
                        }
                    }
                }
            };
            session_res.map(|()| (client, evt_rx)).map_err(|e| {
                format!("Timed out connecting to Firefox BiDi at {ws_url}: {e}")
            })
        });

        match connect_res {
            Ok((client, mut evt_rx)) => {
                if let Some(cb) = self.on_channel_msg.clone() {
                    self.rt.spawn(async move {
                        while let Some(ev) = evt_rx.recv().await {
                            match ev {
                                BiDiEvent::ScriptMessage { channel, data, context } => {
                                    let wrapped = if let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&data)
                                        && let Some(obj) = v.as_object_mut()
                                    {
                                        obj.entry("context").or_insert_with(|| serde_json::Value::String(context));
                                        v.to_string()
                                    } else {
                                        data
                                    };
                                    cb(channel, wrapped);
                                }
                                BiDiEvent::DomContentLoaded { context, url } => {
                                    let msg = serde_json::json!({
                                        "kind": "dom_loaded",
                                        "context": context,
                                        "url": url,
                                    });
                                    cb("vela-fx".to_string(), msg.to_string());
                                }
                                _ => {}
                            }
                        }
                    });
                }
                self.bidi = Some(Arc::new(client));
                self.idle_since_ms = None;
                self.last_error = None;
                self.just_launched = true;
                // Change #3: confirm healthy managed update and delete engines/firefox-prev immediately.
                let _ = vela_core::gecko_setup::mark_health_check_passed(&self.data_dir);
                Ok(())
            }
            Err(e) => {
                self.last_error = Some(e.clone());
                self.shutdown();
                Err(e)
            }
        }
    }

    pub fn open_or_navigate(
        &mut self,
        tab_id: &str,
        url: &str,
        space_id: &str,
        dock_ctx: Option<(isize, ViewportRect, bool, DockMode)>,
    ) -> Result<String, String> {
        self.ensure_started(dock_ctx)?;
        self.clear_idle();
        let bidi = Arc::clone(self.bidi.as_ref().ok_or("Firefox BiDi not connected")?);
        let existing = self.tab_contexts.get(tab_id).cloned();
        let target_url = if url.is_empty() { "about:blank" } else { url };

        // Per-Space isolated containers via BiDi userContext (Personal uses default context).
        let use_container = !space_id.is_empty() && space_id != "space-personal";
        let cached_uc = self.space_user_contexts.get(space_id).cloned();

        let (ctx_id, created_uc) = self.rt.block_on(async {
            let mut new_uc: Option<String> = None;
            let ctx = if let Some(c) = existing {
                c
            } else if use_container {
                let uc = if let Some(u) = cached_uc {
                    u
                } else {
                    match bidi.create_user_context().await {
                        Ok(u) => {
                            new_uc = Some(u.clone());
                            u
                        }
                        Err(_) => String::new(),
                    }
                };
                if !uc.is_empty() {
                    bidi.create_context_in(Some(&uc)).await.map_err(|e| e.to_string())?
                } else {
                    bidi.create_context().await.map_err(|e| e.to_string())?
                }
            } else if self.tab_contexts.is_empty() {
                // Reuse the initial window tab so Firefox stays lean (1 window, 1 context)
                if let Ok(tree) = bidi.get_tree().await
                    && let Some((first, _)) = tree.into_iter().next()
                {
                    first
                } else {
                    bidi.create_context().await.map_err(|e| e.to_string())?
                }
            } else {
                bidi.create_context().await.map_err(|e| e.to_string())?
            };
            let _ = bidi.activate_context(&ctx).await;
            let _ = bidi.navigate(&ctx, target_url, "interactive").await;
            Ok::<(String, Option<String>), String>((ctx, new_uc))
        })?;

        if let Some(uc) = created_uc {
            self.space_user_contexts.insert(space_id.to_string(), uc);
        }
        self.tab_contexts.insert(tab_id.to_string(), ctx_id.clone());
        Ok(ctx_id)
    }

    pub fn tab_id_for_context(&self, context: &str) -> Option<String> {
        self.tab_contexts
            .iter()
            .find(|(_, ctx)| ctx.as_str() == context)
            .map(|(tid, _)| tid.clone())
    }

    pub fn eval_tab_script(&self, tab_id: &str, js: &str) -> Result<(), String> {
        let Some(bidi) = self.bidi.clone() else {
            return Err("Firefox BiDi not connected".to_string());
        };
        let Some(ctx) = self.tab_contexts.get(tab_id).cloned() else {
            return Err("Firefox tab context not found".to_string());
        };
        self.rt
            .block_on(bidi.eval_script(&ctx, js))
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    pub fn capture_screenshot(&self, tab_id: &str, dest_path: PathBuf) -> Result<PathBuf, String> {
        let Some(bidi) = self.bidi.clone() else {
            return Err("Firefox BiDi not connected".to_string());
        };
        let Some(ctx) = self.tab_contexts.get(tab_id).cloned() else {
            return Err("Firefox tab context not found".to_string());
        };
        let bytes = self
            .rt
            .block_on(bidi.capture_screenshot(&ctx))
            .map_err(|e| e.to_string())?;
        if let Some(parent) = dest_path.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(&dest_path, &bytes)
            .map_err(|e| format!("Failed writing Firefox capture PNG: {e}"))?;
        Ok(dest_path)
    }

    pub fn remove_space_container(&mut self, space_id: &str) {
        if let Some(uc) = self.space_user_contexts.remove(space_id)
            && let Some(bidi) = self.bidi.clone()
        {
            let _ = self.rt.block_on(bidi.remove_user_context(&uc));
        }
    }

    pub fn activate_tab(&mut self, tab_id: &str) {
        if let (Some(bidi), Some(ctx)) = (self.bidi.clone(), self.tab_contexts.get(tab_id).cloned()) {
            let _ = self.rt.block_on(bidi.activate_context(&ctx));
            self.clear_idle();
        }
    }

    pub fn reload(&self, tab_id: &str) {
        if let (Some(bidi), Some(ctx)) = (self.bidi.clone(), self.tab_contexts.get(tab_id).cloned()) {
            let _ = self.rt.block_on(bidi.reload(&ctx));
        }
    }

    pub fn go_back(&self, tab_id: &str) {
        if let (Some(bidi), Some(ctx)) = (self.bidi.clone(), self.tab_contexts.get(tab_id).cloned()) {
            let _ = self.rt.block_on(bidi.traverse_history(&ctx, -1));
        }
    }

    pub fn go_forward(&self, tab_id: &str) {
        if let (Some(bidi), Some(ctx)) = (self.bidi.clone(), self.tab_contexts.get(tab_id).cloned()) {
            let _ = self.rt.block_on(bidi.traverse_history(&ctx, 1));
        }
    }

    pub fn page_info(&self, tab_id: &str) -> Option<(String, String, f64)> {
        let bidi = self.bidi.clone()?;
        let ctx = self.tab_contexts.get(tab_id)?.clone();
        self.rt.block_on(bidi.eval_page_info(&ctx)).ok()
    }

    pub fn close_tab(&mut self, tab_id: &str) {
        if let Some(ctx) = self.tab_contexts.remove(tab_id)
            && let Some(bidi) = self.bidi.clone()
        {
            // Avoid closing the last context prematurely (which would terminate Firefox abruptly)
            if !self.tab_contexts.is_empty() {
                let _ = self.rt.block_on(bidi.close_context(&ctx));
            } else {
                let _ = self.rt.block_on(bidi.navigate(&ctx, "about:blank", "none"));
                self.mark_idle_now(chrono::Utc::now().timestamp_millis());
            }
        }
    }

    pub fn has_awake_tabs(&self) -> bool {
        !self.tab_contexts.is_empty()
    }

    pub fn has_tab(&self, tab_id: &str) -> bool {
        self.tab_contexts.contains_key(tab_id)
    }

    pub fn export_cookies(&self, domain_filter: Option<&str>) -> Vec<PortableCookie> {
        let Some(bidi) = self.bidi.clone() else {
            return Vec::new();
        };
        self.rt
            .block_on(bidi.get_cookies(domain_filter))
            .unwrap_or_default()
    }

    pub fn import_cookies(&self, cookies: &[PortableCookie]) {
        let Some(bidi) = self.bidi.clone() else {
            return;
        };
        self.rt.block_on(async {
            for c in cookies.iter().take(200) {
                let _ = bidi.set_cookie(c).await;
            }
        });
    }

    pub fn install_xpi_live(&self, xpi_path: &str) -> Result<String, String> {
        let Some(bidi) = self.bidi.clone() else {
            return Ok("staged".to_string());
        };
        self.rt
            .block_on(bidi.install_web_extension(xpi_path))
            .map_err(|e| e.to_string())
    }

    pub fn sync_dock(
        &mut self,
        parent_hwnd_raw: isize,
        rect: ViewportRect,
        visible: bool,
        mode: DockMode,
    ) -> bool {
        self.last_dock_ctx = Some((parent_hwnd_raw, rect, visible, mode));
        if !self.is_running() {
            return false;
        }
        // Always attempt capture and reparenting even when hidden so an overlay can never leave
        // an unattached Firefox window floating on the desktop.
        let roots = self.root_pids();
        if self.dock.hwnd().is_none() {
            return self
                .dock
                .try_find_and_attach(&roots, parent_hwnd_raw, rect, mode, visible);
        }
        self.dock.sync_bounds(parent_hwnd_raw, rect, visible);
        true
    }

    #[allow(dead_code)]
    pub fn hide_dock(&self) {
        self.dock.set_visible(false);
    }

    /// Cleanly closes Gecko and releases all Gecko RAM back to 0 MB.
    pub fn shutdown(&mut self) {
        if let Some(bidi) = self.bidi.take() {
            let rt = Arc::clone(&self.rt);
            rt.block_on(async {
                let _ = tokio::time::timeout(Duration::from_secs(2), bidi.close_browser()).await;
            });
        }
        let mut roots: Vec<u32> = self.guard.as_ref().map(|g| g.pids()).unwrap_or_default();
        if let Some(p) = self.root_pid
            && !roots.contains(&p)
        {
            roots.push(p);
        }
        let pids = vela_core::ProcessMemoryInspector::collect_descendants(&roots);
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        // Ensure no stray child processes survive (including any handed off inside the Job Object).
        for attempt in 0..10 {
            let mut to_kill = pids.clone();
            if let Some(ref g) = self.guard {
                for jp in g.pids() {
                    if !to_kill.contains(&jp) {
                        to_kill.push(jp);
                    }
                }
            }
            for &pid in &to_kill {
                #[cfg(target_os = "windows")]
                unsafe {
                    use windows::Win32::Foundation::CloseHandle;
                    use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
                    if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                        let _ = TerminateProcess(h, 0);
                        let _ = CloseHandle(h);
                    }
                }
                #[cfg(unix)]
                unsafe {
                    let _ = libc::kill(pid as i32, libc::SIGKILL);
                }
            }
            let remaining = self.guard.as_ref().map(|g| g.pids()).unwrap_or_default();
            if remaining.is_empty() || attempt == 9 {
                break;
            }
            std::thread::sleep(Duration::from_millis(120));
        }
        self.root_pid = None;
        self.port = None;
        self.tab_contexts.clear();
        self.space_user_contexts.clear();
        self.dock.reset();
        self.last_dock_ctx = None;
        self.idle_since_ms = None;
    }

    #[allow(dead_code)]
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }
}

impl Drop for FirefoxCoreHost {
    fn drop(&mut self) {
        self.shutdown();
    }
}

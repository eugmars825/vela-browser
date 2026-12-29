const listeners = new Map();

export function post(action, payload = {}) {
  const msg = JSON.stringify({ action, ...payload });
  if (window.ipc && typeof window.ipc.postMessage === "function") {
    window.ipc.postMessage(msg);
  } else if (window.__velaMockPost) {
    window.__velaMockPost({ action, ...payload });
  }
}

export function on(event, cb) {
  if (!listeners.has(event)) listeners.set(event, []);
  listeners.get(event).push(cb);
}

function wcagLuminance(rgb) {
  const lin = (c) => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
  };
  return 0.2126 * lin(rgb[0]) + 0.7152 * lin(rgb[1]) + 0.0722 * lin(rgb[2]);
}

function hexToRgb(hex) {
  const clean = String(hex || "").trim().replace("#", "");
  if (clean.length !== 6) return [16, 16, 16];
  return [
    parseInt(clean.slice(0, 2), 16),
    parseInt(clean.slice(2, 4), 16),
    parseInt(clean.slice(4, 6), 16),
  ];
}

function hexLuminance(hex) {
  return wcagLuminance(hexToRgb(hex));
}

function bestContrastText(hex) {
  const bgL = wcagLuminance(hexToRgb(hex));
  const boneL = wcagLuminance([246, 241, 231]);
  const inkL = wcagLuminance([10, 10, 10]);
  const boneRatio = (Math.max(bgL, boneL) + 0.05) / (Math.min(bgL, boneL) + 0.05);
  const inkRatio = (Math.max(bgL, inkL) + 0.05) / (Math.min(bgL, inkL) + 0.05);
  return boneRatio >= inkRatio ? "rgb(246, 241, 231)" : "rgb(10, 10, 10)";
}

const VALID_MATERIALS = new Set(["mica", "mica-alt", "acrylic", "solid"]);
let motionArmed = false;
let lastAppliedThemeKey = null;
let themeSwitchTimer = 0;

function armMotionReady() {
  if (motionArmed) return;
  motionArmed = true;
  requestAnimationFrame(() => {
    requestAnimationFrame(() => {
      document.documentElement.setAttribute("data-motion-ready", "true");
    });
  });
}

function spawnClickWave(x, y, size = 28) {
  if (typeof document === "undefined" || !document.body) return;
  if (window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  const wave = document.createElement("span");
  wave.className = "vela-click-wave";
  const d = Math.max(22, Math.min(44, Math.round(size)));
  wave.style.left = `${Math.round(x - d / 2)}px`;
  wave.style.top = `${Math.round(y - d / 2)}px`;
  wave.style.width = `${d}px`;
  wave.style.height = `${d}px`;
  document.body.appendChild(wave);
  let removed = false;
  const cleanup = () => {
    if (removed) return;
    removed = true;
    wave.remove();
  };
  wave.addEventListener("animationend", cleanup, { once: true });
  setTimeout(cleanup, 340);
}

if (typeof document !== "undefined" && !window.__velaWaveWired) {
  window.__velaWaveWired = true;
  document.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    const hit = e.target && e.target.closest ? e.target.closest("button, a[href], .tab-row, .profile-card, .all-tab-card, .home-dial-tile, .settings-cat-btn, [role='switch'], [role='option'], [role='tab']") : null;
    if (!hit || hit.disabled || hit.getAttribute("aria-disabled") === "true") return;
    const rect = hit.getBoundingClientRect();
    spawnClickWave(e.clientX, e.clientY, Math.min(rect.width, rect.height, 40) * 0.85);
  }, { passive: true });
  document.addEventListener("click", (e) => {
    if (e.detail !== 0) return;
    const hit = e.target && e.target.closest ? e.target.closest("button, a[href], [role='switch'], [role='tab']") : null;
    if (!hit || hit.disabled || hit.getAttribute("aria-disabled") === "true") return;
    const rect = hit.getBoundingClientRect();
    if (rect.width === 0 && rect.height === 0) return;
    spawnClickWave(rect.left + rect.width / 2, rect.top + rect.height / 2, Math.min(rect.width, rect.height, 40) * 0.85);
  }, { passive: true });
}

export function applyOs(osName) {
  if (!osName) return;
  const norm = String(osName).toLowerCase();
  const val = norm.includes("mac") ? "macos" : norm.includes("win") ? "windows" : norm.includes("linux") ? "linux" : norm;
  document.documentElement.setAttribute("data-os", val);
}

export function applyUiZoom(settings) {
  const raw = Number(settings?.ui_zoom_pct || 100);
  const pct = Number.isFinite(raw) ? Math.max(75, Math.min(150, Math.round(raw))) : 100;
  const root = document.documentElement;
  root.setAttribute("data-ui-zoom", String(pct));
  root.style.setProperty("--ui-zoom-scale", String(pct / 100));
}

export function applyTheme(settings, customTheme, supportsNativeGlass) {
  const raw = (settings && settings.theme) || "dust-slant";
  const mapped = raw === "dark" ? "glass-dark" : raw === "light" ? "glass-light" : raw;
  const rawMat = (settings && settings.window_material) || "mica";
  const material = VALID_MATERIALS.has(rawMat) ? rawMat : "mica";
  const root = document.documentElement;
  const nativeGlass = typeof supportsNativeGlass === "boolean"
    ? supportsNativeGlass
    : root.getAttribute("data-native-glass") === "true";

  const nextKey = `${mapped}|${material}|${nativeGlass ? "1" : "0"}|${customTheme ? customTheme.id || "custom" : ""}`;
  if (lastAppliedThemeKey !== null && lastAppliedThemeKey !== nextKey && root.dataset.motionReady === "true") {
    root.setAttribute("data-theme-switching", "true");
    clearTimeout(themeSwitchTimer);
    themeSwitchTimer = setTimeout(() => {
      root.removeAttribute("data-theme-switching");
    }, 500);
  }
  lastAppliedThemeKey = nextKey;

  root.setAttribute("data-material", material);
  root.setAttribute("data-native-glass", nativeGlass ? "true" : "false");

  if (mapped.startsWith("custom:") && customTheme) {
    const isDark = hexLuminance(customTheme.canvas) < 0.179;
    root.setAttribute("data-theme", "custom");
    root.style.colorScheme = isDark ? "dark" : "light";
    root.style.setProperty("--surface-base", customTheme.canvas);
    root.style.setProperty("--surface-sidebar", customTheme.canvas);
    root.style.setProperty("--surface-elevated", customTheme.panel);
    root.style.setProperty("--surface-card", customTheme.panel);
    root.style.setProperty("--surface-recessed", isDark ? "rgba(255,255,255,0.06)" : "rgba(0,0,0,0.05)");
    root.style.setProperty("--surface-hover", isDark ? "rgba(255,255,255,0.09)" : "rgba(0,0,0,0.06)");
    root.style.setProperty("--surface-active", isDark ? "rgba(255,255,255,0.14)" : "rgba(0,0,0,0.11)");
    root.style.setProperty("--border-subtle", isDark ? "rgba(255,255,255,0.11)" : "rgba(0,0,0,0.10)");
    root.style.setProperty("--border-strong", isDark ? "rgba(255,255,255,0.22)" : "rgba(0,0,0,0.19)");
    root.style.setProperty("--card-border", isDark ? "rgba(255,255,255,0.09)" : "rgba(0,0,0,0.09)");
    root.style.setProperty("--track-bg", isDark ? "rgba(255,255,255,0.16)" : "rgba(0,0,0,0.14)");
    root.style.setProperty("--track-empty", isDark ? "rgba(255,255,255,0.12)" : "rgba(0,0,0,0.10)");
    root.style.setProperty("--poster-bg", customTheme.poster);
    root.style.setProperty("--action-primary", customTheme.primary);
    root.style.setProperty("--action-primary-hover", customTheme.primary);
    root.style.setProperty("--accent-peak", customTheme.accent);
    root.style.setProperty("--poster-silhouette", customTheme.accent);
    root.style.setProperty("--text-primary", customTheme.text);
    root.style.setProperty("--text-secondary", customTheme.secondary);
    root.style.setProperty("--text-muted", customTheme.secondary);
    root.style.setProperty("--engine-chrome", customTheme.primary);
    root.style.setProperty("--engine-firefox", customTheme.accent);
    root.style.setProperty("--action-bone", customTheme.text);
    root.style.setProperty("--action-bone-text", bestContrastText(customTheme.text));
    root.style.setProperty("--action-primary-text", bestContrastText(customTheme.primary));
    root.style.setProperty("--focus-ring", customTheme.primary);
  } else {
    root.removeAttribute("style");
    root.setAttribute("data-theme", mapped);
  }

  applyUiZoom(settings);
  armMotionReady();
}

window.__velaCustomShortcuts = {};

window.__velaReceive = function (envelope) {
  if (!envelope || !envelope.event) return;
  if (envelope.event === "state" && envelope.data && envelope.data.settings && envelope.data.settings.shortcuts) {
    window.__velaCustomShortcuts = envelope.data.settings.shortcuts;
  }
  const arr = listeners.get(envelope.event) || [];
  for (const fn of arr) {
    try {
      fn(envelope.data);
    } catch (e) {
      console.error("velaReceive handler error", e);
    }
  }
};

function matchesCustomCombo(e, combo) {
  if (!combo || typeof combo !== "string") return false;
  const parts = combo.toLowerCase().split("+").map((p) => p.trim()).filter(Boolean);
  if (!parts.length) return false;
  let needMod = false, needAlt = false, needShift = false, key = "";
  for (const p of parts) {
    if (p === "ctrl" || p === "cmd" || p === "meta" || p === "⌘" || p === "mod") needMod = true;
    else if (p === "alt" || p === "opt" || p === "option" || p === "⌥") needAlt = true;
    else if (p === "shift" || p === "⇧") needShift = true;
    else key = p;
  }
  if (!key) return false;
  const hasMod = e.ctrlKey || e.metaKey;
  if (hasMod !== needMod || e.altKey !== needAlt || e.shiftKey !== needShift) return false;
  return e.key.toLowerCase() === key;
}

window.addEventListener("keydown", (e) => {
  const k = e.key.toLowerCase();
  const code = e.code || "";
  const tag = (document.activeElement && document.activeElement.tagName) || "";
  const typing = tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT";

  if (!typing && window.__velaCustomShortcuts) {
    for (const [act, combo] of Object.entries(window.__velaCustomShortcuts)) {
      if (combo && matchesCustomCombo(e, combo)) {
        e.preventDefault();
        if (act === "focus_url") post("focus_url_bar");
        else if (act === "command_bar") post("open_command_bar");
        else if (act === "new_tab") post("new_tab_focus");
        else if (act === "reopen_closed") post("reopen_closed_tab");
        else if (act === "close_tab") post("close_active_tab");
        else if (act === "all_tabs") post("open_overlay", { view: "tabs" });
        else if (act === "copy_url") post("copy_active_url");
        else if (act === "toggle_bookmark") post("toggle_bookmark");
        else if (act === "toggle_private_space") post("toggle_private_space");
        else if (act === "toggle_pin_tab") post("toggle_pin_tab");
        else if (act === "rename_active_tab") post("rename_active_tab");
        else if (act === "sleep_active_tab") post("sleep_active_tab");
        else if (act === "focus_mode") post("toggle_focus_mode");
        else if (act === "reader_mode") post("toggle_reader_mode");
        else if (act === "open_shortcuts") post("open_overlay", { view: "settings", filter: "shortcuts" });
        else if (act === "open_whats_new") post("open_overlay", { view: "whatsnew" });
        else if (act === "reload") post("nav_reload");
        else if (act === "hard_reload") post("nav_hard_reload");
        else if (act === "open_console" || act === "inspect_element") post("open_devtools");
        else post(act);
        return;
      }
    }
  }

  if (e.key === "F5") {
    e.preventDefault();
    post(e.ctrlKey || e.metaKey ? "nav_hard_reload" : "nav_reload");
    return;
  }
  if (e.altKey && !e.ctrlKey && !e.metaKey) {
    if (k === "d") {
      e.preventDefault();
      post("focus_url_bar");
    } else if (e.key === "ArrowLeft" && !typing) {
      e.preventDefault();
      post("nav_back");
    } else if (e.key === "ArrowRight" && !typing) {
      e.preventDefault();
      post("nav_forward");
    } else if (k === "n") {
      e.preventDefault();
      post("open_mini_window");
    }
    return;
  }

  if (!(e.ctrlKey || e.metaKey)) return;
  if (e.altKey) {
    if (k === "=" || k === "+" || code === "Equal" || code === "NumpadAdd") {
      e.preventDefault();
      post("set_ui_zoom", { delta: 1 });
    } else if (k === "-" || k === "_" || code === "Minus" || code === "NumpadSubtract") {
      e.preventDefault();
      post("set_ui_zoom", { delta: -1 });
    } else if (k === "0" || code === "Digit0" || code === "Numpad0") {
      e.preventDefault();
      post("set_ui_zoom", { reset: true });
    } else if (k === "j") {
      e.preventDefault();
      post("open_devtools");
    } else if (k === "r") {
      e.preventDefault();
      post("nav_hard_reload");
    }
    return;
  }
  if (k === "=" || k === "+" || code === "Equal" || code === "NumpadAdd") {
    e.preventDefault();
    post("smart_zoom", { delta: 1 });
  } else if (k === "-" || code === "Minus" || code === "NumpadSubtract") {
    e.preventDefault();
    post("smart_zoom", { delta: -1 });
  } else if ((k === "0" || code === "Digit0" || code === "Numpad0") && !e.shiftKey) {
    e.preventDefault();
    post("smart_zoom", { delta: 0 });
  } else if (k === "l" && !e.shiftKey) {
    e.preventDefault();
    post("focus_url_bar");
  } else if (k === "t" && !e.shiftKey) {
    e.preventDefault();
    post("new_tab_focus");
  } else if (k === "t" && e.shiftKey) {
    e.preventDefault();
    post("reopen_closed_tab");
  } else if (k === "k" && !e.shiftKey) {
    e.preventDefault();
    post("open_command_bar");
  } else if (k === "w" && !e.shiftKey) {
    e.preventDefault();
    post("close_active_tab");
  } else if (k === "r" && !e.shiftKey) {
    e.preventDefault();
    post("nav_reload");
  } else if (k === "r" && e.shiftKey) {
    e.preventDefault();
    post("toggle_reader_mode");
  } else if (k === "f" && !e.shiftKey) {
    e.preventDefault();
    post("open_find");
  } else if (k === "f" && e.shiftKey) {
    e.preventDefault();
    post("toggle_focus_mode");
  } else if (k === "d" && !e.shiftKey) {
    e.preventDefault();
    post("toggle_bookmark");
  } else if (k === "p" && e.shiftKey) {
    e.preventDefault();
    post("toggle_private_space");
  } else if ((e.code === "Backslash" || e.key === "\\" || e.key === "|") && e.shiftKey) {
    e.preventDefault();
    post("open_overlay", { view: "tabs" });
  } else if (k === "b" && !e.shiftKey && !typing) {
    e.preventDefault();
    post("toggle_sidebar");
  } else if (k === "o" && !e.shiftKey) {
    e.preventDefault();
    post("open_file");
  } else if (k === "s" && !e.shiftKey) {
    e.preventDefault();
    post("save_page_as");
  } else if (k === "j" && e.shiftKey) {
    e.preventDefault();
    post("open_devtools");
  } else if (k === "e" && e.shiftKey) {
    e.preventDefault();
    post("switch_engine");
  } else if (k === "n" && e.shiftKey) {
    e.preventDefault();
    post("toggle_notes");
  } else if (k === "c" && e.shiftKey && !typing) {
    e.preventDefault();
    post("copy_active_url");
  } else if (k === "m" && e.shiftKey) {
    e.preventDefault();
    post("open_overlay", { view: "migrate" });
  }
});

import { icon } from "./icons.js";
import { applyOs, applyTheme, on, post } from "./ipc.js";

const root = document.getElementById("topbar");
let state = null;
let mounted = false;
let lastUrl = "";
let lastTitle = "";
let lastLoc = "";
let typedQuery = "";
let copyTimer = null;
let loadTimer = null;
let omniTimer = 0;
let blurCloseTimer = 0;

function activeTabUrl() {
  const tab = state?.tabs?.find((t) => t.id === state.active_tab_id);
  const u = tab?.url || "";
  return u === "about:blank" ? "" : u;
}

function setLoading(active) {
  const bar = document.getElementById("tb-loading-bar");
  if (!bar) return;
  bar.classList.toggle("loading", Boolean(active));
  clearTimeout(loadTimer);
  if (active) {
    loadTimer = setTimeout(() => bar.classList.remove("loading"), 2500);
  }
}

function isStoreUrl(u) {
  return (
    typeof u === "string" &&
    (u.includes("chromewebstore.google.com/detail/") ||
      u.includes("chrome.google.com/webstore/detail/") ||
      u.includes("addons.mozilla.org/"))
  );
}

function mount() {
  const loc = state?.settings?.url_bar_location || "topbar";
  if (mounted && loc === lastLoc) return;
  mounted = true;
  lastLoc = loc;
  const inTopbar = loc !== "sidebar";
  const isMac = String(state?.os_name || "").toLowerCase().includes("mac") || state?.mod_key === "⌘";
  const isWin = String(state?.os_name || "").toLowerCase().includes("win");
  const primaryLabel = isMac ? "WebKit" : (isWin ? "Chrome" : "WebKitGTK");
  const ffAvail = Boolean(state?.firefox_available);
  const mod = isMac ? "⌘" : "Ctrl";
  const alt = isMac ? "Option" : "Alt";
  root.innerHTML = `
    <div class="tb-main-row">
    ${inTopbar ? `
      <div class="tb-nav-group">
        <button class="icon-btn tb-mac-sb-toggle" id="tb-sidebar-toggle" type="button" title="Expand sidebar (${mod}+B)" aria-label="Expand sidebar">${icon("collapse")}</button>
        <button class="icon-btn" id="tb-back" type="button" title="Back (${alt}+Left)" aria-label="Back">${icon("back")}</button>
        <button class="icon-btn" id="tb-fwd" type="button" title="Forward (${alt}+Right)" aria-label="Forward">${icon("forward")}</button>
        <button class="icon-btn" id="tb-reload" type="button" title="Reload (${mod}+R)" aria-label="Reload">${icon("reload")}</button>
        <button class="icon-btn" id="tb-home" type="button" title="Home" aria-label="Open Home page">${icon("home")}</button>
      </div>
      <form class="tb-url-form" id="tb-url-form" role="search">
        <button class="tb-site-btn" id="tb-site-btn" type="button" title="Site Controls" aria-label="Open Site Controls">${icon("globe")}</button>
        <input id="tb-url" class="tb-url-input" type="text" placeholder="Search or enter website URL..." autocomplete="off" spellcheck="false" aria-label="Address bar" />
        <button class="tb-url-copy tb-bm-btn" id="tb-bm-btn" type="button" title="Bookmark page (${mod}+D)" aria-label="Bookmark page">${icon("bookmark")}</button>
        <button class="tb-chip tb-zoom-pill hidden" id="tb-zoom-pill" type="button" title="Reset page zoom to 100%" aria-label="Reset page zoom">100%</button>
        <button class="tb-url-copy" id="tb-copy" type="button" title="Copy URL (${mod}+Shift+C)" aria-label="Copy current URL">${icon("copy")}</button>
      </form>
    ` : `<button class="icon-btn tb-mac-sb-toggle" id="tb-sidebar-toggle" type="button" title="Expand sidebar (${mod}+B)" aria-label="Expand sidebar">${icon("collapse")}</button><div class="tb-drag-spacer"></div>`}
    <div class="tb-actions">
      ${!inTopbar ? `<button class="tb-chip tb-zoom-pill hidden" id="tb-zoom-pill" type="button" title="Reset page zoom to 100%" aria-label="Reset page zoom">100%</button>` : ""}
      <button class="tb-chip tb-zoom-pill hidden" id="tb-ui-zoom-pill" type="button" title="Reset interface zoom to 100%" aria-label="Reset interface zoom">UI 100%</button>
      <button class="tb-chip store-cta hidden" id="tb-install-ext" type="button" title="Install extension directly into Vela">${icon("extensions")}<span>Install</span></button>
      <div class="tb-ext-pins" id="tb-ext-pins" aria-label="Pinned extensions"></div>
      <button class="tb-chip icon-only" id="tb-downloads" type="button" title="Downloads" aria-label="Open Downloads">${icon("download")}<span class="tb-dl-badge hidden" id="tb-dl-badge">0</span></button>
      <button class="tb-chip icon-only" id="tb-compare" type="button" ${ffAvail ? "" : "disabled"} title="${ffAvail ? `Compare ${primaryLabel} and Firefox side-by-side` : "Install Firefox to compare engines side-by-side"}" aria-label="Compare ${primaryLabel} and Firefox">${icon("compare")}</button>
      <button class="tb-chip hidden" id="tb-parity" type="button" title="Inspect ${primaryLabel} vs Firefox DOM and error parity" aria-label="Check parity">Parity</button>
      <button class="tb-chip icon-only" id="tb-reader" type="button" title="Reader mode (${mod}+Shift+R)" aria-label="Toggle Reader mode">${icon("reader")}</button>
      <button class="tb-chip icon-only" id="tb-capture" type="button" title="Capture page PNG (${mod}+Shift+S)" aria-label="Capture page screenshot">${icon("camera")}</button>
      <button class="tb-chip icon-only" id="tb-peek" type="button" title="Peek preview (Shift+Click link)" aria-label="Open Peek preview">${icon("peek")}</button>
      <button class="tb-chip" id="tb-split" type="button" title="Split View" aria-label="Toggle Split View">${icon("split")}<span>Split</span></button>
      <button class="tb-chip hidden" id="tb-split-links" type="button" title="Open clicked links in right split pane" aria-label="Open clicked links in right pane">${icon("linkRight")}<span>Links</span></button>
      <button class="tb-chip icon-only hidden" id="tb-split-swap" type="button" title="Swap split panes" aria-label="Swap split panes">${icon("swap")}</button>
      <button class="tb-chip hidden" id="tb-split-sync" type="button" title="Sync scroll between split panes" aria-label="Toggle split scroll sync">Sync</button>
      <button class="tb-chip hidden" id="tb-split-ratio" type="button" title="Cycle split ratio (50/50, 65/35, 35/65)" aria-label="Cycle split ratio">50%</button>
      <button class="tb-chip icon-only" id="tb-focus" type="button" title="Focus Curtain (${mod}+Shift+F)" aria-label="Toggle Focus Curtain">${icon("focus")}</button>
      <button class="tb-chip" id="tb-notes" type="button" title="Encrypted Notes (${mod}+Shift+N)" aria-label="Toggle Notes">${icon("notes")}<span>Notes</span></button>
      <button class="tb-chip icon-only" id="tb-mini" type="button" title="Mini Window (${alt}+N)" aria-label="Open Mini Window">${icon("miniWindow")}</button>
      <span class="tb-sep tb-win-ctrl" aria-hidden="true"></span>
      <button class="win-btn tb-win-ctrl" id="win-min" type="button" title="Minimize" aria-label="Minimize window">${icon("winMin")}</button>
      <button class="win-btn tb-win-ctrl" id="win-max" type="button" title="Maximize or restore" aria-label="Maximize or restore window">${icon("winMax")}</button>
      <button class="win-btn close tb-win-ctrl" id="win-close" type="button" title="Close" aria-label="Close window">${icon("close")}</button>
    </div>
    <div class="tb-loading-bar" id="tb-loading-bar" aria-hidden="true"></div>
    </div>
    <form class="tb-find-bar hidden" id="tb-find-bar" role="search">
      <input id="tb-find-input" class="tb-find-input" type="text" placeholder="Find on page..." aria-label="Find on page" />
      <span class="tb-find-count" id="tb-find-count"></span>
      <button class="icon-btn" id="tb-find-prev" type="button" title="Previous match" aria-label="Previous match">${icon("back")}</button>
      <button class="icon-btn" id="tb-find-next" type="button" title="Next match" aria-label="Next match">${icon("forward")}</button>
      <button class="icon-btn" id="tb-find-close" type="button" title="Close Find (Esc)" aria-label="Close Find">${icon("close")}</button>
    </form>
  `;

  if (!root.dataset.dragWired) {
    root.dataset.dragWired = "1";
    root.addEventListener("mousedown", (e) => {
      if (e.button === 0 && !e.target.closest("input, button, form")) {
        post("window_drag");
      }
    });
    root.addEventListener("dblclick", (e) => {
      if (!e.target.closest("input, button, form")) {
        post("window_toggle_maximize");
      }
    });
  }

  const urlEl = document.getElementById("tb-url");
  if (urlEl) {
    let omniSelected = false;
    urlEl.addEventListener("focus", () => {
      clearTimeout(blurCloseTimer);
      omniSelected = false;
      setTimeout(() => urlEl.select(), 0);
    });
    urlEl.addEventListener("blur", () => {
      clearTimeout(omniTimer);
      clearTimeout(blurCloseTimer);
      omniSelected = false;
      updateSiteIcon(false);
      blurCloseTimer = setTimeout(() => post("omnibox_close"), 140);
    });
    urlEl.addEventListener("input", () => {
      clearTimeout(blurCloseTimer);
      omniSelected = false;
      clearTimeout(omniTimer);
      const q = urlEl.value.trim();
      typedQuery = q;
      updateSiteIcon(true);
      const r = document.getElementById("tb-url-form")?.getBoundingClientRect();
      const url_rect = r ? { left: Math.round(r.left), width: Math.round(r.width) } : undefined;
      omniTimer = setTimeout(() => {
        if (document.activeElement !== urlEl) return;
        post("omnibox_query", { source: "topbar", query: q, url_rect });
      }, 65);
    });
    urlEl.addEventListener("keydown", (e) => {
      if (e.key === "Escape") {
        e.preventDefault();
        clearTimeout(omniTimer);
        clearTimeout(blurCloseTimer);
        omniSelected = false;
        post("omnibox_close");
        urlEl.value = typedQuery || lastUrl;
        typedQuery = "";
        urlEl.blur();
      } else if (e.key === "ArrowDown") {
        e.preventDefault();
        omniSelected = true;
        post("omnibox_nav", { delta: 1 });
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        omniSelected = true;
        post("omnibox_nav", { delta: -1 });
      } else if (e.key === "Enter") {
        e.preventDefault();
        clearTimeout(omniTimer);
        clearTimeout(blurCloseTimer);
        if (omniSelected) {
          omniSelected = false;
          post("omnibox_nav", { accept: true });
          urlEl.blur();
          return;
        }
        const val = urlEl.value.trim();
        if (!val) return;
        post("omnibox_close");
        setLoading(true);
        post("navigate", { url: val });
        urlEl.blur();
      }
    });
    document.getElementById("tb-url-form").addEventListener("submit", (e) => {
      e.preventDefault();
      clearTimeout(omniTimer);
      clearTimeout(blurCloseTimer);
      const val = urlEl.value.trim();
      if (!val) return;
      post("omnibox_close");
      setLoading(true);
      post("navigate", { url: val });
      urlEl.blur();
    });
    document.getElementById("tb-site-btn").onclick = () => post("open_overlay", { view: "site" });
    document.getElementById("tb-bm-btn").onclick = () => post("toggle_bookmark");
    document.getElementById("tb-copy").onclick = () => {
      post("copy_active_url");
      const btn = document.getElementById("tb-copy");
      if (btn) {
        btn.classList.add("copied");
        btn.innerHTML = icon("check");
        btn.title = "Copied!";
        clearTimeout(copyTimer);
        copyTimer = setTimeout(() => {
          btn.classList.remove("copied");
          btn.innerHTML = icon("copy");
          const isMacNow = String(state?.os_name || "").toLowerCase().includes("mac") || state?.mod_key === "⌘";
          btn.title = `Copy URL (${isMacNow ? "⌘" : "Ctrl"}+Shift+C)`;
        }, 1400);
      }
    };
    document.getElementById("tb-back").onclick = () => post("nav_back");
    document.getElementById("tb-fwd").onclick = () => post("nav_forward");
    document.getElementById("tb-reload").onclick = () => { setLoading(true); post("nav_reload"); };
    document.getElementById("tb-home").onclick = () => post("open_overlay", { view: "home" });
  }

  document.getElementById("tb-install-ext").onclick = () => {
    const u = lastUrl;
    const store = u.includes("addons.mozilla.org") ? "firefox" : "chrome";
    post("open_overlay", { view: "extensions" });
    post("install_store_extension", { url_or_id: u, store });
  };
  const sbToggle = document.getElementById("tb-sidebar-toggle");
  if (sbToggle) sbToggle.onclick = () => post("toggle_sidebar");
  document.getElementById("tb-downloads").onclick = () => post("open_overlay", { view: "downloads" });
  document.getElementById("tb-compare").onclick = () => post("compare_cores");
  const parityBtn = document.getElementById("tb-parity");
  if (parityBtn) parityBtn.onclick = () => post("run_parity_check");
  document.getElementById("tb-reader").onclick = () => post("toggle_reader_mode");
  const capBtn = document.getElementById("tb-capture");
  if (capBtn) capBtn.onclick = () => post("capture_page");
  const zoomBtn = document.getElementById("tb-zoom-pill");
  if (zoomBtn) {
    zoomBtn.onclick = () => {
      const host = lastUrl;
      if (host) post("update_site_prefs", { host, zoom_pct: 100 });
    };
  }
  const uiZoomBtn = document.getElementById("tb-ui-zoom-pill");
  if (uiZoomBtn) {
    uiZoomBtn.onclick = () => post("set_ui_zoom", { reset: true });
  }
  document.getElementById("tb-peek").onclick = () => {
    const tab = state?.tabs?.find((t) => t.id === state.active_tab_id);
    const eng = tab?.engine || state?.settings?.default_engine || "chrome";
    post("open_peek", { url: tab?.url || "https://developer.mozilla.org/", engine: eng });
  };
  document.getElementById("tb-split").onclick = () => post("toggle_split");
  const linksBtn = document.getElementById("tb-split-links");
  if (linksBtn) linksBtn.onclick = () => post("toggle_link_to_right");
  const swapBtn = document.getElementById("tb-split-swap");
  if (swapBtn) swapBtn.onclick = () => post("swap_split");
  document.getElementById("tb-split-sync").onclick = () => post("toggle_sync_scroll");
  document.getElementById("tb-split-ratio").onclick = () => {
    const cur = Number(state?.split?.split_ratio || 0.5);
    const next = cur < 0.55 ? 0.65 : cur > 0.6 ? 0.35 : 0.5;
    post("resize_split", { ratio: next });
  };
  const focusBtn = document.getElementById("tb-focus");
  if (focusBtn) focusBtn.onclick = () => post("toggle_focus_mode");
  document.getElementById("tb-notes").onclick = () => post("toggle_notes");
  document.getElementById("tb-mini").onclick = () => {
    const tab = state?.tabs?.find((t) => t.id === state.active_tab_id);
    const eng = tab?.engine || state?.settings?.default_engine || "chrome";
    post("open_mini_window", { url: tab?.url || "https://developer.mozilla.org/", engine: eng });
  };
  document.getElementById("win-min").onclick = () => post("window_minimize");
  document.getElementById("win-max").onclick = () => post("window_toggle_maximize");
  document.getElementById("win-close").onclick = () => post("window_close");

  const findBar = document.getElementById("tb-find-bar");
  const findInput = document.getElementById("tb-find-input");
  const findCount = document.getElementById("tb-find-count");
  let findTimer = 0;
  findBar.addEventListener("submit", (e) => {
    e.preventDefault();
    if (findInput.value.trim()) post("find_in_page", { query: findInput.value, backwards: false });
  });
  findInput.addEventListener("input", () => {
    clearTimeout(findTimer);
    const q = findInput.value;
    if (!q.trim()) { if (findCount) findCount.textContent = ""; return; }
    findTimer = setTimeout(() => post("find_in_page", { query: q, backwards: false }), 120);
  });
  findInput.addEventListener("keydown", (e) => {
    if (e.key === "Escape") { e.preventDefault(); findBar.classList.add("hidden"); if (findCount) findCount.textContent = ""; post("close_find"); }
  });
  document.getElementById("tb-find-prev").onclick = () => {
    if (findInput.value.trim()) post("find_in_page", { query: findInput.value, backwards: true });
  };
  document.getElementById("tb-find-next").onclick = () => {
    if (findInput.value.trim()) post("find_in_page", { query: findInput.value, backwards: false });
  };
  document.getElementById("tb-find-close").onclick = () => { findBar.classList.add("hidden"); if (findCount) findCount.textContent = ""; post("close_find"); };
}

function updateSiteIcon(isEditing) {
  const siteBtn = document.getElementById("tb-site-btn");
  if (!siteBtn) return;
  const ov = state?.active_overlay || null;
  const urlEl = document.getElementById("tb-url");
  const typed = (urlEl?.value || "").trim();
  if (isEditing && typed && typed !== lastUrl && !typed.startsWith("https://")) {
    siteBtn.className = "tb-site-btn";
    siteBtn.title = "Search or enter URL";
    siteBtn.innerHTML = icon("search");
    return;
  }
  const isFailed = (state?.failed_tab_ids || []).includes(state?.active_tab_id);
  if (ov) {
    siteBtn.className = "tb-site-btn";
    siteBtn.title = "Internal Vela view";
    siteBtn.innerHTML = icon("vela");
  } else if (isFailed) {
    siteBtn.className = "tb-site-btn";
    siteBtn.title = "Page failed to load";
    siteBtn.innerHTML = icon("globe");
  } else {
    const isHttps = lastUrl.startsWith("https://");
    siteBtn.className = isHttps ? "tb-site-btn tb-https-ok" : "tb-site-btn";
    siteBtn.title = isHttps ? "Site Controls (Secure HTTPS)" : "Site Controls";
    siteBtn.innerHTML = icon(isHttps ? "lock" : "globe");
  }
}

function update() {
  if (!state) return;
  mount();
  applyOs(state.os_name);
  document.documentElement.setAttribute("data-sb-collapsed", state.sidebar_mini ? "true" : "false");
  applyTheme(state.settings, state.active_custom_theme, state.supports_native_glass);
  const isMac = String(state.os_name || "").toLowerCase().includes("mac") || state.mod_key === "⌘";
  const isWin = String(state.os_name || "").toLowerCase().includes("win");
  const primaryLabel = isMac ? "WebKit" : (isWin ? "Chrome" : "WebKitGTK");
  const ffAvail = Boolean(state.firefox_available);
  const mod = isMac ? "⌘" : "Ctrl";
  const alt = isMac ? "Option" : "Alt";
  const cmpBtn = document.getElementById("tb-compare");
  if (cmpBtn) {
    cmpBtn.disabled = !ffAvail;
    cmpBtn.title = ffAvail ? `Compare ${primaryLabel} and Firefox side-by-side` : "Install Firefox to compare engines side-by-side";
    cmpBtn.setAttribute("aria-label", `Compare ${primaryLabel} and Firefox`);
  }
  const parityBtnLbl = document.getElementById("tb-parity");
  if (parityBtnLbl) {
    parityBtnLbl.title = `Inspect ${primaryLabel} vs Firefox DOM and error parity`;
  }
  const titleMap = {
    "tb-sidebar-toggle": `${state.sidebar_mini ? "Expand" : "Collapse"} sidebar (${mod}+B)`,
    "tb-back": `Back (${alt}+Left)`,
    "tb-fwd": `Forward (${alt}+Right)`,
    "tb-reload": `Reload (${mod}+R)`,
    "tb-bm-btn": `Bookmark page (${mod}+D)`,
    "tb-copy": `Copy URL (${mod}+Shift+C)`,
    "tb-reader": `Reader mode (${mod}+Shift+R)`,
    "tb-capture": `Capture page PNG (${mod}+Shift+S)`,
    "tb-focus": `Focus Curtain (${mod}+Shift+F)`,
    "tb-notes": `Encrypted Notes (${mod}+Shift+N)`,
    "tb-mini": `Mini Window (${alt}+N)`,
  };
  for (const [id, t] of Object.entries(titleMap)) {
    const el = document.getElementById(id);
    if (el) el.title = t;
  }

  const tab = state.tabs?.find((t) => t.id === state.active_tab_id);
  const ov = state.active_overlay || null;
  const nextUrl = activeTabUrl();
  const nextTitle = tab?.title || "";
  if (nextUrl && nextUrl !== lastUrl) {
    clearTimeout(omniTimer);
    setLoading(false);
  } else if (nextTitle && nextTitle !== lastTitle) {
    setLoading(false);
  }
  lastUrl = nextUrl;
  lastTitle = nextTitle;

  const isBlankStart = Boolean(
    ov === "home" && tab && (!tab.url || tab.url === "about:blank" || tab.url === "vela://home")
  );
  const displayUrl = isBlankStart ? "" : (ov ? `vela://${ov}` : lastUrl);
  const urlEl = document.getElementById("tb-url");
  if (urlEl && document.activeElement !== urlEl) {
    urlEl.value = displayUrl;
  }

  updateSiteIcon(document.activeElement === urlEl);

  const storeBtn = document.getElementById("tb-install-ext");
  if (storeBtn) {
    const isChromeStore = lastUrl.includes("chromewebstore.google.com/detail/") || lastUrl.includes("chrome.google.com/webstore/detail/");
    const isAmo = lastUrl.includes("addons.mozilla.org/");
    const canInstall = (isChromeStore && isWin) || (isAmo && ffAvail);
    storeBtn.classList.toggle("hidden", !canInstall);
  }

  const bmBtn = document.getElementById("tb-bm-btn");
  if (bmBtn) {
    const bmOn = Boolean(state.active_bookmarked);
    bmBtn.classList.toggle("active", bmOn);
    bmBtn.innerHTML = icon(bmOn ? "bookmarkFilled" : "bookmark");
    bmBtn.setAttribute("aria-pressed", String(bmOn));
  }

  const dlBadge = document.getElementById("tb-dl-badge");
  const dlCount = (state.downloads || []).length;
  if (dlBadge) {
    dlBadge.textContent = String(dlCount);
    dlBadge.classList.toggle("hidden", dlCount === 0);
  }

  const extPins = document.getElementById("tb-ext-pins");
  if (extPins) {
    const enabledExts = (state.extensions || []).filter((x) => x.enabled).slice(0, 2);
    extPins.innerHTML = enabledExts
      .map((x) => {
        const letter = String(x.name || "E").trim().charAt(0).toUpperCase() || "E";
        return `<button class="tb-ext-pin" type="button" data-ext-id="${escTitle(x.id)}" title="${escTitle(x.name)} (${escTitle(x.browser_engine)})" aria-label="Open extension ${escTitle(x.name)}">${letter}</button>`;
      })
      .join("");
    extPins.querySelectorAll("[data-ext-id]").forEach((b) => {
      b.onclick = () => post("activate_extension", { id: b.dataset.extId });
    });
  }

  const zoomPct = Number(state.active_zoom_pct || 100);
  const zoomPill = document.getElementById("tb-zoom-pill");
  if (zoomPill) {
    zoomPill.textContent = `${zoomPct}%`;
    zoomPill.classList.toggle("hidden", Boolean(ov) || zoomPct === 100);
  }
  const uiZoomPct = Number(state.settings?.ui_zoom_pct || 100);
  const uiZoomPill = document.getElementById("tb-ui-zoom-pill");
  if (uiZoomPill) {
    uiZoomPill.textContent = `UI ${uiZoomPct}%`;
    uiZoomPill.classList.toggle("hidden", uiZoomPct === 100);
  }

  const splitActive = Boolean(state.split?.active);
  const splitLinksBtn = document.getElementById("tb-split-links");
  const splitSwapBtn = document.getElementById("tb-split-swap");
  const splitSyncBtn = document.getElementById("tb-split-sync");
  const splitRatioBtn = document.getElementById("tb-split-ratio");
  const parityBtn = document.getElementById("tb-parity");
  if (splitLinksBtn) {
    splitLinksBtn.classList.toggle("hidden", !splitActive);
    splitLinksBtn.classList.toggle("active", Boolean(state.split?.link_to_right));
    splitLinksBtn.setAttribute("aria-pressed", String(Boolean(state.split?.link_to_right)));
  }
  if (splitSwapBtn) splitSwapBtn.classList.toggle("hidden", !splitActive);
  if (parityBtn) parityBtn.classList.toggle("hidden", !splitActive);
  if (splitSyncBtn) {
    splitSyncBtn.classList.toggle("hidden", !splitActive);
    splitSyncBtn.classList.toggle("active", Boolean(state.split?.sync_scroll));
  }
  if (splitRatioBtn) {
    splitRatioBtn.classList.toggle("hidden", !splitActive);
    splitRatioBtn.textContent = `${Math.round(Number(state.split?.split_ratio || 0.5) * 100)}%`;
  }

  document.getElementById("tb-home")?.classList.toggle("active", state.active_overlay === "home");
  document.getElementById("tb-downloads")?.classList.toggle("active", state.active_overlay === "downloads");
  document.getElementById("tb-peek")?.classList.toggle("active", Boolean(state.peek_open));
  document.getElementById("tb-split")?.classList.toggle("active", splitActive);
  document.getElementById("tb-focus")?.classList.toggle("active", Boolean(state.focus_mode));
  document.getElementById("tb-focus")?.setAttribute("aria-pressed", String(Boolean(state.focus_mode)));
  document.getElementById("tb-notes")?.classList.toggle("active", Boolean(state.notes_open));
  document.getElementById("tb-mini")?.classList.toggle("active", Boolean(state.mini_open));
}

function escTitle(s) {
  return String(s || "").replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

function openFind() {
  mount();
  const bar = document.getElementById("tb-find-bar");
  const inp = document.getElementById("tb-find-input");
  if (!bar || !inp) return;
  bar.classList.remove("hidden");
  inp.focus();
  setTimeout(() => inp.select(), 0);
}

function focusUrl() {
  mount();
  const urlEl = document.getElementById("tb-url");
  if (!urlEl) {
    post("open_command_bar");
    return;
  }
  urlEl.focus();
  setTimeout(() => urlEl.select(), 0);
}

mount();
on("state", (s) => { state = s; update(); });
on("focus_url", focusUrl);
on("open_find", openFind);
on("omni_preview", (d) => {
  const urlEl = document.getElementById("tb-url");
  if (urlEl && document.activeElement === urlEl && d && typeof d.text === "string") {
    urlEl.value = d.text || typedQuery;
  }
});
on("find_count", (d) => {
  const el = document.getElementById("tb-find-count");
  if (!el) return;
  const total = Number(d?.total || 0);
  const cur = Number(d?.current || 0);
  el.textContent = total > 0 ? `${cur}/${total}` : "0/0";
});
post("init");

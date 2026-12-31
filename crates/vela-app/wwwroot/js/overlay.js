import { glassSelectHtml, wireGlassSelects } from "./glass-select.js";
import { faviconHtml, icon, primaryEngineIcon, runnerSilhouettesSvg } from "./icons.js";
import { applyOs, applyTheme, on, post } from "./ipc.js";

const ov = document.getElementById("ov");
let state = null;
let currentView = "home";
let lastRenderedView = "";
let lastHomeSpaceId = "";
let initializedView = false;
let homeSearchDraft = "";
let detectedProfiles = [];
let selectedProfile = null;
let previewData = null;
let migrationResult = null;
let vaultItems = [];
let historyItems = [];
let bookmarkItems = [];
let archivedItems = [];
let extItems = [];
let userScripts = [];
let feedbackMsg = "";
let extError = "";
let extBusy = false;
let migBusy = false;
let tabsFilter = "";
let histFilter = "";
let histSearchTimer = null;
let bundleFeedback = "";
let bundleError = "";
let packFeedback = "";
let packError = "";
let welcomeStep = 0;
let welcomeSkipConfirm = false;
let lastWelcomeStep = -1;
let settingsFilter = "";
let shortcutSearch = "";
let activeSettingsCat = "set-sec-general";
let settingsHistory = [];
let settingsScrollBySection = Object.create(null);
let extDataLoaded = false;
let settingsRailResizeObs = null;
let settingsProgrammaticScrollUntil = 0;
let shortcutConflictMsg = "";
let homeOmniItems = [];
let homeOmniIdx = -1;
let updateStatus = null;
let updateInstall = null;
let updateChecking = false;

const SETTINGS_EMBEDDED_VIEWS = new Set(["themes", "extensions", "ram"]);
const SETTINGS_CORE_CATS = [
  ["set-sec-general", "General", "settings"],
  ["set-sec-tabs", "Tabs", "grid"],
  ["set-sec-search", "Search", "search"],
  ["set-sec-privacy", "Privacy", "shield"],
  ["set-sec-vault", "Vault", "lock"],
  ["set-sec-ai", "AI & MCP", "distill"],
  ["set-sec-shortcuts", "Shortcuts", "swap"],
  ["set-sec-about", "About", "reload"],
];
const SETTINGS_PANEL_CATS = [
  ["themes", "Themes", "themes"],
  ["extensions", "Extensions", "extensions"],
  ["ram", "Memory", "ramTrim"],
];
const SETTINGS_SECTION_ALIASES = Object.freeze({
  general: "set-sec-general",
  tabs: "set-sec-tabs",
  search: "set-sec-search",
  privacy: "set-sec-privacy",
  vault: "set-sec-vault",
  backup: "set-sec-vault",
  ai: "set-sec-ai",
  shortcuts: "set-sec-shortcuts",
  about: "set-sec-about",
  "set-sec-general": "set-sec-general",
  "set-sec-tabs": "set-sec-tabs",
  "set-sec-search": "set-sec-search",
  "set-sec-privacy": "set-sec-privacy",
  "set-sec-vault": "set-sec-vault",
  "set-sec-ai": "set-sec-ai",
  "set-sec-shortcuts": "set-sec-shortcuts",
  "set-sec-about": "set-sec-about",
});

function pulseSoftFade(el) {
  if (!el) return;
  el.classList.remove("soft-fade-in");
  void el.offsetWidth;
  el.classList.add("soft-fade-in");
}

function isSettingsView(v) {
  return v === "settings" || SETTINGS_EMBEDDED_VIEWS.has(v);
}

function viewForSettingsCat(cat) {
  return SETTINGS_EMBEDDED_VIEWS.has(cat) ? cat : "settings";
}

const ALL_SHORTCUTS = [
  ["toggle_sidebar", "Mini Sidebar", "Mod+B"],
  ["focus_url", "Focus URL Bar", "Mod+L"],
  ["new_tab", "New Tab", "Mod+T"],
  ["reopen_closed", "Reopen Closed Tab", "Mod+Shift+T"],
  ["close_tab", "Close Active Tab", "Mod+W"],
  ["new_window", "New Window", "Mod+N"],
  ["command_bar", "Command Bar", "Mod+K"],
  ["open_find", "Find on Page", "Mod+F"],
  ["toggle_bookmark", "Bookmark Page", "Mod+D"],
  ["toggle_notes", "Toggle Notes", "Mod+Shift+N"],
  ["toggle_private_space", "Private Space", "Mod+Shift+P"],
  ["all_tabs", "All Tabs Grid", "Mod+Shift+\\"],
  ["switch_engine", "Switch Core", "Mod+Shift+E"],
  ["toggle_fullscreen", "Fullscreen", "F11"],
  ["focus_mode", "Focus Curtain", "Mod+Shift+F"],
  ["print_page", "Print / PDF", "Mod+P"],
  ["reader_mode", "Reader Mode", "Mod+Shift+R"],
  ["capture_page", "Page Capture", "Mod+Shift+S"],
  ["copy_url", "Copy URL", "Mod+Shift+C"],
  ["open_file", "Open File", "Mod+O"],
  ["save_page_as", "Save Page As", "Mod+S"],
  ["export_pdf", "Export as PDF", ""],
  ["share_email", "Share via Email", ""],
  ["export_bookmarks", "Export Bookmarks", ""],
  ["export_history", "Export History", ""],
  ["reload", "Reload Page", "Mod+R"],
  ["hard_reload", "Reload From Origin", "Mod+Alt+R"],
  ["open_console", "JavaScript Console", "Mod+Shift+J"],
  ["inspect_element", "Inspect Element", "F12"],
  ["toggle_pip", "Picture-in-Picture", ""],
  ["toggle_pin_tab", "Pin / Unpin Tab", ""],
  ["rename_active_tab", "Rename Active Tab", ""],
  ["sleep_active_tab", "Sleep Active Tab", ""],
  ["close_other_tabs", "Close Other Tabs", ""],
  ["close_tabs_below", "Close Tabs Below", ""],
  ["open_shortcuts", "Keyboard Shortcuts", ""],
  ["open_whats_new", "What's New", ""],
];

const BOOST_PRESETS = [
  {
    name: "Dark Reader Boost",
    match: "*",
    css: "html { filter: invert(0.92) hue-rotate(180deg); background: rgb(17, 17, 17); } img, video, picture, canvas { filter: invert(1) hue-rotate(180deg); }",
    js: "",
    desc: "Adaptive dark page inversion with natural images and video.",
  },
  {
    name: "Clean Reading Width",
    match: "*",
    css: "article, main { max-width: 740px !important; margin-left: auto !important; margin-right: auto !important; line-height: 1.65 !important; }",
    js: "",
    desc: "Center articles to a comfortable 740px reading column.",
  },
  {
    name: "Hide Sticky Headers",
    match: "*",
    css: "header, nav, .sticky, [style*='position: sticky'], [style*='position: fixed'] { position: static !important; }",
    js: "",
    desc: "Unstick floating top bars so full content stays visible.",
  },
  {
    name: "Enable Right-Click & Copy",
    match: "*",
    css: "* { user-select: text !important; -webkit-user-select: text !important; }",
    js: "['contextmenu','copy','selectstart'].forEach(e=>window.addEventListener(e,ev=>ev.stopPropagation(),true));",
    desc: "Restore text selection and right-click on sites that block it.",
  },
];

function primaryEngineIconOverlay() {
  const osAttr = typeof document !== "undefined" ? (document.documentElement.dataset.os || document.documentElement.getAttribute("data-os") || "") : "";
  return primaryEngineIcon(state?.os_name || osAttr);
}

function primaryCoreLabel(short = false) {
  if (isMacHost()) return "WebKit";
  if (!isWinHost()) return "WebKitGTK";
  return short ? "Chrome" : "Chrome Core";
}

function engineDisplay(eng) {
  if (eng === "firefox") return "gecko";
  if (isMacHost()) return "webkit";
  if (!isWinHost()) return "webkitgtk";
  return "chrome";
}

function geckoWelcomeLine(gs) {
  const g = gs || state?.gecko_setup || {};
  if (g.source === "system") {
    return "Gecko uses your installed Mozilla Firefox browser (0 MB extra disk space).";
  }
  if (g.user_removed) {
    return "Gecko is set up on demand when you pick it. Uses the Mozilla Firefox browser.";
  }
  const dl = Number(g.download_bytes || 0);
  const disk = Number(g.installed_bytes || 0);
  if (dl > 0 && disk > 0) {
    const dlMb = Math.round(dl / 1000000);
    const diskMb = Math.round(disk / 1000000);
    return `Vela also sets up Gecko (${dlMb} MB download, about ${diskMb} MB on disk). Uses the Mozilla Firefox browser.`;
  }
  return "Vela also sets up Gecko in the background when online. Uses the Mozilla Firefox browser.";
}

function geckoStatusSummary(gs) {
  const g = gs || state?.gecko_setup || {};
  const st = g.state || "idle";
  const src = g.source || "none";
  const pending = g.update_pending_version ? " (update waiting for next start)" : "";
  if (st === "ready" && src === "system") {
    const v = g.version ? ` v${g.version}` : "";
    return `Using installed Mozilla Firefox${v}`;
  }
  if (st === "ready" && src === "managed") {
    const v = g.version ? ` v${g.version}` : "";
    const disk = Number(g.installed_bytes || 0);
    const mb = disk > 0 ? ` (${Math.round(disk / 1000000)} MB)` : "";
    return `Ready${v}${mb}${pending}`;
  }
  if (st === "ready") return `Ready${pending}`;
  if (st === "downloading" || st === "checking" || st === "verifying" || st === "extracting") {
    const pct = Math.max(0, Math.min(100, Math.round(Number(g.progress_pct || 0))));
    return `Preparing Gecko... ${pct}%`;
  }
  if (st === "paused_metered") return "Paused on metered connection";
  if (st === "paused_disk") return "Paused (needs more disk space)";
  if (st === "offline") return "Offline (will retry automatically)";
  if (st === "removed") return "Removed (sets up when you pick Gecko)";
  if (st === "error") return g.error_message || "Setup paused (will retry)";
  return "Setting up in background";
}

function isGeckoActiveOrPaused(gs) {
  const st = gs?.state || "idle";
  return ["downloading", "checking", "verifying", "extracting", "paused_metered", "paused_disk", "offline", "error"].includes(st);
}

function renderGeckoPreparing() {
  const g = state?.gecko_setup || {};
  const st = g.state || "checking";
  const pct = Math.max(0, Math.min(100, Math.round(Number(g.progress_pct || 0))));
  const dlDoneMb = Math.round(Number(g.downloaded_bytes || 0) / 1000000);
  const dlTotalMb = Math.round(Number(g.download_bytes || 0) / 1000000);
  const pFull = primaryCoreLabel(false);
  const isRemoved = st === "removed" || Boolean(g.user_removed);
  const isBusy = !isRemoved && ["checking", "downloading", "verifying", "extracting", "idle"].includes(st);
  const isMetered = !isRemoved && st === "paused_metered";
  const isRetryable = !isRemoved && ["offline", "paused_disk", "error"].includes(st);
  const cardTitle = isRemoved ? "Gecko Copy Removed" : "Preparing Gecko";
  const statusText = isRemoved
    ? `Vela's managed Gecko copy was removed and will not re-download automatically. Click Set up Gecko to download it again, or open this tab in ${pFull}.`
    : isMetered
      ? "Setup is paused on a metered connection to save mobile data."
      : isRetryable
        ? (g.error_message || (st === "offline" ? "No internet connection right now. Vela will retry when you are back online." : st === "paused_disk" ? "More free disk space is needed to set up Gecko." : "Gecko setup hit an error and can be retried."))
        : st === "ready"
          ? "Gecko is ready."
          : `Preparing Gecko... ${pct}%`;
  const sizeLine = isBusy && dlTotalMb > 0 ? `${dlDoneMb} / ${dlTotalMb} MB` : "";
  const retryLabel = isRemoved
    ? (dlTotalMb > 0 ? `Set up Gecko (${dlTotalMb} MB)` : "Set up Gecko")
    : (isMetered && dlTotalMb > 0 ? `Download anyway (${dlTotalMb} MB)` : (isMetered ? "Download anyway" : "Retry"));
  return `
    <div class="animate-in">
      <div class="card gecko-prep-card" id="gecko-preparing-card">
        <div class="gecko-prep-head">
          ${icon("gecko")}
          <h1 class="ov-title gecko-prep-title">${esc(cardTitle)}</h1>
        </div>
        <p class="ov-sub gecko-prep-sub">Uses the Mozilla Firefox browser.</p>
        <p class="gecko-prep-status" id="gp-status">${esc(statusText)}</p>
        ${isBusy ? `
          <div class="gecko-progress-track" role="progressbar" aria-label="Gecko setup progress" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${pct}">
            <div class="gecko-progress-fill" style="width:${pct}%"></div>
          </div>
          <div class="gecko-prep-meta tabular">
            <span>${pct}%</span>
            ${sizeLine ? `<span>${esc(sizeLine)}</span>` : ""}
          </div>
        ` : ""}
        <div class="row-gap gecko-prep-actions">
          ${(isRemoved || isMetered || isRetryable) ? `<button class="btn-primary" id="gp-retry" type="button" data-override-metered="${isMetered ? "1" : "0"}">${esc(retryLabel)}</button>` : ""}
          <button class="btn-secondary" id="gp-open-primary" type="button">Open in ${esc(pFull)} instead</button>
        </div>
      </div>
    </div>`;
}

function displayTitle(title, url) {
  const t = String(title || "").trim();
  if (t) return t;
  return cleanHost(url);
}

function materialOptions() {
  if (isMacHost()) {
    return [
      { id: "mica", name: "Under Window", desc: "Wallpaper-tinted macOS glass (default)." },
      { id: "mica-alt", name: "Sidebar", desc: "Deeper vibrancy with stronger chrome contrast." },
      { id: "acrylic", name: "Frosted", desc: "Live behind-window frosted blur with subtle film grain." },
      { id: "solid", name: "Solid", desc: "Opaque matte palette with zero blur." },
    ];
  }
  if (!isWinHost()) {
    return [
      { id: "solid", name: "Solid", desc: "Opaque matte palette with zero blur." },
    ];
  }
  return [
    { id: "mica", name: "Mica", desc: "Wallpaper-tinted translucency (default)." },
    { id: "mica-alt", name: "Mica Alt", desc: "Deeper tint with stronger chrome contrast." },
    { id: "acrylic", name: "Acrylic", desc: "Live frosted blur with subtle film grain." },
    { id: "solid", name: "Solid", desc: "Opaque matte palette with zero blur." },
  ];
}

function fmtShortcutDefault(def) {
  if (!def) return "Unassigned";
  const modKey = isMacHost() ? "⌘" : "Ctrl";
  const optKey = isMacHost() ? "⌥" : "Alt";
  return def.replaceAll("Mod", modKey).replaceAll("Alt", optKey);
}

function switchHtml(id, checked, label) {
  return `<button class="toggle-switch" id="${id}" type="button" role="switch" aria-checked="${Boolean(checked)}" aria-label="${esc(label)}"></button>`;
}

function spaceContainerLabel(spaceId) {
  if (spaceId === "space-private") return "Private (nothing saved)";
  if (spaceId === "space-personal") return "Default Profile";
  return "Isolated Session";
}

function hexToRgb(hex) {
  const s = String(hex || "").trim().replace("#", "");
  if (s.length !== 6) return [16, 16, 16];
  return [parseInt(s.slice(0, 2), 16), parseInt(s.slice(2, 4), 16), parseInt(s.slice(4, 6), 16)];
}

function isDarkHex(hex) {
  const [r, g, b] = hexToRgb(hex);
  return (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255 < 0.5;
}

function blendHex(a, b, ratio) {
  const [r1, g1, b1] = hexToRgb(a);
  const [r2, g2, b2] = hexToRgb(b);
  const ch = (x, y) => Math.round(x * ratio + y * (1 - ratio)).toString(16).padStart(2, "0");
  return String.fromCharCode(35) + ch(r1, r2) + ch(g1, g2) + ch(b1, b2);
}

function hostFromUrl(url) {
  try {
    const u = new URL(url);
    if (u.protocol === "http:" || u.protocol === "https:") {
      return u.hostname.replace(/^www\./, "");
    }
  } catch { /* ignore */ }
  return "";
}

function esc(s) {
  return String(s || "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}

function cleanHost(url) {
  if (!url || url === "about:blank") return "New Tab";
  try {
    return new URL(url).hostname.replace(/^www\./, "") || url;
  } catch {
    return String(url).replace(/^https?:\/\//, "").split("/")[0] || url;
  }
}

function greetingLabel() {
  const h = new Date().getHours();
  if (h < 12) return "Good morning";
  if (h < 18) return "Good afternoon";
  return "Good evening";
}

function renderPageBar() {
  if (currentView === "home") {
    return `
      <header class="ov-nav ov-home-bar" aria-label="Start page actions">
        <button class="btn-secondary ov-close-icon" id="ov-close" type="button" title="Close" aria-label="Close">${icon("close")}</button>
      </header>`;
  }
  if (isSettingsView(currentView)) {
    return `
      <header class="ov-nav ov-standalone-bar" aria-label="Settings header">
        <div class="ov-page-crumb">${icon("settings")}<span>Settings</span></div>
        <div class="ov-bar-actions">
          <button class="btn-secondary ov-back-btn" id="ov-back" type="button" title="Previous Settings section" aria-label="Back" ${settingsHistory.length ? "" : "disabled"}>${icon("back")}</button>
          <button class="btn-secondary ov-close-icon" id="ov-close" type="button" title="Close Settings" aria-label="Close">${icon("close")}</button>
        </div>
      </header>`;
  }
  const metaMap = {
    tabs: ["All Tabs", "grid"],
    downloads: ["Downloads", "download"],
    history: ["History & Archive", "archive"],
    migrate: ["Import Data", "migrate"],
    vault: ["Password Vault", "lock"],
    site: ["Site Controls", "shield"],
    parity: ["Dual-Core Parity", "compare"],
    gecko_preparing: ["Preparing Gecko", "gecko"],
    whatsnew: ["What's New", "vela"],
  };
  const [label, ico] = metaMap[currentView] || ["Vela", "vela"];
  return `
    <header class="ov-nav ov-standalone-bar" aria-label="Page header">
      <div class="ov-page-crumb">${icon(ico)}<span>${label}</span></div>
      <button class="btn-secondary" id="ov-close" type="button">${icon("close")}<span>Close</span></button>
    </header>`;
}

function formatFileSize(bytes) {
  const n = Number(bytes);
  if (!Number.isFinite(n) || n <= 0) return "";
  if (n < 1024) return `${Math.round(n)} B`;
  if (n < 1024 * 1024) {
    const kb = n / 1024;
    return `${kb < 10 ? kb.toFixed(1) : Math.round(kb)} KB`;
  }
  if (n < 1024 * 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(2)} MB`;
  return `${(n / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

function renderDownloads() {
  const list = state?.downloads || [];
  const s = state?.settings || {};
  const dlDir = s.download_dir || "System Downloads folder";
  return `
    <div class="animate-in">
      <h1 class="ov-title">Downloads</h1>
      <div class="ov-sub">Files downloaded inside Vela Browser.</div>
      <div class="card">
        <div class="data-row">
          <div class="flex-fill-min">
            <strong>Download Folder</strong>
            <div class="truncate-sub" id="dl-dir-label">${esc(dlDir)}</div>
          </div>
          <div class="row-gap">
            <button class="btn-secondary" id="dl-pick-dir" type="button">Choose Folder...</button>
            ${s.download_dir ? `<button class="btn-secondary" id="dl-reset-dir" type="button">Reset</button>` : ""}
          </div>
        </div>
        <div class="data-row">
          <div><strong>Ask where to save each file</strong><div class="muted-copy">Opens a Save dialog before downloading each file.</div></div>
          ${switchHtml("dl-ask-toggle", Boolean(s.ask_download_location), "Ask where to save each file")}
        </div>
      </div>
      <div class="card">
        <div class="row-between mb-10">
          <strong>Recent Downloads (${list.length})</strong>
          ${list.length ? `<button class="btn-secondary" id="dl-clear" type="button">Clear List</button>` : ""}
        </div>
        ${list.length === 0
          ? `<div class="muted-copy">No downloads yet. Any file saved from a website will appear here with progress and reveal controls.</div>`
          : list.map((d) => {
              const sizeLabel = d.status === "completed" ? formatFileSize(d.size_bytes) : "";
              return `
              <div class="data-row">
                <div class="flex-fill-min">
                  <div class="truncate-title bold">${esc(d.filename)}</div>
                  <div class="truncate-sub">${esc(d.url)}</div>
                </div>
                ${sizeLabel ? `<span class="pill-tag tabular" data-dl-size>${esc(sizeLabel)}</span>` : ""}
                <span class="pill-tag ${d.status === "completed" ? "chrome" : ""}">${esc(d.status)}</span>
                <button class="btn-secondary" type="button" data-dl-open="${esc(d.path)}">Open</button>
                <button class="btn-secondary" type="button" data-dl-reveal="${esc(d.path)}">Folder</button>
              </div>`;
            }).join("")}
      </div>
    </div>`;
}

function renderAllTabs() {
  const q = tabsFilter.trim().toLowerCase();
  const defEng = state?.settings?.default_engine || "chrome";
  const spaces = state?.spaces || [];
  const allTabs = state?.tabs || [];
  const groups = spaces.map((sp) => {
    const list = allTabs.filter((t) =>
      t.space_id === sp.id &&
      (!q || (t.title || "").toLowerCase().includes(q) || (t.url || "").toLowerCase().includes(q))
    );
    return { sp, list };
  }).filter((g) => g.list.length > 0 || !q);

  const snaps = state?.snapshots || [];
  return `
    <div class="animate-in">
      <h1 class="ov-title">All Tabs</h1>
      <div class="ov-sub">Every open and hibernated tab across your Spaces in one searchable grid.</div>
      <div class="card">
        <div class="row-between mb-8">
          <strong class="card-title mb-0">${icon("layers")} Workspace Snapshots (${snaps.length})</strong>
          <div class="row-gap">
            <input id="snap-name" class="field-input field-w-lg" type="text" placeholder="Snapshot name..." aria-label="Snapshot name" />
            <button class="btn-primary" id="snap-save-btn" type="button">Save Current Space</button>
          </div>
        </div>
        ${snaps.length === 0
          ? `<div class="muted-copy">Save this Space's tabs to restore later at 0 MB standby.</div>`
          : snaps.map((sn) => `
              <div class="data-row">
                <div class="flex-fill-min">
                  <strong>${esc(sn.name)}</strong>
                  <span class="pill-tag tabular ml-6">${(sn.tabs || []).length} tab${(sn.tabs || []).length === 1 ? "" : "s"}</span>
                </div>
                <div class="row-gap">
                  <button class="btn-secondary" type="button" data-snap-restore="${esc(sn.id)}">Restore</button>
                  <button class="btn-secondary btn-danger" type="button" data-snap-del="${esc(sn.id)}">Delete</button>
                </div>
              </div>`).join("")}
      </div>
      <div class="card">
        <strong class="card-title">${icon("exportBox")} Shareable Workspace Pack (.vela-pack)</strong>
        <p class="muted-copy mb-8">Export or import this Space with folders, tabs (0 MB standby), Site Boosts, and optional custom theme. Strictly zero passwords, cookies, or history.</p>
        <div class="row-gap">
          <input id="pack-path" class="field-input flex-field-wide" type="text" placeholder="File path (blank saves to Downloads)" aria-label="Workspace pack file path" />
          <button class="btn-secondary" type="button" data-pick-target="pack-path" data-pick-folder="0" data-pick-title="Choose .vela-pack file">Browse...</button>
          <button class="btn-primary" id="pack-export-btn" type="button">${icon("exportBox")}<span>Export .vela-pack</span></button>
          <button class="btn-secondary" id="pack-import-btn" type="button">${icon("download")}<span>Import .vela-pack</span></button>
        </div>
        ${packFeedback ? `<div class="ok-box">${esc(packFeedback)}</div>` : ""}
        ${packError ? `<div class="err-box">${esc(packError)}</div>` : ""}
      </div>
      <div class="card">
        <label class="field-label" for="tabs-filter">Filter Tabs</label>
        <input id="tabs-filter" class="field-input" type="search" value="${esc(tabsFilter)}" placeholder="Filter by title or domain..." />
      </div>
      ${groups.map(({ sp, list }) => `
        <div class="card">
          <div class="row-between mb-10">
            <strong>${esc(sp.name)}</strong>
            <span class="pill-tag tabular">${list.length} tab${list.length === 1 ? "" : "s"}</span>
          </div>
          ${list.length === 0
            ? `<div class="muted-copy">No tabs in this Space yet.</div>`
            : `<div class="all-tabs-grid">
                ${list.map((t) => `
                  <button class="all-tab-card ${t.id === state?.active_tab_id ? "active" : ""}" type="button" data-all-tab="${esc(t.id)}">
                    ${faviconHtml(t.url, t.engine, defEng, t.title)}
                    <div class="all-tab-body">
                      <div class="home-dial-title">${esc(displayTitle(t.title, t.url))}</div>
                      <div class="home-dial-host">${esc(cleanHost(t.url))}</div>
                    </div>
                    <span class="pill-tag ${esc(t.engine)}">${t.sleep_state === "hibernated" ? "0 MB" : esc(engineDisplay(t.engine))}</span>
                  </button>`).join("")}
              </div>`}
        </div>`).join("")}
    </div>`;
}

function renderSiteControls() {
  const tab = (state?.tabs || []).find((t) => t.id === state?.active_tab_id);
  const host = tab ? hostFromUrl(tab.url) : "";
  if (!tab || !host) {
    return `
      <div class="animate-in">
        <h1 class="ov-title">Site Controls</h1>
        <div class="card">
          <strong class="card-title">No web page active</strong>
          <p class="muted-copy">Open any HTTP or HTTPS site first to configure per-site core routing, zoom, dark page, cookie auto-reject, element zapping, or compatibility mode.</p>
          <div class="row-gap mt-12">
            <button class="btn-primary" id="site-go-home" type="button">Back to Home</button>
            <button class="btn-secondary" id="site-open-settings" type="button">Traffic Rules</button>
          </div>
        </div>
      </div>`;
  }
  const prefs = (state?.site_prefs || []).find((p) => p.host === host) || {
    host, zoom_pct: 100, dark_page: false, compat_mode: false, cookie_reject: true, zapped_selectors: []
  };
  const allowlisted = (state?.adblock_allowlist || []).includes(host);
  const matchedRule = (state?.domain_routes || []).find((r) => r.enabled && (r.pattern === host || r.pattern === `*.${host}`));
  const pFull = primaryCoreLabel(false);
  const pShort = primaryCoreLabel(true);
  const curEngLbl = tab.engine === "firefox" ? "Gecko" : pFull;
  const switchTargetLbl = tab.engine === "firefox" ? pShort : "Gecko";
  return `
    <div class="animate-in">
      <h1 class="ov-title">Site Controls</h1>
      <div class="ov-sub">${esc(host)} (${esc(curEngLbl)}) <span class="container-badge">${esc(spaceContainerLabel(state?.active_space_id))}</span></div>
      <div class="card">
        <div class="data-row">
          <div><strong>Browser Engine</strong><div class="muted-copy">Switch this tab live between ${pFull} and Gecko with cookies carried over. Uses the Mozilla Firefox browser.</div></div>
          <div class="row-gap">
            <button class="btn-primary" id="site-switch-core" type="button">Switch to ${esc(switchTargetLbl)}</button>
            <button class="btn-secondary" id="site-compare-cores" type="button">${icon("compare")}<span>Compare Both</span></button>
            <button class="btn-secondary" id="site-always-ff" type="button">${icon("route")}<span>Always Gecko</span></button>
            <button class="btn-secondary" id="site-always-chrome" type="button">${icon("route")}<span>Always ${esc(pShort)}</span></button>
          </div>
        </div>
        ${matchedRule ? `<div class="ok-box">Active routing rule: <strong>${esc(matchedRule.pattern)}</strong> opens in <strong>${esc(matchedRule.engine)}</strong>.</div>` : ""}
        <div class="data-row">
          <div><strong>Tracker Shield</strong><div class="muted-copy">Block ad and telemetry requests for ${esc(host)}.</div></div>
          ${switchHtml("site-shield-toggle", !allowlisted, "Tracker Shield for site")}
        </div>
        <div class="data-row">
          <div><strong>Cookie Banner Auto-Reject</strong><div class="muted-copy">Automatically clicks Reject or Necessary Only inside consent pop-ups.</div></div>
          ${switchHtml("site-cookie-toggle", prefs.cookie_reject, "Cookie banner auto-reject")}
        </div>
        <div class="data-row">
          <div><strong>Dark Page</strong><div class="muted-copy">Invert bright sites while preserving images and video.</div></div>
          ${switchHtml("site-dark-toggle", prefs.dark_page, "Dark page")}
        </div>
        <div class="data-row">
          <div><strong>Page Zoom</strong><div class="muted-copy">Remembered per host across restarts.</div></div>
          <div class="row-gap">
            <button class="btn-secondary" id="site-zoom-out" type="button">-</button>
            <span class="pill-tag tabular">${prefs.zoom_pct || 100}%</span>
            <button class="btn-secondary" id="site-zoom-in" type="button">+</button>
            <button class="btn-secondary" id="site-zoom-reset" type="button">Reset</button>
          </div>
        </div>
        <div class="data-row">
          <div><strong>Boosts &amp; Element Zapper</strong><div class="muted-copy">Click any clutter banner on the page to hide it, or save persistent CSS selectors.</div></div>
          <div class="row-gap">
            <button class="btn-secondary" id="site-zap-live" type="button">${icon("zap")}<span>Zap Element</span></button>
            ${prefs.zapped_selectors?.length ? `<button class="btn-secondary btn-danger" id="site-zap-clear" type="button">Clear (${prefs.zapped_selectors.length})</button>` : ""}
          </div>
        </div>
        <div class="row-gap mt-8">
          <input id="site-zap-sel" class="field-input flex-field" type="text" placeholder="CSS selector to hide (e.g. .newsletter-banner)" aria-label="CSS selector to hide" />
          <button class="btn-secondary" id="site-zap-add" type="button">Save Selector</button>
        </div>
        <div class="data-row mt-8">
          <div><strong>Compatibility Mode</strong><div class="muted-copy">Temporarily turns off Shield, cookie auto-reject, dark page, and zaps if a site breaks.</div></div>
          ${switchHtml("site-compat-toggle", prefs.compat_mode, "Compatibility mode")}
        </div>
      </div>

      <div class="card">
        <strong class="card-title">${icon("boost")} Site Boost (Font, Tint &amp; CSS)</strong>
        <p class="muted-copy mb-10">Persistent per-host appearance tweaks applied live on both ${esc(primaryCoreLabel(false))} and Gecko.</p>
        <div class="data-row">
          <strong>Font Override</strong>
          <div class="row-gap" role="group" aria-label="Font override">
            ${[["", "Default"], ["sans", "Sans"], ["serif", "Serif"], ["mono", "Mono"], ["dyslexic", "Wide"]].map(([fv, fl]) => `
              <button class="slant-chip ${(prefs.font_override || "") === fv ? "active" : ""}" type="button" data-boost-font="${fv}" aria-pressed="${(prefs.font_override || "") === fv}">${fl}</button>`).join("")}
          </div>
        </div>
        <div class="data-row">
          <strong>Page Tint</strong>
          <div class="row-gap" role="group" aria-label="Page tint">
            ${[["", "None"], ["warm", "Warm"], ["dim", "Dim"], ["high-contrast", "Contrast"]].map(([tv, tl]) => `
              <button class="slant-chip ${(prefs.page_tint || "") === tv ? "active" : ""}" type="button" data-boost-tint="${tv}" aria-pressed="${(prefs.page_tint || "") === tv}">${tl}</button>`).join("")}
          </div>
        </div>
        <label class="field-label mt-8" for="site-boost-css">Custom CSS</label>
        <textarea id="site-boost-css" class="field-input" rows="3" placeholder="article { max-width: 720px; margin: 0 auto; }">${esc(prefs.custom_css || "")}</textarea>
        <div class="row-gap mt-8">
          <button class="btn-primary" id="site-boost-apply" type="button">Apply Boost</button>
          <button class="btn-secondary" id="site-boost-reset" type="button">Reset Boost</button>
        </div>
      </div>

      <div class="card">
        <strong class="card-title">${icon("shield")} Privacy &amp; RAM X-Ray (Site Receipt)</strong>
        <p class="muted-copy mb-10">Per-host tracker receipt, memory policy, and single-site cleanup for ${esc(host)}.</p>
        <div class="data-row row-top">
          <div class="flex-fill-min">
            <strong>Blocked Trackers (${(state?.blocked_by_site?.[host] || []).length})</strong>
            <div class="row-gap mt-6">
              ${(state?.blocked_by_site?.[host] || []).length === 0
                ? `<span class="muted-copy">No tracker domains blocked on ${esc(host)} yet.</span>`
                : (state?.blocked_by_site?.[host] || []).slice(0, 20).map((d) => `<span class="pill-tag tabular">${esc(d)}</span>`).join("")}
            </div>
          </div>
          <button class="btn-secondary btn-danger" id="site-clear-data" type="button">${icon("trash")}<span>Clear Site Data</span></button>
        </div>
        <div class="data-row">
          <div><strong>Memory Policy</strong><div class="muted-copy">Override how aggressively Vela sleeps tabs on ${esc(host)}.</div></div>
          <div class="row-gap" role="group" aria-label="Memory policy for host">
            ${[["default", "Default"], ["never_sleep", "Never Sleep"], ["sleep_fast", "Sleep Fast (30s)"]].map(([pv, pl]) => {
              const curP = prefs.ram_policy || "default";
              return `<button class="slant-chip ${curP === pv ? "active" : ""}" type="button" data-ram-policy="${pv}" aria-pressed="${curP === pv}">${pl}</button>`;
            }).join("")}
          </div>
        </div>
      </div>

      <div class="card">
        <div class="row-between mb-8">
          <strong class="card-title mb-0">${icon("lock")} Site Permissions</strong>
          <button class="btn-secondary btn-sm" id="site-reset-perms" type="button">Reset Site Permissions</button>
        </div>
        <p class="muted-copy mb-8">${isMacHost() ? "Camera and Microphone use macOS WebKit native Ask prompts. Location and Notifications are not exposed inside macOS WKWebView." : isWinHost() ? "Saved per-origin rules enforced live on WebView2 Chrome Core." : "Saved per-origin rules enforced via WebKitGTK permission guards in Vela."}</p>
        ${[["camera", "Camera"], ["microphone", "Microphone"], ["geolocation", "Location"], ["notifications", "Notifications"], ["clipboard", "Clipboard"]].map(([pk, plabel]) => {
          if (isMacHost() && (pk === "geolocation" || pk === "notifications" || pk === "clipboard")) {
            return `
            <div class="data-row">
              <div><strong>${plabel}</strong><div class="muted-copy">Not supported on macOS WebKit</div></div>
              <span class="pill-tag">Not supported</span>
            </div>`;
          }
          const cur = (state?.site_permissions || []).find((p) => p.origin === host && p.permission === pk)?.setting || "ask";
          return `
            <div class="data-row">
              <strong>${plabel}</strong>
              ${glassSelectHtml({
                attrs: `data-perm-kind="${pk}"`,
                value: cur,
                options: [
                  { value: "ask", label: "Ask" },
                  { value: "allow", label: "Allow" },
                  { value: "deny", label: "Block" },
                ],
                ariaLabel: `${plabel} permission for ${host}`,
                className: "field-w-sm",
              })}
            </div>`;
        }).join("")}
      </div>
    </div>`;
}

function renderHomeRecentHtml() {
  const todayTabs = (state?.tabs || []).filter((t) => t.space_id === state?.active_space_id && t.group_kind === "today").slice(0, 4);
  const recentHist = historyItems.slice(0, 5);
  if (!todayTabs.length && !recentHist.length) {
    return `<div class="empty-copy">Your recent tabs and visited sites will appear here.</div>`;
  }
  return `
    ${todayTabs.map((t) => `
      <button class="data-row clickable" type="button" data-home-tab="${esc(t.id)}">
        <span class="tab-dot ${esc(t.engine)}">${icon(t.engine === "firefox" ? "gecko" : primaryEngineIconOverlay())}</span>
        <div class="flex-fill-min"><div class="truncate-title">${esc(displayTitle(t.title, t.url))}</div><div class="truncate-sub">${esc(cleanHost(t.url))}</div></div>
        <span class="pill-tag">${t.sleep_state === "hibernated" ? "0 MB" : "open"}</span>
      </button>`).join("")}
    ${recentHist.map((h) => `
      <button class="data-row clickable" type="button" data-open-url="${esc(h.url)}">
        <div class="flex-fill-min"><div class="truncate-title">${esc(displayTitle(h.title, h.url))}</div><div class="truncate-sub">${esc(h.url)}</div></div>
        <span class="pill-tag tabular">${h.visit_count}x</span>
      </button>`).join("")}`;
}

function renderHomeBookmarksHtml() {
  const bms = bookmarkItems.slice(0, 5);
  if (!bms.length) {
    return `<div class="card mb-0"><div class="muted-copy mb-10">No bookmarks saved yet. Press ${esc(state?.mod_key || "Ctrl")}+D on any page or import from your previous browser.</div><button class="btn-secondary" id="home-bm-import" type="button">${icon("migrate")}<span>Import Bookmarks</span></button></div>`;
  }
  return bms.map((b) => `
    <button class="data-row clickable" type="button" data-open-url="${esc(b.url)}">
      <div class="flex-fill-min"><div class="truncate-title">${esc(b.title)}</div><div class="truncate-sub">${esc(cleanHost(b.url))}</div></div>
      <span class="pill-tag">${esc(b.folder_path || "Root")}</span>
    </button>`).join("");
}

function renderHome() {
  const space = state?.spaces?.find((s) => s.id === state?.active_space_id) || state?.spaces?.[0];
  lastHomeSpaceId = state?.active_space_id || space?.id || "";
  const spaceTabs = (state?.tabs || []).filter((t) => t.space_id === state?.active_space_id);
  const essentials = (state?.tabs || []).filter((t) => t.group_kind === "essential");
  const pinned = spaceTabs.filter((t) => t.group_kind === "pinned");
  const seen = new Set();
  const dialTabs = [];
  for (const t of [...essentials, ...pinned]) {
    if (!seen.has(t.id)) {
      seen.add(t.id);
      dialTabs.push(t);
    }
    if (dialTabs.length >= 8) break;
  }
  const curEng = state?.settings?.default_engine || "chrome";
  const bangs = ["@g", "@ddg", "@yt", "@gh", "@wiki"];

  return `
    <div class="animate-in">
      <div class="home-hero">
        <div class="home-hero-accent" aria-hidden="true"></div>
        <div class="home-hero-top">
          <div class="row-gap">
            <span class="slant-chip space-badge">${esc(space?.name || "Personal")}</span>
            <span class="container-badge">${esc(spaceContainerLabel(space?.id))}</span>
          </div>
          <button class="slant-chip ${curEng === "firefox" ? "peak" : ""}" id="home-core-chip" type="button" title="Change default core in Settings">${icon(curEng === "firefox" ? "gecko" : primaryEngineIconOverlay())}<span>${curEng === "firefox" ? "Gecko" : primaryCoreLabel(false)}</span></button>
        </div>
        <h1 class="home-greeting">${greetingLabel()}</h1>
        <div class="omni-wrap">
          <form class="home-search-form" id="home-search-form" role="search">
            ${icon("search")}
            <input id="home-search" class="home-search-input" type="text" value="${esc(homeSearchDraft)}" placeholder="Search the web or enter a URL..." autocomplete="off" spellcheck="false" aria-label="Home search or URL" />
            <button class="btn-secondary home-search-split" id="home-split-search" type="button" title="Search two engines side-by-side (${isMacHost() ? "Option" : "Alt"}+Enter)" aria-label="Split search">${icon("compare")}<span>Split</span></button>
            <button class="slant-btn-primary home-search-go" id="home-search-go" type="submit">Go</button>
          </form>
          <div class="omni-dropdown hidden" id="home-omni-drop" role="listbox" aria-label="Suggestions"></div>
        </div>
        <div class="home-bangs" role="group" aria-label="Search shortcuts">
          ${bangs.map((b) => `<button class="slant-chip home-bang-btn" type="button" data-home-bang="${b}">${b}</button>`).join("")}
        </div>
      </div>

      <div class="home-section">
        <div class="stat-label mb-10">Quick Access</div>
        <div class="home-dial-grid">
          ${dialTabs.map((t) => `
            <button class="home-dial-tile" type="button" data-home-tab="${esc(t.id)}" title="${esc(t.url)}">
              ${faviconHtml(t.url, t.engine, curEng, t.title)}
              <span class="home-dial-title">${esc(t.title || cleanHost(t.url))}</span>
              <span class="home-dial-host">${esc(cleanHost(t.url))}</span>
            </button>`).join("")}
          <button class="home-dial-tile home-dial-add" id="home-dial-add-btn" type="button" aria-label="Open new tab">
            ${icon("plus")}
            <span class="home-dial-title">New Tab</span>
            <span class="home-dial-host">Type URL</span>
          </button>
        </div>
      </div>

      <div class="home-section">
        <div class="grid-2 card-stretch">
          <div class="card mb-0">
            <div class="stat-label mb-8">Continue &amp; Recent</div>
            <div id="home-recent-list">${renderHomeRecentHtml()}</div>
          </div>
          <div class="card mb-0">
            <div class="stat-label mb-8">Bookmarks</div>
            <div id="home-bm-list">${renderHomeBookmarksHtml()}</div>
          </div>
        </div>
      </div>

      <div class="home-mem-strip">
        <span class="muted-copy">${esc(spaceContainerLabel(space?.id))}: cookies and sessions isolated per Space</span>
        <div class="row-gap">
          <button class="btn-secondary" id="home-go-import" type="button">${icon("migrate")}<span>Import Data</span></button>
          <button class="btn-secondary" id="home-go-backup" type="button">${icon("exportBox")}<span>Backup (.vela-vault)</span></button>
        </div>
      </div>
    </div>`;
}

const WELCOME_STEP_LABELS = ["Banner", "1", "2", "3", "4", "5", "6", "Start"];

function renderWelcomeDots() {
  return `
    <div class="tour-dots" role="tablist" aria-label="Welcome pages">
      ${WELCOME_STEP_LABELS.map((lbl, i) => `<button class="tour-dot ${i === welcomeStep ? "active" : ""}" type="button" data-tour-dot="${i}" role="tab" aria-selected="${i === welcomeStep}" aria-label="Go to ${esc(lbl)}"></button>`).join("")}
    </div>`;
}

function renderWelcomeConfirmBar() {
  if (!welcomeSkipConfirm) return "";
  return `
    <div class="tour-confirm" role="alertdialog" aria-label="End quick tour confirmation">
      <span>End the quick tour? You can reopen it anytime from Help or Settings.</span>
      <div class="row-gap">
        <button class="btn-primary btn-sm" id="w-tour-keep" type="button">Keep Going</button>
        <button class="btn-secondary btn-sm" id="w-tour-confirm-skip" type="button">Skip to Home</button>
      </div>
    </div>`;
}

function renderWelcomeViewport() {
  const isMac = isMacHost();
  const isWin = isWinHost();
  const modKey = isMac ? "⌘" : "Ctrl";
  const optKey = isMac ? "⌥" : "Alt";
  const pFull = primaryCoreLabel(false);
  const uiZoom = Number(state?.settings?.ui_zoom_pct || 100);
  const curTheme = state?.settings?.theme || "dust-slant";
  const curEngine = state?.settings?.default_engine || "chrome";
  const vaultBackend = esc(state?.vault_key_backend || (isWin ? "Windows DPAPI" : "OS Keyring"));

  const ram = state?.ram || {};
  const total = Number(ram.total_ram_mb || 0);
  const host = Number(ram.host_ram_mb || 0);
  const chrome = Number(ram.chrome_ram_mb || 0);
  const ff = Number(ram.firefox_ram_mb || 0);
  const maxVal = Math.max(host, chrome, ff, 60);
  const hPct = Math.max(10, Math.round((host / maxVal) * 100));
  const cPct = Math.max(10, Math.round((chrome / maxVal) * 100));
  const fPct = ff > 0 ? Math.max(12, Math.round((ff / maxVal) * 100)) : 8;

  if (welcomeStep === 0) {
    return `
      <div class="poster-sheet welcome-hero-page">
        <div class="poster-streak poster-streak-1"></div>
        <div class="poster-streak poster-streak-2"></div>
        <div class="poster-streak poster-streak-3"></div>
        <div class="poster-streak poster-streak-4"></div>
        <div class="poster-streak poster-streak-5"></div>
        ${runnerSilhouettesSvg()}
        <div class="poster-top">
          <button class="poster-well" id="w-themes-well" type="button" title="Themes" aria-label="Open Themes">${icon("themes")}</button>
          <span class="poster-wordmark">VELA BROWSER</span>
          <div class="row-gap">
            <button class="poster-well" id="w-ext-well" type="button" title="Extensions" aria-label="Open Extensions">${icon("extensions")}</button>
            <button class="poster-well" id="ov-close" type="button" title="Close Welcome" aria-label="Close Welcome">${icon("close")}</button>
          </div>
        </div>
        <div class="poster-center">
          <h1 class="poster-slogan">Switch Cores.<br/>Drop The Bloat.</h1>
          <div class="poster-sub">Fast, ultra-low-RAM browsing with ${esc(pFull)} and Gecko engines.</div>
          <div class="poster-sub welcome-gecko-sub" id="w-gecko-size">${esc(geckoWelcomeLine(state?.gecko_setup))}</div>
        </div>
        <div class="poster-cta-row">
          <button class="poster-well" id="w-settings-well" type="button" title="Settings" aria-label="Open Settings">${icon("settings")}</button>
          <button class="poster-well" id="w-mig-well" type="button" title="Import old browser" aria-label="Import old browser">${icon("migrate")}</button>
        </div>
      </div>
      ${renderWelcomeConfirmBar()}`;
  }

  if (welcomeStep === 7) {
    return `
      <div class="poster-sheet welcome-hero-page welcome-finish-sheet">
        <div class="poster-streak poster-streak-1"></div>
        <div class="poster-streak poster-streak-2"></div>
        <div class="poster-streak poster-streak-3"></div>
        <div class="poster-streak poster-streak-4"></div>
        <div class="poster-streak poster-streak-5"></div>
        ${runnerSilhouettesSvg()}
        <div class="poster-top">
          <button class="poster-well" id="w-themes-well" type="button" title="Themes" aria-label="Open Themes">${icon("themes")}</button>
          <span class="poster-wordmark">VELA BROWSER</span>
          <div class="row-gap">
            <button class="poster-well" id="w-ext-well" type="button" title="Extensions" aria-label="Open Extensions">${icon("extensions")}</button>
            <button class="poster-well" id="ov-close" type="button" title="Close Welcome" aria-label="Close Welcome">${icon("close")}</button>
          </div>
        </div>
        <div class="poster-center">
          <h1 class="poster-slogan">Ready To Browse.</h1>
          <div class="poster-sub">Your workspace is ready. Uses the Mozilla Firefox browser for Gecko.</div>
        </div>
        <div class="poster-cta-row">
          <button class="poster-well" id="w-settings-well" type="button" title="Settings" aria-label="Open Settings">${icon("settings")}</button>
          <button class="poster-well" id="w-mig-well" type="button" title="Import old browser" aria-label="Import old browser">${icon("migrate")}</button>
        </div>
      </div>
      <div class="card welcome-update-card">
        <div class="data-row">
          <div>
            <strong>Scan for New Versions on Launch</strong>
            <div class="muted-copy">Checks GitHub Releases on launch and notifies you when a newer version is out. Downloads and installs only when you click Download &amp; Install.</div>
          </div>
          ${switchHtml("w-auto-updates", Boolean(state?.settings?.auto_update_check), "Scan for new versions on launch")}
        </div>
      </div>`;
  }

  const stepMeta = {
    1: { title: "Two Engines, Zero Bloat", desc: `Switch any tab live between ${pFull} and Gecko (uses the Mozilla Firefox browser). Gecko stays at 0 MB standby RAM when idle.` },
    2: { title: "Find Anything Fast", desc: `Type a URL or search in the address bar, press ${modKey}+K for the Command Bar from anywhere, or collapse the sidebar into a slim rail.` },
    3: { title: "Spaces, Split View & Notes", desc: "Keep work, personal, and dev browsing organized without extra windows or browser bloat." },
    4: { title: "Privacy Shield & Local Vault", desc: "Built-in protection runs on your device with zero cloud account and zero telemetry." },
    5: { title: "Pick Your Look & Size", desc: "Choose a theme and tune interface zoom right now. Webpage zoom stays separate." },
    6: { title: "Bring Your Old Browser & Shortcuts", desc: "Move your data safely in one click with full undo, and keep six everyday shortcuts handy." },
  };
  const info = stepMeta[welcomeStep] || stepMeta[1];
  let stepBody = "";

  if (welcomeStep === 1) {
    stepBody = `
      <div class="row-gap-8" role="group" aria-label="Default browser core">
        <button class="slant-chip ${curEngine === "chrome" ? "active" : ""}" id="w-core-chrome" type="button" aria-pressed="${curEngine === "chrome"}">${icon(primaryEngineIconOverlay())}<span>${esc(pFull)}</span></button>
        <button class="slant-chip ${curEngine === "firefox" ? "peak" : ""}" id="w-core-firefox" type="button" aria-pressed="${curEngine === "firefox"}">${icon("gecko")}<span>Gecko</span></button>
      </div>
      <p class="text-sub gecko-welcome-line" id="w-gecko-size">${esc(geckoWelcomeLine(state?.gecko_setup))}</p>
      <div class="welcome-ram-inline">
        <div>
          <div class="stat-label">Live Memory Breakdown</div>
          <div class="stat-val tabular">${total.toFixed(0)}<span class="unit">MB</span></div>
          <div class="text-sub mt-4">Gecko: ${ram.firefox_running ? `${ff.toFixed(0)} MB` : "0 MB standby"}</div>
        </div>
        <div class="slant-bars ram-bars-w">
          <div class="slant-bar-col"><div class="slant-bar-fill orange" style="height:${hPct}%"></div><span class="slant-bar-lbl">Host</span></div>
          <div class="slant-bar-col"><div class="slant-bar-fill orange" style="height:${cPct}%"></div><span class="slant-bar-lbl">${isWin ? "Chr" : "WK"}</span></div>
          <div class="slant-bar-col"><div class="slant-bar-fill ${ff > 0 ? "peak" : ""}" style="height:${fPct}%"></div><span class="slant-bar-lbl">GK</span></div>
        </div>
      </div>`;
  } else if (welcomeStep === 2) {
    stepBody = `
      <p class="muted-copy">Jump to open tabs, history, bookmarks, or quick actions with <kbd class="kbd-cap">${modKey}</kbd> + <kbd class="kbd-cap">K</kbd>. Click the sidebar toggle or press <kbd class="kbd-cap">${modKey}</kbd> + <kbd class="kbd-cap">B</kbd> to switch to the compact icon rail.</p>
      <div class="row-gap">
        <button class="btn-primary" id="w-try-cmd" type="button">${icon("search")}<span>Try Quick Actions (${modKey}+K)</span></button>
        <button class="btn-secondary" id="w-try-mini" type="button">${icon("collapse")}<span>Try Mini Sidebar</span></button>
      </div>`;
  } else if (welcomeStep === 3) {
    stepBody = `
      <div class="welcome-pillars">
        <div class="welcome-pillar">
          <div class="welcome-pillar-ico">${icon("spaceWork")}</div>
          <strong>Isolated Spaces</strong>
          <p class="muted-copy">Separate cookies, pinned tabs, and sessions for Personal, Work, and Dev inside one window.</p>
        </div>
        <div class="welcome-pillar">
          <div class="welcome-pillar-ico">${icon("split")}</div>
          <strong>Split View</strong>
          <p class="muted-copy">Compare two sites or both engines side-by-side with scroll sync, ratio toggle, and link-to-right.</p>
        </div>
        <div class="welcome-pillar">
          <div class="welcome-pillar-ico">${icon("notes")}</div>
          <strong>Encrypted Notes</strong>
          <p class="muted-copy">Keep private AES-256-GCM Markdown notes and checklists synced to your active Space.</p>
        </div>
      </div>`;
  } else if (welcomeStep === 4) {
    stepBody = `
      <div class="welcome-pillars">
        <div class="welcome-pillar">
          <div class="welcome-pillar-ico">${icon("shield")}</div>
          <strong>Tracker Shield</strong>
          <p class="muted-copy">Blocks ads and trackers at the network layer with per-site pause controls that persist across reloads.</p>
        </div>
        <div class="welcome-pillar">
          <div class="welcome-pillar-ico">${icon("check")}</div>
          <strong>Cookie Auto-Reject</strong>
          <p class="muted-copy">Automatically selects Reject or Necessary Only on consent banners instead of Accept All.</p>
        </div>
        <div class="welcome-pillar">
          <div class="welcome-pillar-ico">${icon("lock")}</div>
          <strong>Local Vault</strong>
          <p class="muted-copy">Encrypted Password Vault protected by ${vaultBackend} with zero cloud account required.</p>
        </div>
      </div>
      <div class="row-gap">
        <button class="btn-secondary" id="w-tour-settings" type="button">${icon("settings")}<span>Open Privacy &amp; Settings</span></button>
      </div>`;
  } else if (welcomeStep === 5) {
    const themeChoices = [
      ["dust-slant", "Dust Slant"],
      ["glass-dark", "Glass Dark"],
      ["glass-light", "Glass Light"],
      ["night-sky", "Night Sky"],
      ["warm-paper", "Warm Paper"],
    ];
    stepBody = `
      <div class="row-gap" role="group" aria-label="Quick theme picker">
        ${themeChoices.map(([tid, lbl]) => `
          <button class="slant-chip ${curTheme === tid ? "active" : ""}" type="button" data-tour-theme="${tid}" aria-pressed="${curTheme === tid}">${lbl}</button>`).join("")}
      </div>
      <div class="data-row">
        <div><strong>Interface Zoom</strong> <span class="muted-copy">(${modKey}+${optKey}+- / + / 0)</span></div>
        <div class="ui-zoom-stepper" role="group" aria-label="Tutorial interface zoom controls">
          <button class="btn-secondary btn-sm" id="w-tour-zoom-out" type="button" aria-label="Zoom out interface" ${uiZoom <= 75 ? "disabled" : ""}>-</button>
          <button class="btn-secondary btn-sm tabular" id="w-tour-zoom-reset" type="button" aria-label="Reset interface zoom">${uiZoom}%</button>
          <button class="btn-secondary btn-sm" id="w-tour-zoom-in" type="button" aria-label="Zoom in interface" ${uiZoom >= 150 ? "disabled" : ""}>+</button>
        </div>
      </div>`;
  } else if (welcomeStep === 6) {
    const migrateCopy = "Import bookmarks, history, tabs, and saved logins from Chrome, Edge, Safari, Firefox, Arc, or Brave with 1-click undo.";
    stepBody = `
      <p class="muted-copy">${migrateCopy}</p>
      <div class="tour-kbd-grid">
        <div class="tour-kbd-item"><span>New tab</span><span><kbd class="kbd-cap">${modKey}</kbd> <kbd class="kbd-cap">T</kbd></span></div>
        <div class="tour-kbd-item"><span>Address bar</span><span><kbd class="kbd-cap">${modKey}</kbd> <kbd class="kbd-cap">L</kbd></span></div>
        <div class="tour-kbd-item"><span>Quick actions</span><span><kbd class="kbd-cap">${modKey}</kbd> <kbd class="kbd-cap">K</kbd></span></div>
        <div class="tour-kbd-item"><span>Mini sidebar</span><span><kbd class="kbd-cap">${modKey}</kbd> <kbd class="kbd-cap">B</kbd></span></div>
        <div class="tour-kbd-item"><span>Bookmark page</span><span><kbd class="kbd-cap">${modKey}</kbd> <kbd class="kbd-cap">D</kbd></span></div>
        <div class="tour-kbd-item"><span>UI zoom</span><span><kbd class="kbd-cap">${modKey}</kbd> <kbd class="kbd-cap">${optKey}</kbd> <kbd class="kbd-cap">+/-/0</kbd></span></div>
      </div>
      <div class="row-gap">
        <button class="btn-primary" id="w-tour-import" type="button">${icon("migrate")}<span>Import from Another Browser</span></button>
      </div>`;
  }

  return `
    <div class="welcome-step-shell">
      <div class="welcome-step-top">
        <div class="row-gap">
          <span class="poster-wordmark welcome-wordmark-plain">VELA BROWSER</span>
          <span class="pill-tag tabular">Feature ${welcomeStep} of 6</span>
        </div>
        <button class="btn-secondary ov-close-icon" id="ov-close" type="button" title="Close Welcome" aria-label="Close Welcome">${icon("close")}</button>
      </div>
      <div class="welcome-step-center">
        <section class="card tour-card welcome-tour-card" id="w-tour-card" aria-label="Feature ${welcomeStep} of 6">
          <h1 class="ov-title welcome-step-title">${esc(info.title)}</h1>
          <p class="ov-sub welcome-step-desc">${esc(info.desc)}</p>
          ${renderWelcomeConfirmBar()}
          <div class="welcome-step-body">${stepBody}</div>
        </section>
      </div>
    </div>`;
}

function renderWelcomeStepBarInner() {
  const left = welcomeStep === 0
    ? `<button class="btn-secondary btn-sm" id="w-tour-skip" type="button">Skip</button>`
    : welcomeStep === 7
      ? `<button class="btn-secondary btn-sm" id="w-tour-prev" type="button">Back</button>`
      : `<button class="btn-secondary btn-sm" id="w-tour-prev" type="button">Back</button><button class="btn-secondary btn-sm" id="w-tour-skip" type="button">Skip</button>`;
  const right = welcomeStep === 7
    ? `<button class="btn-primary welcome-nav-cta" id="w-launch" type="button">Start</button>`
    : `<button class="btn-primary welcome-nav-cta" id="w-tour-next" type="button">Next</button>`;
  return `
    <div class="welcome-bar-left">${left}</div>
    ${renderWelcomeDots()}
    <div class="welcome-bar-right">${right}</div>`;
}

function renderWelcome() {
  return `
    <div class="welcome-stage">
      <div class="welcome-viewport" id="welcome-viewport">${renderWelcomeViewport()}</div>
      <div class="welcome-step-bar" id="welcome-step-bar">${renderWelcomeStepBarInner()}</div>
    </div>`;
}

function wireWelcomeHandlers() {
  const closeBtn = document.getElementById("ov-close");
  if (closeBtn) closeBtn.onclick = () => post("close_overlay");
  const wLaunch = document.getElementById("w-launch");
  if (wLaunch) wLaunch.onclick = () => post("complete_onboarding");
  const wSetWell = document.getElementById("w-settings-well");
  if (wSetWell) wSetWell.onclick = () => switchView("settings", true, undefined, "general");
  const wCoreCr = document.getElementById("w-core-chrome");
  if (wCoreCr) wCoreCr.onclick = () => post("update_settings", { default_engine: "chrome" });
  const wCoreFf = document.getElementById("w-core-firefox");
  if (wCoreFf) wCoreFf.onclick = () => post("update_settings", { default_engine: "firefox" });
  const wAutoUpd = document.getElementById("w-auto-updates");
  if (wAutoUpd) wAutoUpd.onclick = () => post("update_settings", { auto_update_check: !state?.settings?.auto_update_check });
  const wMigWell = document.getElementById("w-mig-well");
  if (wMigWell) wMigWell.onclick = () => switchView("migrate");
  const wThemesWell = document.getElementById("w-themes-well");
  if (wThemesWell) wThemesWell.onclick = () => switchView("themes");
  const wExtWell = document.getElementById("w-ext-well");
  if (wExtWell) wExtWell.onclick = () => switchView("extensions");

  const tSkip = document.getElementById("w-tour-skip");
  if (tSkip) tSkip.onclick = () => { welcomeSkipConfirm = true; render(); };
  const tKeep = document.getElementById("w-tour-keep");
  if (tKeep) tKeep.onclick = () => { welcomeSkipConfirm = false; render(); };
  const tConfirmSkip = document.getElementById("w-tour-confirm-skip");
  if (tConfirmSkip) tConfirmSkip.onclick = () => { welcomeSkipConfirm = false; post("complete_onboarding"); };
  const tPrev = document.getElementById("w-tour-prev");
  if (tPrev) tPrev.onclick = () => { welcomeStep = Math.max(0, welcomeStep - 1); welcomeSkipConfirm = false; render(); };
  const tNext = document.getElementById("w-tour-next");
  if (tNext) tNext.onclick = () => { welcomeStep = Math.min(7, welcomeStep + 1); welcomeSkipConfirm = false; render(); };
  ov.querySelectorAll("[data-tour-dot]").forEach((b) => {
    b.onclick = () => { welcomeStep = Math.max(0, Math.min(7, Number(b.dataset.tourDot || 0))); welcomeSkipConfirm = false; render(); };
  });
  const tryCmd = document.getElementById("w-try-cmd");
  if (tryCmd) tryCmd.onclick = () => post("open_command_bar");
  const tryMini = document.getElementById("w-try-mini");
  if (tryMini) tryMini.onclick = () => post("toggle_sidebar");
  const tourImp = document.getElementById("w-tour-import");
  if (tourImp) tourImp.onclick = () => switchView("migrate");
  const tourSet = document.getElementById("w-tour-settings");
  if (tourSet) tourSet.onclick = () => switchView("settings", true, undefined, "privacy");
  ov.querySelectorAll("[data-tour-theme]").forEach((b) => {
    b.onclick = () => post("set_theme", { theme: b.dataset.tourTheme });
  });
  const tZo = document.getElementById("w-tour-zoom-out");
  const tZr = document.getElementById("w-tour-zoom-reset");
  const tZi = document.getElementById("w-tour-zoom-in");
  if (tZo) tZo.onclick = () => post("set_ui_zoom", { delta: -1 });
  if (tZr) tZr.onclick = () => post("set_ui_zoom", { reset: true });
  if (tZi) tZi.onclick = () => post("set_ui_zoom", { delta: 1 });
}

function isMacHost() {
  const os = String(state?.os_name || "").toLowerCase();
  return os.includes("mac") || state?.mod_key === "⌘" || state?.mod_key === "Cmd";
}

function isWinHost() {
  const os = String(state?.os_name || "").toLowerCase();
  return os.includes("win") || (!os && !isMacHost());
}

function renderThemesContent() {
  const rawCur = state?.settings?.theme || "dust-slant";
  const cur = rawCur === "dark" ? "glass-dark" : rawCur === "light" ? "glass-light" : rawCur;
  const curMat = state?.settings?.window_material || (isWinHost() || isMacHost() ? "mica" : "solid");
  const effectiveMat = !isWinHost() && !isMacHost() ? "solid" : curMat;
  const nativeGlass = Boolean(state?.supports_native_glass);
  const customs = state?.custom_themes || [];
  const materials = materialOptions();
  const builtins = [
    { id: "dust-slant", name: "Dust Slant", desc: "Default theme: blazing orange poster, magenta peaks, bone on ink.", sw: ["sw-ds-canvas", "sw-ds-panel", "sw-ds-poster", "sw-ds-accent"] },
    { id: "glass-dark", name: "Sheer Glass Dark", desc: nativeGlass ? (isMacHost() ? "Achromatic dark glass with native macOS vibrancy and Dust Slant orange actions." : "Achromatic dark glass with Win11 DWM backdrops and Dust Slant orange actions.") : "Achromatic dark glass with sheer surfaces and Dust Slant orange actions.", sw: ["sw-gd-canvas", "sw-gd-panel", "sw-gd-primary", "sw-gd-accent"] },
    { id: "glass-light", name: "Sheer Glass Light", desc: "Airy daylight frosted glass with Dust Slant orange actions.", sw: ["sw-gl-canvas", "sw-gl-panel", "sw-gl-primary", "sw-gl-accent"] },
    { id: "night-sky", name: "Night Sky", desc: isMacHost() && nativeGlass ? "Midnight navy frosted glass with native macOS vibrancy and periwinkle accent." : "Deep charcoal navy cardstock with soft indigo accent.", sw: ["sw-ns-canvas", "sw-ns-panel", "sw-ns-primary", "sw-ns-accent"] },
    { id: "warm-paper", name: "Warm Paper", desc: "Off-white daylight paper with slate sidebar.", sw: ["sw-wp-canvas", "sw-wp-panel", "sw-wp-primary", "sw-wp-accent"] },
  ];
  const isGlassCur = cur.startsWith("glass-") || (isMacHost() && cur === "night-sky");
  const statusActive = nativeGlass && effectiveMat !== "solid" && isGlassCur;
  const uiZoom = Number(state?.settings?.ui_zoom_pct || 100);
  const zoomHint = isMacHost() ? "⌘+⌥+- / + / 0" : "Ctrl+Alt+- / + / 0";
  const tok = (v) => getComputedStyle(document.documentElement).getPropertyValue(v).trim();
  const defCanvas = tok("--swatch-gd-canvas") || tok("--surface-base");
  const defPanel = tok("--swatch-gd-panel") || tok("--surface-card");
  const defPrimary = tok("--action-primary");
  const defAccent = tok("--accent-peak");
  const defText = tok("--text-primary");
  return `
    <div data-search-group="themes">
      <h2 class="settings-pane-title">Themes</h2>
      <div class="ov-sub">${nativeGlass ? (isMacHost() ? "Dust Slant is the default theme. Switch to Sheer Glass (with native macOS vibrancy) or any of the 5 built-in themes below." : "Dust Slant is the default theme. Switch to Sheer Glass (with Win11 DWM materials) or any of the 5 built-in themes below.") : "Dust Slant is the default theme. Switch to Sheer Glass or any of the 5 built-in themes below."}</div>

      <div class="card">
        <div class="row-between">
          <div>
            <strong>Window Material</strong>
            <div class="muted-copy">${nativeGlass ? (isMacHost() ? "Controls native macOS vibrancy translucency for Sheer Glass themes." : "Controls native Windows 11 DWM backdrop translucency for Sheer Glass themes.") : (isMacHost() ? "Surface style for Sheer Glass themes on macOS." : "Surface style for Sheer Glass themes.")}</div>
          </div>
          <span class="material-status-pill ${statusActive ? "is-native" : ""}" id="material-status-pill">${statusActive ? (isMacHost() ? "macOS Glass Active" : "Win11 DWM Active") : (isMacHost() ? (effectiveMat === "solid" ? "Solid" : "Frosted") : (isWinHost() ? "Solid / Fallback" : "Solid"))}</span>
        </div>
        <div class="material-grid" role="group" aria-label="Window surface material">
          ${materials.map((m) => `
            <button class="material-card ${effectiveMat === m.id ? "active" : ""}" type="button" data-pick-material="${m.id}" aria-pressed="${effectiveMat === m.id}">
              <span class="material-swatch mat-${m.id}" aria-hidden="true"></span>
              <div class="row-between w-full">
                <strong>${m.name}</strong>
                ${effectiveMat === m.id ? `<span class="pill-tag">Active</span>` : ""}
              </div>
              <span class="text-sub-sm">${m.desc}</span>
            </button>`).join("")}
        </div>
      </div>

      <div class="card">
        <div class="row-between">
          <div>
            <strong>Interface Zoom</strong>
            <div class="muted-copy">Scale Vela's sidebar, topbar, and panels (${zoomHint}). Page zoom stays separate.</div>
          </div>
          <div class="ui-zoom-stepper" role="group" aria-label="Interface zoom controls">
            <button class="btn-secondary btn-sm" id="th-ui-zoom-out" type="button" aria-label="Zoom out interface" ${uiZoom <= 75 ? "disabled" : ""}>-</button>
            <button class="btn-secondary btn-sm tabular" id="th-ui-zoom-reset" type="button" title="Reset interface zoom to 100%" aria-label="Reset interface zoom">${uiZoom}%</button>
            <button class="btn-secondary btn-sm" id="th-ui-zoom-in" type="button" aria-label="Zoom in interface" ${uiZoom >= 150 ? "disabled" : ""}>+</button>
          </div>
        </div>
      </div>

      <div class="theme-grid">
        ${builtins.map((t) => `
          <button class="theme-preview-card text-left ${cur === t.id ? "active" : ""}" type="button" data-pick-theme="${t.id}">
            <div class="theme-swatch-bar">${t.sw.map((c) => `<span class="${c}"></span>`).join("")}</div>
            <div class="row-between">
              <strong>${t.name}</strong>
              ${cur === t.id ? `<span class="slant-chip active">Active</span>` : ""}
            </div>
            <span class="text-sub-sm">${t.desc}</span>
          </button>`).join("")}
      </div>

      ${customs.length ? `
        <div class="card mt-14">
          <strong class="block-heading">Your Custom Themes</strong>
          ${customs.map((c) => `
            <div class="data-row">
              <div class="row-gap-10">
                <div class="custom-swatch-mini">
                  <span style="background:${esc(c.canvas)};"></span>
                  <span style="background:${esc(c.panel)};"></span>
                  <span style="background:${esc(c.primary)};"></span>
                  <span style="background:${esc(c.accent)};"></span>
                </div>
                <strong>${esc(c.name)}</strong>
              </div>
              <div class="row-nowrap-6">
                <button class="btn-${cur === `custom:${c.id}` ? "primary" : "secondary"}" type="button" data-pick-theme="custom:${esc(c.id)}">${cur === `custom:${c.id}` ? "Active" : "Apply"}</button>
                <button class="btn-secondary btn-danger" type="button" data-del-theme="${esc(c.id)}">Delete</button>
              </div>
            </div>`).join("")}
        </div>` : ""}

      <div class="card mt-14">
        <strong class="block-heading mb-10">Create Custom Theme</strong>
        <div class="grid-3">
          <div><label class="field-label" for="ct-name">Theme Name</label><input id="ct-name" class="field-input" type="text" placeholder="My Theme" /></div>
          <div><label class="field-label" for="ct-canvas">Canvas</label><div class="color-picker-row"><input id="ct-canvas" class="color-input" type="color" value="${esc(defCanvas)}" /><span>Background</span></div></div>
          <div><label class="field-label" for="ct-panel">Panel</label><div class="color-picker-row"><input id="ct-panel" class="color-input" type="color" value="${esc(defPanel)}" /><span>Card surface</span></div></div>
          <div><label class="field-label" for="ct-primary">Primary</label><div class="color-picker-row"><input id="ct-primary" class="color-input" type="color" value="${esc(defPrimary)}" /><span>Active accent</span></div></div>
          <div><label class="field-label" for="ct-accent">Peak Accent</label><div class="color-picker-row"><input id="ct-accent" class="color-input" type="color" value="${esc(defAccent)}" /><span>Secondary mark</span></div></div>
          <div><label class="field-label" for="ct-text">Primary Text</label><div class="color-picker-row"><input id="ct-text" class="color-input" type="color" value="${esc(defText)}" /><span>Ink color</span></div></div>
        </div>
        <div class="mt-12">
          <button class="btn-primary" id="ct-save" type="button">Save & Apply Theme</button>
        </div>
      </div>
    </div>`;
}

function renderExtensionsContent() {
  const isWin = isWinHost();
  const isMac = isMacHost();
  const curated = [
    { name: "uBlock Origin", store: "firefox", ref: "ublock-origin", desc: "Full MV2 ad & tracker blocker on Gecko." },
    { name: "Dark Reader", store: "chrome", ref: "eimadpbcbfnmbkopoojfekhnkhdbieeh", desc: "Adaptive dark themes on Chrome Core." },
    { name: "Bitwarden", store: "chrome", ref: "nngceckbapebfimnlniiiahkandclblb", desc: "Open-source password manager." },
    { name: "Privacy Badger", store: "firefox", ref: "privacy-badger17", desc: "Automatic tracker learning on Gecko." },
  ].filter((c) => isWin || c.store !== "chrome");
  const userscriptsCard = `
      <div class="card">
        <strong class="block-heading">Userscripts &amp; CSS Boosts</strong>
        <p class="muted-copy mb-8">Runs natively inside ${esc(primaryCoreLabel(false))} and Gecko on every platform. Pick a 1-click preset or write your own JS/CSS boost.</p>
        <div class="boost-preset-grid">
          ${BOOST_PRESETS.map((bp, idx) => `
            <div class="all-tab-card ext-curated-card">
              <div class="row-between w-full"><strong>${esc(bp.name)}</strong><span class="pill-tag">boost</span></div>
              <div class="muted-copy">${esc(bp.desc)}</div>
              <button class="btn-secondary btn-sm" type="button" data-boost-preset="${idx}">${icon("boost")}<span>Add Preset</span></button>
            </div>`).join("")}
        </div>
        <div class="grid-2 mt-12">
          <div><label class="field-label" for="us-name">Name</label><input id="us-name" class="field-input" type="text" placeholder="Clean Reader CSS" /></div>
          <div><label class="field-label" for="us-pat">URL Match Pattern</label><input id="us-pat" class="field-input" type="text" placeholder="*.example.com or *" /></div>
        </div>
        <div class="grid-2 mt-8">
          <div><label class="field-label" for="us-css">Custom CSS</label><textarea id="us-css" class="field-input" rows="3" placeholder="body { max-width: 900px; }"></textarea></div>
          <div><label class="field-label" for="us-js">Custom JS</label><textarea id="us-js" class="field-input" rows="3" placeholder="// runs on matching pages"></textarea></div>
        </div>
        <div class="mt-8"><button class="btn-primary" id="us-save-btn" type="button">Save Userscript</button></div>
      </div>`;
  return `
    <div data-search-group="extensions">
      <h2 class="settings-pane-title">Extensions</h2>
      <div class="ov-sub">${isWin ? "Install from Chrome Web Store or Gecko Add-ons (.xpi), load local folders/.xpi files, or write custom JS/CSS boosts. Uses the Mozilla Firefox browser." : `Run native Userscripts & CSS Boosts inside ${esc(primaryCoreLabel(false))}, or install Gecko .xpi add-ons. Uses the Mozilla Firefox browser.`}</div>
      ${extBusy ? `<div class="loading-bar" aria-label="Installing extension"></div>` : ""}
      ${feedbackMsg ? `<div class="ok-box mb-12">${esc(feedbackMsg)}</div>` : ""}
      ${extError ? `<div class="err-box mb-12">${esc(extError)}</div>` : ""}
      ${!isWin ? `<div class="ext-note-box"><strong>${isMac ? "macOS WebKit Note" : "Linux WebKitGTK Note"}:</strong> ${isMac ? "Chrome Web Store and unpacked Chrome extension folders require WKWebExtension (macOS 15.4+ Objective-C/Swift API), which is not exposed in wry 0.58.2. Use Userscripts & CSS Boosts below (or Gecko .xpi add-ons)." : "Chrome Web Store and unpacked Chrome folders hot-load on Windows WebView2 only. Use Userscripts & CSS Boosts below or Gecko .xpi add-ons."}</div>` : ""}
      ${!isWin ? userscriptsCard : ""}

      <div class="card">
        <strong class="card-title">${isWin ? "1-Click Store Install" : "Gecko Add-ons Store"}</strong>
        <p class="muted-copy mb-8">${isWin ? "Paste any Chrome Web Store URL / 32-character ID or Gecko add-on URL / slug. Uses the Mozilla Firefox browser." : "Paste an add-on URL or slug to install into Gecko. Uses the Mozilla Firefox browser."}</p>
        <div class="row-gap">
          <input id="ext-store-url" class="field-input flex-field-wide" type="text" placeholder="${isWin ? "https://chromewebstore.google.com/detail/... or ublock-origin" : "ublock-origin or addons.mozilla.org/..."}" aria-label="Extension store URL or ID" />
          ${isWin ? `<button class="btn-primary" id="ext-store-chrome-btn" type="button" ${extBusy ? "disabled" : ""}>${icon("chrome")}<span>Install Chrome</span></button>` : ""}
          <button class="btn-secondary" id="ext-store-ff-btn" type="button" ${extBusy ? "disabled" : ""}>${icon("gecko")}<span>Install for Gecko</span></button>
        </div>
        <div class="all-tabs-grid mt-12">
          ${curated.map((c) => {
            const cDisabled = extBusy;
            const badge = c.store === "firefox" ? "gecko" : c.store;
            return `
            <div class="all-tab-card ext-curated-card">
              <div class="row-between w-full">
                <strong>${esc(c.name)}</strong>
                <span class="pill-tag ${esc(c.store)}">${esc(badge)}</span>
              </div>
              <div class="muted-copy">${esc(c.desc)}</div>
              <button class="btn-secondary" type="button" data-curated-store="${esc(c.store)}" data-curated-ref="${esc(c.ref)}" ${cDisabled ? "disabled" : ""}>${icon("download")}<span>Install</span></button>
            </div>`;
          }).join("")}
        </div>
      </div>

      <div class="${isWin ? "grid-2" : ""}">
        ${isWin ? `<div class="card">
          <strong class="block-heading mb-6">Install Chrome Unpacked Extension</strong>
          <p class="text-sub-sm mb-8">Point to a folder containing manifest.json. Hot-loads into WebView2 Chrome Core.</p>
          <div class="row-gap">
            <input id="ext-chrome-path" class="field-input flex-field" type="text" placeholder="C:\\path\\to\\extension-folder" aria-label="Chrome unpacked extension folder path" />
            <button class="btn-secondary" type="button" data-pick-target="ext-chrome-path" data-pick-folder="1" data-pick-title="Choose extension folder">Browse...</button>
          </div>
          <div class="mt-8"><button class="btn-secondary" id="ext-chrome-btn" type="button">${icon("chrome")}<span>Install Folder</span></button></div>
        </div>` : ""}
        <div class="card">
          <strong class="block-heading mb-6">Gecko Extension (.xpi)</strong>
          <p class="text-sub-sm mb-8">Copied into your Gecko profile and loaded live via BiDi when Gecko is active. Uses the Mozilla Firefox browser.</p>
          <div class="row-gap">
            <input id="ext-ff-path" class="field-input flex-field" type="text" placeholder="${isWin ? "C:\\path\\to\\addon.xpi" : isMac ? "/Users/you/Downloads/addon.xpi" : "/home/you/addon.xpi"}" aria-label="Gecko XPI add-on file path" />
            <button class="btn-secondary" type="button" data-pick-target="ext-ff-path" data-pick-folder="0" data-pick-title="Choose Gecko .xpi file">Browse...</button>
          </div>
          <div class="mt-8"><button class="btn-secondary" id="ext-ff-btn" type="button">${icon("gecko")}<span>Install .xpi for Gecko</span></button></div>
        </div>
      </div>

      ${isWin ? userscriptsCard : ""}

      <div class="card">
        <strong class="block-heading">Installed Extensions (${extItems.length})</strong>
        ${!extDataLoaded
          ? `<div class="empty-copy">Loading installed extensions...</div>`
          : extItems.length === 0
            ? `<div class="empty-copy">No extensions installed yet. Add a folder, .xpi, or import from an old browser.</div>`
            : extItems.map((x) => `
              <div class="data-row">
                <div>
                  <div class="text-bold">${esc(x.name)} <span class="pill-tag ${esc(x.browser_engine)}">${esc(x.browser_engine)}</span></div>
                  <div class="text-sub-sm">v${esc(x.version)} : ${esc(x.source_browser)}</div>
                </div>
                <div class="row-nowrap-6">
                  <button class="btn-secondary" type="button" data-ext-toggle="${esc(x.id)}" data-ext-next="${x.enabled ? "0" : "1"}">${x.enabled ? "Enabled" : "Disabled"}</button>
                  <button class="btn-secondary btn-danger" type="button" data-ext-del="${esc(x.id)}">Remove</button>
                </div>
              </div>`).join("")}
      </div>

      <div class="card">
        <strong class="block-heading">Custom Userscripts (${userScripts.length})</strong>
        ${userScripts.length === 0
          ? `<div class="empty-copy">No custom userscripts saved yet.</div>`
          : userScripts.map((u) => `
              <div class="data-row">
                <div><div class="text-bold">${esc(u.name)}</div><div class="text-sub-sm">Match: ${esc(u.match_pattern)}</div></div>
                <div class="row-nowrap-6">
                  <button class="btn-secondary" type="button" data-us-toggle="${esc(u.id)}" data-us-next="${u.enabled ? "0" : "1"}">${u.enabled ? "On" : "Off"}</button>
                  <button class="btn-secondary btn-danger" type="button" data-us-del="${esc(u.id)}">Delete</button>
                </div>
              </div>`).join("")}
      </div>
    </div>`;
}

function renderMigrate() {
  const c = previewData?.counts;
  return `
    <div class="animate-in">
      <h1 class="ov-title">Import Data</h1>
      <div class="ov-sub">Shadow-copies open browser profiles safely without locking them. Includes pre-import backup and 1-click Undo.</div>
      ${migBusy ? `<div class="loading-bar" aria-label="Scanning or importing browser profile"></div>` : ""}
      <div class="card">
        <div class="row-between mb-10">
          <strong>Detected Old Browsers</strong>
          <div class="row-nowrap-6">
            <button class="btn-secondary" id="mig-scan" type="button">${icon("reload")}<span>Rescan</span></button>
            ${state?.can_undo_migration ? `<button class="btn-secondary" id="mig-undo" type="button">Undo Last Import</button>` : ""}
          </div>
        </div>
        ${detectedProfiles.length === 0
          ? `<div class="empty-copy mt-10 mb-10">No auto-detected profiles yet. Click Rescan or enter a custom profile folder below.</div>`
          : detectedProfiles.map((p) => `
              <button type="button" class="profile-card ${selectedProfile?.profile_path === p.profile_path ? "selected" : ""}" data-prof="${esc(p.profile_path)}">
                <div>
                  <div class="text-bold">${esc(p.browser_name)} <span class="pill-tag">${esc(p.profile_name)}</span> ${p.has_arc_sidebar ? `<span class="pill-tag chrome">Arc Spaces</span>` : ""}</div>
                  <div class="muted-copy mt-2">${esc(p.profile_path)}</div>
                </div>
                <span class="pill-tag">${esc(p.engine_family)}</span>
              </button>`).join("")}
        <div class="row-gap-8 mt-10">
          <input class="field-input flex-field-wide" id="mig-custom-path" type="text" placeholder="Custom profile folder (Chrome, Edge, Arc, Firefox, Safari)" aria-label="Custom browser profile folder path" />
          <button class="btn-secondary" id="mig-preview-custom" type="button">Preview</button>
        </div>
      </div>

      ${previewData ? `
        <div class="card">
          <div class="text-bold mb-8">Preview: ${esc(previewData.browser_name)}</div>
          <div class="grid-3">
            <div class="stat-card"><div class="stat-label">Bookmarks / Spaces</div><div class="stat-val tabular">${c.bookmarks} / ${c.spaces}</div></div>
            <div class="stat-card"><div class="stat-label">History / Tabs</div><div class="stat-val tabular">${c.history} / ${c.open_tabs}</div></div>
            <div class="stat-card"><div class="stat-label">Cookies / Logins</div><div class="stat-val tabular">${c.cookies} / ${c.passwords}</div></div>
          </div>
          <div class="chk-grid">
            <label class="chk-row"><input type="checkbox" id="opt-bm" checked /> Bookmarks, Folders & Arc Spaces</label>
            <label class="chk-row"><input type="checkbox" id="opt-hist" checked /> History & Visit Counts</label>
            <label class="chk-row"><input type="checkbox" id="opt-tabs" checked /> Open Tabs (0 MB hibernated)</label>
            <label class="chk-row"><input type="checkbox" id="opt-cookies" checked /> Cookies (both cores)</label>
            <label class="chk-row"><input type="checkbox" id="opt-pw" checked /> Saved Passwords (encrypted)</label>
            <label class="chk-row"><input type="checkbox" id="opt-ext" checked /> Extensions Inventory (+ .xpi)</label>
            <label class="chk-row"><input type="checkbox" id="opt-search" checked /> Search Engine Bangs</label>
            <label class="chk-row"><input type="checkbox" id="opt-perm" checked /> Site Permissions</label>
          </div>
          ${(previewData.warnings || []).map((w) => `<div class="warn-box">${esc(w)}</div>`).join("")}
          <div class="mt-12"><button class="btn-primary" id="mig-run" type="button">${icon("migrate")}<span>Import Selected Data</span></button></div>
        </div>` : ""}

      <div class="card">
        <div class="text-bold mb-8">Universal File Import</div>
        <div class="row-gap-8">
          <input class="field-input flex-field-wide" id="mig-file-path" type="text" placeholder="Path to bookmarks.html, passwords.csv, or cookies.txt" aria-label="Universal import file path" />
          <button class="btn-secondary" type="button" data-pick-target="mig-file-path" data-pick-folder="0" data-pick-title="Choose browser export file">Browse...</button>
          ${glassSelectHtml({
            id: "mig-file-kind",
            value: "bookmarks_html",
            options: [
              { value: "bookmarks_html", label: "bookmarks.html" },
              { value: "passwords_csv", label: "passwords.csv" },
              { value: "cookies_txt", label: "cookies.txt" },
            ],
            ariaLabel: "Import file format",
            className: "field-w-md",
          })}
          <button class="btn-secondary" id="mig-file-btn" type="button">Import File</button>
        </div>
      </div>

      ${migrationResult ? `
        <div class="ok-box">
          <strong>Migration Complete.</strong> Imported ${migrationResult.imported.bookmarks} bookmarks, ${migrationResult.imported.spaces} spaces, ${migrationResult.imported.history} history entries, ${migrationResult.imported.open_tabs} hibernated tabs, ${migrationResult.imported.cookies} cookies, ${migrationResult.imported.passwords} logins, ${migrationResult.imported.extensions} extensions.
          ${migrationResult.backup_created ? " Pre-import backup saved for Undo." : ""}
        </div>` : ""}
    </div>`;
}

function renderRamContent() {
  const ram = state?.ram || {};
  const s = state?.settings || {};
  const ffActive = Boolean(ram.firefox_running && Number(ram.firefox_ram_mb || 0) > 0);
  const pFull = primaryCoreLabel(false);
  const pAvail = ram.primary_ram_available !== false;
  const peak = Math.max(Number(state?.ram_peak_mb ?? ram.peak_ram_mb ?? ram.total_ram_mb ?? 0), 1);
  const cur = Number(ram.total_ram_mb || 0);
  const reclaimed = Math.max(0, peak - cur);
  const curPct = Math.max(4, Math.min(100, Math.round((cur / peak) * 100)));
  const recPct = Math.max(0, Math.min(100 - curPct, Math.round((reclaimed / peak) * 100)));
  return `
    <div data-search-group="ram memory gecko">
      <h2 class="settings-pane-title">Memory</h2>
      <div class="ov-sub">Inactive tabs sleep automatically to keep your laptop fast and quiet. Gecko uses 0 MB until you open a Gecko tab.</div>
      <div class="grid-3">
        <div class="stat-card"><div class="stat-label">App Shell</div><div class="stat-val tabular">${Number(ram.host_ram_mb || 0).toFixed(1)}<span class="unit">MB</span></div></div>
        <div class="stat-card"><div class="stat-label">${esc(pFull)} (${ram.chrome_process_count || 0})</div><div class="stat-val tabular">${pAvail ? `${Number(ram.chrome_ram_mb || 0).toFixed(1)}<span class="unit">MB</span>` : `<span class="unit">Not available</span>`}</div></div>
        <div class="stat-card"><div class="stat-label">Gecko (${ram.firefox_process_count || 0})</div><div class="stat-val ${ffActive ? "peak" : ""} tabular">${ffActive ? Number(ram.firefox_ram_mb).toFixed(1) : "0.0"}<span class="unit">MB</span></div></div>
      </div>
      <div class="card mt-12">
        <div class="row-between mb-10">
          <div>
            <strong>Session Peak vs Current</strong>
            <div class="muted-copy">Live memory saved by sleeping background tabs this session.</div>
          </div>
          <div class="row-gap tabular">
            <span class="pill-tag">Peak ${peak.toFixed(1)} MB</span>
            <span class="pill-tag chrome">Reclaimed ${reclaimed.toFixed(1)} MB</span>
          </div>
        </div>
        <div class="ram-bar ram-bar-lg" role="presentation">
          <div class="ram-seg-current" style="width:${curPct}%"></div>
          <div class="ram-seg-reclaimed" style="width:${recPct}%"></div>
        </div>
      </div>
      <div class="card mt-14">
        <div class="row-between">
          <div>
            <strong>Memory Preset</strong>
            <div class="text-sub">Active: ${esc(s.preset || "ultra-low")}, target ${s.max_total_ram_mb || 550} MB (evicts idle background tabs), sleep after ${s.soft_sleep_sec || 30}s, hibernate after ${s.deep_hibernate_sec || 120}s</div>
          </div>
          <div class="slant-pair" role="group" aria-label="Memory preset">
            <button class="slant-chip ${s.preset === "ultra-low" ? "active" : ""}" data-preset="ultra-low" type="button">Ultra-Low</button>
            <button class="slant-chip ${s.preset === "balanced" ? "active" : ""}" data-preset="balanced" type="button">Balanced</button>
            <button class="slant-chip ${s.preset === "performance" ? "active" : ""}" data-preset="performance" type="button">Performance</button>
          </div>
        </div>
        <div class="slant-pair mt-14">
          <button class="slant-btn-secondary" id="ram-trim-all" type="button">${icon("ramTrim")}<span>Hibernate Idle & Trim Now</span></button>
          <button class="btn-secondary" id="ram-sleep-stale" type="button">${icon("sleep")}<span>Sleep Idle (&gt;10m)</span></button>
          <button class="btn-secondary" id="ram-unload-ff" type="button">${icon("gecko")}<span>Unload Gecko (0 MB)</span></button>
        </div>
      </div>
      <div class="card">
        <strong class="block-heading">Tabs (${ram.awake_tabs || 0} awake, ${ram.suspended_tabs || 0} resting, ${ram.hibernated_tabs || 0} hibernated)</strong>
        ${(state?.tabs || []).map((t) => {
          const ageMin = Math.max(0, Math.floor((Date.now() - Number(t.last_active_ms || Date.now())) / 60000));
          const ageLbl = t.id === state?.active_tab_id ? "Active now" : ageMin >= 60 ? `Idle ${Math.floor(ageMin / 60)}h` : `Idle ${ageMin}m`;
          return `
          <div class="data-row">
            <div class="flex-fill-min"><div class="truncate-title">${esc(displayTitle(t.title, t.url))}</div><div class="truncate-sub">${esc(t.url)} : ${ageLbl}</div></div>
            <div class="ram-tab-badges">
              <span class="pill-tag ${esc(t.engine)}">${esc(engineDisplay(t.engine))}</span>
              <span class="pill-tag">${esc(t.sleep_state)}</span>
            </div>
            <div class="row-gap">
              <button class="btn-secondary" data-ram-switch="${esc(t.id)}" type="button">Switch</button>
              ${t.sleep_state !== "hibernated" ? `<button class="btn-secondary" data-ram-sleep="${esc(t.id)}" type="button">Sleep</button>` : `<button class="btn-secondary" data-ram-wake="${esc(t.id)}" type="button">Wake</button>`}
            </div>
          </div>`;
        }).join("")}
      </div>
    </div>`;
}

function renderVault() {
  return `
    <div class="animate-in">
      <h1 class="ov-title">Password Vault</h1>
      <div class="ov-sub">Encrypted at rest (${state?.os_name === "Windows" ? "Windows DPAPI + AES-256-GCM" : "0600 key + AES-256-GCM"}). Plaintext passwords are never logged.</div>
      ${feedbackMsg ? `<div class="ok-box mb-12">${esc(feedbackMsg)}</div>` : ""}
      <div class="card">
        <strong class="block-heading mb-10">Add Login</strong>
        <div class="grid-3">
          <div><label class="field-label" for="v-origin">Website URL</label><input id="v-origin" class="field-input" type="text" placeholder="https://example.com" /></div>
          <div><label class="field-label" for="v-user">Username / Email</label><input id="v-user" class="field-input" type="text" placeholder="you@example.com" /></div>
          <div><label class="field-label" for="v-pass">Password</label><input id="v-pass" class="field-input" type="password" placeholder="Enter password" /></div>
        </div>
        <div class="mt-10">
          <button class="btn-primary" id="v-save" type="button">${icon("lock")}<span>Save Encrypted Login</span></button>
        </div>
      </div>
      <div class="card">
        <strong class="block-heading">Saved Logins (${vaultItems.length})</strong>
        ${vaultItems.length === 0
          ? `<div class="empty-copy">No saved logins yet. Add one above or import from your old browser.</div>`
          : vaultItems.map((l) => `
              <div class="data-row">
                <div class="flex-fill-min"><div class="truncate-title bold">${esc(l.origin_url)}</div><div class="truncate-sub">${esc(l.username)}</div></div>
                <span class="pill-tag">${esc(l.source_browser || "Vela")}</span>
                <button class="btn-secondary" type="button" data-vault-copy="${esc(l.id)}">${icon("copy")}<span>Copy</span></button>
                <button class="btn-secondary btn-danger" type="button" data-vault-del="${esc(l.id)}" aria-label="Delete login">${icon("trash")}</button>
              </div>`).join("")}
      </div>
    </div>`;
}

function renderHistory() {
  return `
    <div class="animate-in">
      <h1 class="ov-title">History & Archive</h1>
      <div class="ov-sub">Auto-archived Today tabs, browsing history, and bookmarks across both cores. Click any item to open it.</div>
      <div class="card">
        <div class="row-between mb-8">
          <label class="field-label mb-0" for="hist-search">Filter History &amp; Bookmarks</label>
          <div class="row-gap">
            <button class="btn-secondary btn-sm" id="hist-export-bm" type="button">${icon("exportBox")}<span>Export Bookmarks (.html)</span></button>
            <button class="btn-secondary btn-sm" id="hist-export-csv" type="button">${icon("exportBox")}<span>Export History (.csv)</span></button>
          </div>
        </div>
        <input id="hist-search" class="field-input" type="search" value="${esc(histFilter)}" placeholder="Search by title or URL..." />
      </div>
      <div class="card">
        <div class="row-between mb-8">
          <strong>Archived Tabs (${archivedItems.length})</strong>
          ${archivedItems.length ? `<button class="btn-secondary" id="hist-clear-arch" type="button">Clear Archive</button>` : ""}
        </div>
        ${archivedItems.length === 0
          ? `<div class="empty-copy">No archived tabs yet.</div>`
          : archivedItems.slice(0, 40).map((a) => `
              <div class="data-row">
                <div class="flex-fill-min"><div class="truncate-title">${esc(a.title)}</div><div class="truncate-sub">${esc(a.url)}</div></div>
                <span class="pill-tag">${esc(a.reason)}</span>
                <button class="btn-secondary" data-arch-restore="${esc(a.id)}" type="button">Restore</button>
              </div>`).join("")}
      </div>
      <div class="card">
        <strong class="block-heading">Recent History (${historyItems.length})</strong>
        ${historyItems.length === 0
          ? `<div class="empty-copy">No browsing history matches.</div>`
          : historyItems.slice(0, 40).map((h) => `
              <button class="data-row clickable" type="button" data-open-url="${esc(h.url)}">
                <div class="flex-fill-min"><div class="truncate-title">${esc(displayTitle(h.title, h.url))}</div><div class="truncate-sub">${esc(h.url)}</div></div>
                <span class="pill-tag tabular">${h.visit_count}x</span>
              </button>`).join("")}
      </div>
      <div class="card">
        <strong class="block-heading">Bookmarks (${bookmarkItems.length})</strong>
        ${bookmarkItems.length === 0
          ? `<div class="empty-copy">No bookmarks match.</div>`
          : bookmarkItems.slice(0, 40).map((b) => `
              <div class="data-row">
                <button class="clickable flex-fill-min text-left" type="button" data-open-url="${esc(b.url)}">
                  <div class="truncate-title">${esc(b.title)}</div>
                  <div class="truncate-sub">${esc(b.url)}</div>
                </button>
                <span class="pill-tag">${esc(b.folder_path || "Root")}</span>
                <button class="btn-secondary btn-danger" type="button" data-bm-del="${esc(b.id)}" aria-label="Delete bookmark ${esc(b.title)}">Remove</button>
              </div>`).join("")}
      </div>
    </div>`;
}

function renderSettingsCoreSections() {
  const s = state?.settings || {};
  const isMac = isMacHost();
  const isWin = isWinHost();
  const gs = state?.gecko_setup || {};
  const canRemoveGecko = gs.source === "managed" && gs.state !== "removed";
  const geckoRemoved = gs.state === "removed" || Boolean(gs.user_removed);
  const geckoNeedsRetry = ["paused_metered", "offline", "paused_disk", "error"].includes(gs.state);
  const showWindowNoticeDismiss = Boolean(gs.separate_window_platform && !gs.window_notice_shown && state?.ram?.firefox_running);
  const updInst = updateInstall || { state: "idle" };
  const updInstState = String(updInst.state || "idle");
  const updActive = ["downloading", "verifying", "installing", "restarting"].includes(updInstState);
  const updShowInstMsg = ["downloading", "verifying", "installing", "restarting", "ready_manual", "error"].includes(updInstState);
  const updPct = Math.max(0, Math.min(100, Math.round(Number(updInst.progress_pct || 0))));
  const updDoneBytes = Number(updInst.downloaded_bytes || 0);
  const updTotalBytes = Number(updInst.total_bytes || updateStatus?.asset_size || 0);
  const updDoneStr = formatFileSize(updDoneBytes) || "0 MB";
  const updTotalStr = updTotalBytes > 0 ? formatFileSize(updTotalBytes) : "";
  const updSizeLine = updTotalStr ? `${updDoneStr} / ${updTotalStr}` : (updDoneBytes > 0 ? updDoneStr : "");
  const updAssetSizeNote = !updShowInstMsg && updateStatus?.asset_size ? ` (${formatFileSize(updateStatus.asset_size)})` : "";
  const updStatusText = updShowInstMsg
    ? (updInstState === "error" ? (updInst.error_message || updInst.message || "Update failed.") : (updInst.message || "Updating..."))
    : `${updateStatus?.message || "Scan against GitHub Releases (zero telemetry)."}${updAssetSizeNote}`;
  const updCanInstall = updateStatus?.status === "update_available" && Boolean(updateStatus?.asset_url) && !updActive;
  const updInstallLabel = updInstState === "error"
    ? "Retry Download & Install"
    : `Download & Install${updateStatus?.latest_version ? ` ${updateStatus.latest_version}` : ""}`;
  const pFull = primaryCoreLabel(false);
  const pShort = primaryCoreLabel(true);
  const modKey = isMac ? "⌘" : "Ctrl";
  const uiZoom = Number(s.ui_zoom_pct || 100);
  const zoomHint = isMac ? "⌘+⌥+- / + / 0" : "Ctrl+Alt+- / + / 0";
  const primaryEngineLine = isMac
    ? "Primary Engine: Native WebKit (Ready)."
    : isWin
      ? `Chrome Core: ${state?.chrome_available ? "Ready" : "Not detected"}.`
      : "Primary Engine: WebKitGTK (Ready).";
  const nativeGlass = Boolean(state?.supports_native_glass);
  const routes = state?.domain_routes || [];
  const spaces = state?.spaces || [];
  const allowlist = state?.adblock_allowlist || [];
  const sitePerms = state?.site_permissions || [];
  const mcpPort = s.mcp_port || 3847;
  const curMat = s.window_material || (isWin || isMac ? "mica" : "solid");
  const matVal = !isWin && !isMac ? "solid" : curMat;
  const matSelectOpts = isMac
    ? [
        { value: "mica", label: "Under Window" },
        { value: "mica-alt", label: "Sidebar" },
        { value: "acrylic", label: "Frosted" },
        { value: "solid", label: "Solid" },
      ]
    : (!isWin
      ? [{ value: "solid", label: "Solid" }]
      : [
          { value: "mica", label: "Mica" },
          { value: "mica-alt", label: "Mica Alt" },
          { value: "acrylic", label: "Acrylic" },
          { value: "solid", label: "Solid" },
        ]);
  const dlDir = s.download_dir || "System Downloads folder";
  const scQ = shortcutSearch.trim().toLowerCase();
  const visibleShortcuts = ALL_SHORTCUTS.filter(([act, lbl, def]) =>
    !scQ || act.toLowerCase().includes(scQ) || lbl.toLowerCase().includes(scQ) || def.toLowerCase().includes(scQ)
  );
  return `
        <div class="ov-sub">Platform: ${esc(state?.os_name || "Desktop")}. ${primaryEngineLine} Gecko: ${esc(geckoStatusSummary(gs))}.</div>
        <section class="card" id="set-sec-general">
          <div class="section-label-plain">General &amp; Appearance</div>
          <div class="data-row">
            <div><strong>On Startup</strong><div class="muted-copy">Choose what Vela opens when you relaunch the browser.</div></div>
            ${glassSelectHtml({
              id: "set-startup",
              value: s.startup_behavior === "restore" ? "restore" : "home",
              options: [
                { value: "home", label: "Open Start Page" },
                { value: "restore", label: "Continue Where You Left Off" },
              ],
              ariaLabel: "Startup behavior",
              className: "field-w-lg",
            })}
          </div>
          <div class="data-row">
            <div>
              <strong>Browser Core</strong>
              <div class="muted-copy">Choose the engine used for new tabs (${pFull} or Gecko). Uses the Mozilla Firefox browser.</div>
              ${gs.update_pending_version ? `<div class="muted-copy mt-4" id="set-gecko-pending">Security update v${esc(gs.update_pending_version)} applies next time Gecko starts.</div>` : ""}
              ${gs.state === "paused_metered" ? `<div class="muted-copy mt-4">Setup paused on metered connection.</div>` : ""}
              ${(gs.state === "error" || gs.state === "offline" || gs.state === "paused_disk") && gs.error_message ? `<div class="muted-copy mt-4">${esc(gs.error_message)}</div>` : ""}
            </div>
            <div class="row-gap">
              <button class="slant-chip ${(s.default_engine || "chrome") === "chrome" ? "active" : ""}" id="set-core-chrome" type="button" aria-pressed="${(s.default_engine || "chrome") === "chrome"}">${icon(primaryEngineIconOverlay())}<span>${esc(pShort)}</span></button>
              <button class="slant-chip ${(s.default_engine || "chrome") === "firefox" ? "peak" : ""}" id="set-core-firefox" type="button" aria-pressed="${(s.default_engine || "chrome") === "firefox"}">${icon("gecko")}<span>Gecko</span></button>
              ${geckoRemoved ? `<button class="btn-secondary btn-sm" id="set-gecko-retry" type="button" data-override-metered="0">Set up Gecko</button>` : (geckoNeedsRetry ? `<button class="btn-secondary btn-sm" id="set-gecko-retry" type="button" data-override-metered="${gs.state === "paused_metered" ? "1" : "0"}">Retry</button>` : "")}
              ${gs.source === "managed" && gs.state === "ready" ? `<button class="btn-secondary btn-sm" id="set-gecko-check-update" type="button">Check update</button>` : ""}
              ${canRemoveGecko ? `<button class="btn-secondary btn-sm btn-danger" id="set-gecko-remove" type="button">Remove Vela's Gecko Copy</button>` : ""}
            </div>
          </div>
          <div class="data-row">
            <div><strong>Window Material</strong><div class="muted-copy">${nativeGlass ? (isMac ? "Switch native macOS vibrancy translucency for Sheer Glass themes." : "Switch native Windows 11 DWM backdrop translucency for Sheer Glass themes.") : (isMac ? "Surface style for Sheer Glass themes on macOS." : "Surface style for Sheer Glass themes.")}</div></div>
            ${glassSelectHtml({
              id: "set-window-material",
              value: matVal,
              options: matSelectOpts,
              ariaLabel: "Window surface material",
              className: "field-w-md",
            })}
          </div>
          <div class="data-row">
            <div><strong>Interface Zoom</strong><div class="muted-copy">Scale Vela's sidebar, topbar, and panels (${zoomHint}). Page zoom stays separate.</div></div>
            <div class="ui-zoom-stepper" role="group" aria-label="Interface zoom controls">
              <button class="btn-secondary btn-sm" id="set-ui-zoom-out" type="button" aria-label="Zoom out interface" ${uiZoom <= 75 ? "disabled" : ""}>-</button>
              <button class="btn-secondary btn-sm tabular" id="set-ui-zoom-reset" type="button" title="Reset interface zoom to 100%" aria-label="Reset interface zoom">${uiZoom}%</button>
              <button class="btn-secondary btn-sm" id="set-ui-zoom-in" type="button" aria-label="Zoom in interface" ${uiZoom >= 150 ? "disabled" : ""}>+</button>
            </div>
          </div>
          <div class="data-row">
            <div><strong>Default Page Zoom</strong><div class="muted-copy">Starting zoom percentage applied to websites without a custom per-site zoom.</div></div>
            ${glassSelectHtml({
              id: "set-default-page-zoom",
              value: String(s.default_page_zoom_pct || 100),
              options: [75, 90, 100, 110, 125, 150, 175, 200].map((z) => ({ value: String(z), label: `${z}%` })),
              ariaLabel: "Default page zoom",
              className: "field-w-sm",
            })}
          </div>
          <div class="data-row">
            <div><strong>Address Bar Placement</strong><div class="muted-copy">Single clean address surface with zero duplication.</div></div>
            ${glassSelectHtml({
              id: "set-url-loc",
              value: s.url_bar_location === "sidebar" ? "sidebar" : "topbar",
              options: [
                { value: "topbar", label: "Top Bar" },
                { value: "sidebar", label: "Sidebar" },
              ],
              ariaLabel: "Address bar placement",
              className: "field-w-md",
            })}
          </div>
          <div class="data-row">
            <div><strong>Keep Window on Top</strong><div class="muted-copy">Float Vela above other windows while you work${isMac ? " (Window menu)" : isWin ? " (Ctrl+Alt+T)" : ""}.</div></div>
            ${switchHtml("set-always-on-top", Boolean(state?.always_on_top), "Keep window on top")}
          </div>
          <div class="data-row">
            <div><strong>Default Browser &amp; External Links</strong><div class="muted-copy">Register Vela so links clicked in ${isMac ? "Mail, Messages, Slack, or VS Code" : "Slack, Discord, VS Code, or email"} open inside your existing window.</div></div>
            <button class="btn-${state?.default_browser_registered ? "secondary" : "primary"}" id="set-default-browser" type="button">${state?.default_browser_registered ? "Registered (Open Default Apps)" : "Register & Set Default"}</button>
          </div>
          <div class="data-row">
            <div><strong>Open External Links in Mini Window</strong><div class="muted-copy">Show links opened from other apps in a compact floating Mini Window first.</div></div>
            ${switchHtml("set-external-mini", Boolean(s.external_links_mini), "Open external links in mini window")}
          </div>
          <div class="data-row">
            <div><strong>Email Links (mailto:)</strong><div class="muted-copy">Choose which mail app or webmail opens when clicking email links.</div></div>
            ${glassSelectHtml({
              id: "set-mailto",
              value: s.mailto_handler || "system",
              options: [
                { value: "system", label: "System Mail App" },
                { value: "gmail", label: "Gmail (Web)" },
                { value: "outlook", label: "Outlook (Web)" },
                { value: "fastmail", label: "Fastmail (Web)" },
                { value: "proton", label: "Proton Mail (Web)" },
              ],
              ariaLabel: "Email link handler",
              className: "field-w-md",
            })}
          </div>
          <div class="data-row">
            <div class="flex-fill-min"><strong>Download Folder</strong><div class="truncate-sub">${esc(dlDir)}</div></div>
            <div class="row-gap">
              <button class="btn-secondary btn-sm" id="set-dl-pick" type="button">Choose Folder...</button>
              ${s.download_dir ? `<button class="btn-secondary btn-sm" id="set-dl-reset" type="button">Reset</button>` : ""}
            </div>
          </div>
          <div class="data-row">
            <div><strong>Ask where to save each file</strong><div class="muted-copy">Prompt for destination before saving each download.</div></div>
            ${switchHtml("set-ask-download", Boolean(s.ask_download_location), "Ask where to save each file")}
          </div>
          <div class="data-row">
            <div><strong>Page Translation</strong><div class="muted-copy">${isMac ? "On-device Translation requires Apple's Swift Translation framework (macOS 15+) and is not exposed inside wry WebKit views." : "Use a Userscript or web translator bookmarklet on desktop WebView engines."}</div></div>
            <span class="pill-tag">Not available</span>
          </div>
        </section>

        <section class="card" id="set-sec-tabs">
          <div class="section-label-plain">Tabs &amp; Browsing</div>
          <div class="data-row">
            <div><strong>Switch Active Tab Core</strong><div class="text-sub-sm">Moves the currently open tab between ${pFull} and Gecko with cookies carried over.</div></div>
            <button class="btn-secondary" id="set-switch-active-core" type="button">Switch Active Tab</button>
          </div>
          <div class="data-row">
            <div><strong>Media Auto-Play</strong><div class="text-sub-sm">Control whether websites can auto-play audio and video automatically.</div></div>
            ${glassSelectHtml({
              id: "set-autoplay",
              value: s.autoplay_policy || "allow",
              options: [
                { value: "allow", label: "Allow" },
                { value: "muted", label: "Mute Automatically" },
                { value: "block", label: "Block Auto-Play" },
              ],
              ariaLabel: "Media autoplay policy",
              className: "field-w-md",
            })}
          </div>
          <div class="data-row">
            <div><strong>Float Video on Tab Switch (PiP)</strong><div class="muted-copy">Automatically pop playing video into Picture-in-Picture when you leave its tab.</div></div>
            ${switchHtml("set-auto-pip", Boolean(s.auto_pip_on_tab_switch), "Auto Picture-in-Picture on tab switch")}
          </div>
          <div class="data-row">
            <div><strong>Auto-Archive Today Tabs</strong><div class="text-sub-sm">Moves stale unpinned tabs into History Pocket. Pinned tabs stay intact.</div></div>
            ${glassSelectHtml({
              id: "set-archive",
              value: String(s.auto_archive_hours ?? 12),
              options: [
                { value: "0", label: "Off" },
                { value: "12", label: "After 12h" },
                { value: "24", label: "After 24h" },
                { value: "168", label: "After 7 days" },
              ],
              ariaLabel: "Auto-archive Today tabs delay",
              className: "field-w-md",
            })}
          </div>
          ${isWin ? `<div class="data-row">
            <div><strong>Gecko Docking Mode</strong><div class="text-sub-sm">Embed inside window or Synced Overlay fallback.</div></div>
            ${glassSelectHtml({
              id: "set-dock-mode",
              value: s.dock_mode === "overlay" ? "overlay" : "embed",
              options: [
                { value: "embed", label: "Embed" },
                { value: "overlay", label: "Synced Overlay" },
              ],
              ariaLabel: "Gecko docking mode",
              className: "field-w-md",
            })}
          </div>` : `<div class="data-row" id="set-gecko-window-note">
            <div><strong>Gecko Window Mode</strong><div class="muted-copy">Gecko opens in a separate window on ${isMac ? "macOS" : "Linux"}, synced with Vela tabs and Spaces.</div></div>
            ${showWindowNoticeDismiss ? `<button class="btn-secondary btn-sm" id="set-gecko-dismiss-notice" type="button">Got it</button>` : ""}
          </div>`}
          <div class="data-row">
            <div><strong>Protect Audio Tabs</strong><div class="muted-copy">Keeps tabs playing sound awake so your music or video never cuts out.</div></div>
            ${switchHtml("set-audio", s.protect_audio_tabs, "Protect audio tabs")}
          </div>
          <div class="data-row">
            <div><strong>Auto-Fix Broken Sites</strong><div class="muted-copy">Offers a 1-click switch to the other browser engine if a page hits 3 or more errors.</div></div>
            ${switchHtml("set-auto-heal", s.auto_heal_enabled !== false, "Auto-fix broken sites")}
          </div>
        </section>

        <section class="card" id="set-sec-privacy">
          <div class="section-label-plain">Privacy &amp; Security</div>
          <div class="data-row">
            <div><strong>HTTPS-First Mode</strong><div class="muted-copy">Automatically upgrades typed http:// addresses to https:// when navigating.</div></div>
            ${switchHtml("set-https-first", Boolean(s.https_first), "HTTPS-First mode")}
          </div>
          <div class="data-row">
            <div><strong>Strict Cross-Site Tracking Protection</strong><div class="muted-copy">Aggressively blocks third-party tracking scripts and analytics beacons.</div></div>
            ${switchHtml("set-strict-tracking", Boolean(s.strict_tracking_protection), "Strict cross-site tracking protection")}
          </div>
          <div class="data-row">
            <div><strong>Ad &amp; Tracker Blocker</strong><div class="muted-copy">${state?.filter_rule_count || 0} active ${isMac ? "network rules (WKContentRuleList)" : isWin ? "network rules (WebResourceRequested)" : "rules (JS blocker)"}, ${state?.ram?.blocked_requests || 0} blocked.</div></div>
            <div class="row-gap">
              <button class="btn-secondary" id="set-update-filters" type="button">Update Lists</button>
              ${switchHtml("set-adblock", s.adblock_enabled, "Ad and tracker blocker")}
            </div>
          </div>
          <div class="data-row">
            <div><strong>Auto-Reject Cookie Banners</strong><div class="muted-copy">Clicks Reject or Necessary Only inside consent pop-ups (never Accept).</div></div>
            ${switchHtml("set-cookie-reject", s.cookie_reject_enabled !== false, "Auto-reject cookie banners")}
          </div>
          <div class="data-row row-top">
            <div class="flex-field-wide">
              <strong>Per-Site Blocker Exceptions (${allowlist.length})</strong>
              <div class="muted-copy mb-6">Sites listed here bypass Shield blocking.</div>
              <div class="row-gap">
                <input id="set-exc-host" class="field-input flex-field" type="text" placeholder="example.com" aria-label="Blocker exception host" />
                <button class="btn-secondary" id="set-exc-add" type="button">Add Exception</button>
              </div>
              <div class="exc-chip-list">
                ${allowlist.length === 0
                  ? `<span class="muted-copy">No blocker exceptions saved.</span>`
                  : allowlist.map((h) => `<span class="exc-chip">${esc(h)}<button type="button" data-exc-remove="${esc(h)}" aria-label="Remove exception ${esc(h)}">x</button></span>`).join("")}
              </div>
            </div>
          </div>
          <div class="data-row row-top">
            <div class="flex-field-wide">
              <strong>Custom Filter Lists &amp; Rules</strong>
              <div class="muted-copy mb-6">Add extra HTTPS EasyList/hosts URLs (one per line) or custom uBlock/ABP rules (||domain^ or ##.selector).</div>
              <label class="field-label" for="set-filter-urls">Custom Filter URLs (https://)</label>
              <textarea id="set-filter-urls" class="field-input mb-8" rows="2" placeholder="https://easylist.to/easylist/easylist.txt">${esc((s.custom_filter_urls || []).join("\n"))}</textarea>
              <label class="field-label" for="set-filter-rules">Custom Rules</label>
              <textarea id="set-filter-rules" class="field-input" rows="3" placeholder="||ads.example.com^&#10;example.com##.promo-banner">${esc(s.custom_filter_rules || "")}</textarea>
              <div class="row-gap mt-8">
                <button class="btn-primary" id="set-filter-save" type="button">Save &amp; Apply</button>
              </div>
            </div>
          </div>
          <div class="data-row row-top">
            <div class="flex-field-wide">
              <div class="row-between mb-6">
                <strong>Site Permissions Overview (${sitePerms.length})</strong>
                ${sitePerms.length ? `<button class="btn-secondary btn-sm btn-danger" id="set-perm-reset-all" type="button">Reset All Permissions</button>` : ""}
              </div>
              <div class="row-gap mb-8">
                <input id="set-perm-host" class="field-input flex-field" type="text" placeholder="example.com" aria-label="Permission host" />
                ${glassSelectHtml({
                  id: "set-perm-kind",
                  value: "camera",
                  options: isMac
                    ? [
                        { value: "camera", label: "Camera" },
                        { value: "microphone", label: "Microphone" },
                      ]
                    : [
                        { value: "camera", label: "Camera" },
                        { value: "microphone", label: "Microphone" },
                        { value: "geolocation", label: "Location" },
                        { value: "notifications", label: "Notifications" },
                        { value: "clipboard", label: "Clipboard" },
                      ],
                  ariaLabel: "Permission type",
                  className: "field-w-sm",
                })}
                ${glassSelectHtml({
                  id: "set-perm-setting",
                  value: "deny",
                  options: [
                    { value: "ask", label: "Ask" },
                    { value: "allow", label: "Allow" },
                    { value: "deny", label: "Block" },
                  ],
                  ariaLabel: "Permission decision",
                  className: "field-w-sm",
                })}
                <button class="btn-secondary" id="set-perm-add" type="button">Save Rule</button>
              </div>
              ${isMac ? `<div class="muted-copy mb-8">Location, Notifications, and Clipboard prompts are not supported on macOS WKWebView.</div>` : ""}
              ${sitePerms.length === 0
                ? `<div class="muted-copy">No per-site permission overrides yet.</div>`
                : sitePerms.map((p) => `
                    <div class="perm-host-row">
                      <span><strong>${esc(p.origin)}</strong> <span class="pill-tag">${esc(p.permission)}</span> <span class="pill-tag">${esc(p.setting)}</span></span>
                      <button class="btn-secondary btn-sm" type="button" data-perm-reset-host="${esc(p.origin)}">Reset</button>
                    </div>`).join("")}
            </div>
          </div>
          <div class="data-row row-top">
            <div class="flex-field-wide">
              <strong>Focus Curtain Blocked Domains</strong>
              <div class="muted-copy mb-6">Comma-separated hosts blocked while Focus Curtain (${modKey}+Shift+F) is active.</div>
              <div class="row-gap">
                <input id="set-focus-domains" class="field-input flex-field" type="text" value="${esc((s.focus_blocked_domains || []).join(", "))}" placeholder="x.com, reddit.com, youtube.com" aria-label="Focus mode blocked domains" />
                <button class="btn-secondary" id="set-focus-domains-save" type="button">Save</button>
                <button class="btn-primary" id="set-focus-enter" type="button">${icon("focus")}<span>Enter Focus Mode</span></button>
              </div>
            </div>
          </div>
          <div class="data-row row-top">
            <div class="flex-field-wide">
              <div class="row-between mb-6">
                <strong>Clear Browsing Data</strong>
                ${glassSelectHtml({
                  id: "clr-range",
                  value: "all",
                  options: [
                    { value: "1h", label: "Last hour" },
                    { value: "24h", label: "Last 24 hours" },
                    { value: "7d", label: "Last 7 days" },
                    { value: "all", label: "All time" },
                  ],
                  ariaLabel: "Clear browsing data time range",
                  className: "field-w-md",
                })}
              </div>
              <p class="muted-copy mb-8">Only checked items are removed from this device. Bookmarks and passwords stay unless checked.</p>
              <div class="chk-grid">
                <label class="chk-row"><input type="checkbox" id="clr-history" checked /> Browsing History</label>
                <label class="chk-row"><input type="checkbox" id="clr-archived" /> Archived Tabs</label>
                <label class="chk-row"><input type="checkbox" id="clr-prefs" /> Site Controls &amp; Zaps</label>
                <label class="chk-row"><input type="checkbox" id="clr-cookies" /> Stored Cookies</label>
                <label class="chk-row"><input type="checkbox" id="clr-cache" /> Cached Files &amp; Storage</label>
              </div>
              <button class="btn-secondary btn-danger" id="clr-data-btn" type="button">Clear Selected Data</button>
            </div>
          </div>
        </section>

        <div id="set-sec-search">
          <div class="card">
            <strong class="card-title">${icon("route")} Core Traffic Control</strong>
            <p class="muted-copy mb-10">Automatically open matching domains in ${pFull} or Gecko and optionally route them into a Space.</p>
            <div class="row-gap mb-10">
              <input id="tc-pattern" class="field-input flex-field" type="text" placeholder="reddit.com or *.google.com" aria-label="Domain pattern" />
              ${glassSelectHtml({
                id: "tc-engine",
                value: "firefox",
                options: [
                  { value: "firefox", label: "Gecko" },
                  { value: "chrome", label: pFull },
                ],
                ariaLabel: "Target browser core",
                className: "field-w-sm",
              })}
              ${glassSelectHtml({
                id: "tc-space",
                value: "",
                options: [
                  { value: "", label: "Current Space" },
                  ...spaces.map((sp) => ({ value: sp.id, label: sp.name })),
                ],
                ariaLabel: "Target Space",
                className: "field-w-sm",
              })}
              <button class="btn-primary" id="tc-add" type="button">Add Rule</button>
            </div>
            ${routes.length === 0
              ? `<div class="muted-copy">No routing rules yet. Add one above or from Site Controls.</div>`
              : routes.map((r) => `
                  <div class="data-row">
                    <div><strong>${esc(r.pattern)}</strong> <span class="pill-tag ${esc(r.engine)}">${esc(engineDisplay(r.engine))}</span></div>
                    <button class="btn-secondary btn-danger" type="button" data-tc-del="${esc(r.id)}">Remove</button>
                  </div>`).join("")}
          </div>

          <div class="card">
            <strong class="card-title">Search Engines &amp; @Bangs</strong>
            <p class="muted-copy mb-10">Pick your default search engine or add custom @bang shortcuts for the URL bar and Command Bar.</p>
            ${(state?.search_engines || []).map((se) => `
              <div class="data-row">
                <div><strong>${esc(se.name)}</strong> <span class="pill-tag">${esc(se.keyword)}</span></div>
                <div class="row-gap">
                  <button class="btn-${se.is_default ? "primary" : "secondary"}" type="button" data-se-default="${esc(se.id)}">${se.is_default ? "Default" : "Set Default"}</button>
                  ${(state?.search_engines || []).length > 1 ? `<button class="btn-secondary btn-danger" type="button" data-se-del="${esc(se.id)}">Remove</button>` : ""}
                </div>
              </div>`).join("")}
            <div class="grid-3 mt-10">
              <div><label class="field-label" for="se-name">Name</label><input id="se-name" class="field-input" type="text" placeholder="Crates.io" /></div>
              <div><label class="field-label" for="se-kw">Keyword</label><input id="se-kw" class="field-input" type="text" placeholder="@crates" /></div>
              <div><label class="field-label" for="se-tpl">URL Template</label><input id="se-tpl" class="field-input" type="text" placeholder="https://crates.io/search?q={q}" /></div>
            </div>
            <div class="mt-8">
              <button class="btn-primary" id="se-add" type="button">Add Search Engine</button>
            </div>
          </div>
        </div>

        <section class="card" id="set-sec-vault">
          <div class="section-label-plain">Vault &amp; Backup</div>
          <div class="data-row">
            <div><strong>Offer to Save Passwords</strong><div class="muted-copy">Ask to save new sign-ins to your encrypted local Vault after submitting login forms.</div></div>
            ${switchHtml("set-pw-offer-save", s.password_offer_save !== false, "Offer to save passwords")}
          </div>
          <div class="data-row">
            <div><strong>Auto-Fill Saved Logins</strong><div class="muted-copy">Prompt to fill matching usernames and passwords from your Vault when visiting a sign-in page.</div></div>
            ${switchHtml("set-pw-autofill", s.password_autofill !== false, "Auto-fill saved logins")}
          </div>
          ${isMac ? `
          <div class="data-row">
            <div><strong>Touch ID / macOS Auth for Vault</strong><div class="muted-copy">${state?.vault_os_auth_available ? (state?.vault_os_auth_biometry === "touch_id" ? "Require Touch ID or macOS password (LocalAuthentication) before filling or copying Vault passwords." : "Require macOS password prompt (LocalAuthentication; Touch ID hardware not detected on this Mac) before filling or copying Vault passwords.") : "LocalAuthentication LAContext is unavailable on this macOS session."}</div></div>
            ${state?.vault_os_auth_available ? switchHtml("set-vault-os-auth", Boolean(s.vault_require_os_auth), "Require Touch ID or macOS password for Vault") : `<span class="pill-tag">Not available</span>`}
          </div>` : ""}
          <div class="data-row">
            <div><strong>Passkeys (WebAuthn Platform Authenticator)</strong><div class="muted-copy">${isMac ? "Requires Apple Developer ID signing with Associated Domains / ASAuthorization entitlements (separate from local Vault unlock)." : "WebAuthn platform passkeys are not yet integrated on desktop WebView engines. Use Vela's encrypted local Vault for passwords."}</div></div>
            <span class="pill-tag">Not available</span>
          </div>
          <div class="data-row">
            <div><strong>Vault &amp; Data Migration</strong><div class="muted-copy">Access encrypted saved logins or import from Chrome, Edge, Arc, Firefox, or Safari. Key protection: ${esc(state?.vault_key_backend || (isWin ? "Windows DPAPI" : "OS Keyring"))}.</div></div>
            <div class="row-gap">
              <button class="btn-secondary" id="set-open-vault" type="button">${icon("lock")}<span>Password Vault</span></button>
              <button class="btn-secondary" id="set-open-import" type="button">${icon("migrate")}<span>Import Data</span></button>
            </div>
          </div>
          <div class="data-row row-top">
            <div class="flex-field-wide">
              <strong>${icon("exportBox")} Portable Encrypted Backup (.vela-vault)</strong>
              <p class="muted-copy mb-10">Export or import Spaces, Bookmarks, Notes, Traffic Rules, Search Engines, Themes, and optional Vault passwords as one PBKDF2 + AES-256-GCM encrypted file with zero cloud account.</p>
              <div class="grid-2">
                <div><label class="field-label" for="vb-path">File Path (blank saves to Downloads)</label><div class="row-gap"><input id="vb-path" class="field-input flex-field" type="text" placeholder="${isWin ? "C:\\path\\to\\backup.vela-vault" : isMac ? "/Users/you/Downloads/backup.vela-vault" : "/home/you/backup.vela-vault"}" /><button class="btn-secondary" type="button" data-pick-target="vb-path" data-pick-folder="0" data-pick-title="Choose .vela-vault backup file">Browse...</button></div></div>
                <div><label class="field-label" for="vb-pass">Passphrase (6+ chars)</label><input id="vb-pass" class="field-input" type="password" placeholder="Enter backup passphrase" /></div>
              </div>
              <label class="chk-inline"><input type="checkbox" id="vb-include-vault" /> Include encrypted Password Vault entries</label>
              <div class="row-gap">
                <button class="btn-primary" id="vb-export-btn" type="button">${icon("exportBox")}<span>Export .vela-vault</span></button>
                <button class="btn-secondary" id="vb-import-btn" type="button">${icon("download")}<span>Import .vela-vault</span></button>
              </div>
              ${bundleFeedback ? `<div class="ok-box">${esc(bundleFeedback)}</div>` : ""}
              ${bundleError ? `<div class="err-box">${esc(bundleError)}</div>` : ""}
            </div>
          </div>
          ${isMac ? `
          <div class="data-row">
            <div><strong>iCloud Sync &amp; Handoff</strong><div class="muted-copy">Requires a paid Apple Developer ID and CloudKit/iCloud entitlements. Use encrypted .vela-vault backups to move data across devices without an account.</div></div>
            <span class="pill-tag">Not available</span>
          </div>` : ""}
        </section>

        <div id="set-sec-ai">
          <div class="card">
            <div class="row-between mb-8">
              <div>
                <strong class="card-title mb-2">${icon("distill")} Page-to-Note Distiller (Local / BYOK)</strong>
                <div class="muted-copy">Summarize open articles into structured takeaways and checklists inside Encrypted Notes. Zero telemetry; offline extractive mode works with no network or API key.</div>
              </div>
              <div class="row-gap">
                <span class="pill-tag">${s.distiller_enabled ? "External On" : "Offline Only"}</span>
                ${switchHtml("set-distiller-enabled", s.distiller_enabled, "Enable external AI distiller")}
              </div>
            </div>
            <div class="grid-3">
              <div>
                <label class="field-label" for="set-distiller-provider">Provider</label>
                ${glassSelectHtml({
                  id: "set-distiller-provider",
                  value: s.distiller_provider || "offline",
                  options: [
                    { value: "offline", label: "Offline (Zero Network)" },
                    { value: "ollama", label: "Local Ollama" },
                    { value: "openai_compat", label: "OpenAI-Compatible BYOK" },
                  ],
                  ariaLabel: "Distiller provider",
                  className: "w-full",
                })}
              </div>
              <div><label class="field-label" for="set-distiller-endpoint">Endpoint URL</label><input id="set-distiller-endpoint" class="field-input" type="text" value="${esc(s.distiller_endpoint || "http://127.0.0.1:11434/api/chat")}" ${(!s.distiller_enabled || (s.distiller_provider || "offline") === "offline") ? "disabled" : ""} /></div>
              <div><label class="field-label" for="set-distiller-model">Model</label><input id="set-distiller-model" class="field-input" type="text" value="${esc(s.distiller_model || "llama3.2")}" ${(!s.distiller_enabled || (s.distiller_provider || "offline") === "offline") ? "disabled" : ""} /></div>
            </div>
            <div class="row-gap mt-8">
              <input id="set-distiller-key" class="field-input flex-field" type="password" placeholder="${state?.distiller_has_key ? "API key saved encrypted (type to replace)" : "Optional Bearer API key (stored encrypted)"}" aria-label="Optional distiller API key" ${(!s.distiller_enabled || (s.distiller_provider || "offline") === "offline") ? "disabled" : ""} />
              <button class="btn-secondary" id="set-distiller-save" type="button">Save Config</button>
              ${state?.distiller_has_key ? `<button class="btn-secondary btn-danger" id="set-distiller-clear-key" type="button">Clear Key</button>` : ""}
            </div>
          </div>

          <div class="card">
            <div class="row-between">
              <div>
                <strong class="card-title mb-2">${icon("plug")} Local MCP Server (Opt-In)</strong>
                <div class="muted-copy">Off by default. Lets coding agents list, open, navigate, and switch tabs over loopback 127.0.0.1:${mcpPort}/mcp. Never exposes Vault or Notes.</div>
              </div>
              <div class="row-gap">
                <button class="btn-secondary" id="set-mcp-copy" type="button">Copy Endpoint</button>
                <span class="pill-tag" id="set-mcp-state">${state?.mcp_running ? "Running" : "Off"}</span>
                <button class="toggle-switch" id="set-mcp-toggle" type="button" role="switch" aria-checked="${Boolean(state?.mcp_running)}" aria-label="Toggle local MCP server"><span class="sr-only">${state?.mcp_running ? "Running" : "Off"}</span></button>
              </div>
            </div>
          </div>
        </div>

        <section class="card" id="set-sec-shortcuts">
          <div class="row-between mb-6">
            <strong class="card-title mb-0">${icon("settings")} Keyboard Shortcuts (${ALL_SHORTCUTS.length})</strong>
            <span class="pill-tag tabular" id="sc-shown-badge">${visibleShortcuts.length} shown</span>
          </div>
          <p class="muted-copy mb-8">Search and customize any command combo (e.g. ${modKey}+Shift+B). Leave blank for default.</p>
          <input id="sc-search" class="field-input sc-filter-row" type="search" value="${esc(shortcutSearch)}" placeholder="Search shortcuts (e.g. pdf, console, tab, pin, zoom)..." aria-label="Search keyboard shortcuts" />
          <div class="grid-2 sc-grid-spaced" id="sc-grid">
            ${visibleShortcuts.map(([act, lbl, def]) => {
              const defLabel = fmtShortcutDefault(def);
              return `
              <div class="sc-item" data-sc-row="${esc(act)}">
                <label class="field-label" for="sc-${act}">${esc(lbl)} (${esc(defLabel)})</label>
                <input id="sc-${act}" class="field-input" data-sc-action="${act}" type="text" value="${esc(s.shortcuts?.[act] || "")}" placeholder="${esc(defLabel)}" />
              </div>`;
            }).join("")}
          </div>
          ${shortcutConflictMsg ? `<div class="warn-box">${esc(shortcutConflictMsg)}</div>` : ""}
          <div class="row-gap mt-10">
            <button class="btn-secondary" id="sc-save-btn" type="button">Save Shortcuts</button>
            <button class="btn-secondary" id="sc-reset-btn" type="button">Reset Defaults</button>
          </div>
        </section>

        <section class="card" id="set-sec-about">
          <div class="section-label-plain">Updates &amp; About</div>
          <div class="data-row">
            <div><strong>Startup &amp; Welcome Tutorial</strong><div class="muted-copy">Current startup view: ${state?.onboarding_completed ? "Home Page" : "Welcome Tutorial (first start)"}.</div></div>
            <div class="row-gap">
              <button class="btn-secondary" id="set-open-welcome" type="button">Open Welcome Tutorial</button>
              <button class="btn-secondary" id="set-reset-welcome" type="button">Show Welcome Next Start</button>
            </div>
          </div>
          <div class="data-row">
            <div><strong>Scan for New Versions on Launch</strong><div class="muted-copy">Off by default. Checks GitHub Releases once on launch and notifies you when a newer version is available. Downloading and installing is always 1-click and user-triggered.</div></div>
            ${switchHtml("set-auto-updates", Boolean(s.auto_update_check), "Scan for new versions on launch")}
          </div>
          <div class="data-row">
            <div class="update-status-block">
              <strong>Version &amp; Updates</strong>
              <div class="${updInstState === "error" ? "update-status-error" : "muted-copy"}" id="set-update-status">Vela Browser v${esc(state?.app_version || "0.3.6")} | ${esc(updStatusText)}</div>
              ${updActive ? `
              <div class="update-progress-wrap">
                <div class="gecko-progress-track" id="set-update-progress" role="progressbar" aria-label="Update progress" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${updPct}">
                  <div class="gecko-progress-fill" style="width:${updPct}%"></div>
                </div>
                <div class="update-progress-meta tabular">
                  <span>${updPct}%</span>
                  ${updSizeLine ? `<span>${esc(updSizeLine)}</span>` : ""}
                </div>
              </div>` : ""}
            </div>
            <div class="row-gap">
              <button class="btn-secondary" id="set-whats-new" type="button">What's New</button>
              ${updInstState === "downloading" ? `<button class="btn-secondary" id="set-cancel-update" type="button">Cancel</button>` : ""}
              ${updCanInstall ? `<button class="btn-primary" id="set-install-update" type="button">${esc(updInstallLabel)}</button>` : ""}
              ${updateStatus?.status === "update_available" && updateStatus?.release_url ? `<button class="btn-secondary" id="set-open-release" type="button">Open Release</button>` : ""}
              <button class="btn-secondary" id="set-check-updates" type="button" ${updateChecking || updActive ? "disabled" : ""}>${updateChecking ? "Scanning..." : "Scan for Updates"}</button>
            </div>
          </div>
        </section>`;
}

function renderSettingsShell() {
  return `
    <div class="settings-layout">
      <div class="settings-sidebar">
        <div class="settings-search-wrap">
          <div class="settings-rail-search">
            ${icon("search")}
            <input id="set-search" class="settings-rail-input" type="search" value="${esc(settingsFilter)}" placeholder="Search settings..." aria-label="Search settings" />
          </div>
        </div>
        <aside class="settings-rail" aria-label="Settings sections">
          ${SETTINGS_CORE_CATS.map(([id, lbl, ico]) => `
            <button class="settings-cat-btn ${activeSettingsCat === id ? "active" : ""}" type="button" data-set-cat="${id}">${icon(ico)}<span>${lbl}</span></button>`).join("")}
          <div class="settings-rail-sep" aria-hidden="true"></div>
          ${SETTINGS_PANEL_CATS.map(([id, lbl, ico]) => `
            <button class="settings-cat-btn ${activeSettingsCat === id ? "active" : ""}" type="button" data-set-cat="${id}">${icon(ico)}<span>${lbl}</span></button>`).join("")}
        </aside>
      </div>
      <div class="settings-main" id="settings-main">
        <div id="settings-pane"></div>
      </div>
    </div>`;
}

function renderWhatsNew() {
  const ver = state?.app_version || "0.3.6";
  return `
    <div class="animate-in">
      <h1 class="ov-title">What's New in v${esc(ver)}</h1>
      <div class="ov-sub">In-app Scan for Updates with 1-click SHA-256 verified Download &amp; Install, native macOS 4-material glass, toast wrapping polish, and WCAG AA contrast across every built-in theme.</div>
      <div class="card">
        <strong class="card-title">${icon("vela")} Highlights</strong>
        <div class="whatsnew-list">
          <div class="whatsnew-item"><strong>Scan for Updates &amp; 1-Click Verified Install:</strong> Scans GitHub Releases on launch (opt-in) or manually in Settings &gt; Updates &amp; About and Command Bar (<code>&gt; updates</code> / <code>&gt; install update</code>). Click <strong>Download &amp; Install</strong> for live progress, cancel support, mandatory <code>SHA256SUMS.txt</code> verification, safe rollback swapping, and automatic relaunch.</div>
          <div class="whatsnew-item"><strong>Native macOS 4-Material Glass:</strong> Adds native <code>NSVisualEffectView</code> vibrancy options (<code>Under Window</code>, <code>Sidebar</code>, <code>Frosted</code>, <code>Solid</code>) across Glass Dark, Glass Light, and macOS-only Night Sky glass.</div>
          <div class="whatsnew-item"><strong>Pre-Set Gecko Engine:</strong> Both engines are always ready to pick in Welcome, Settings, Site Controls, and Command Bar. Vela sets up Gecko automatically in the background (Uses the Mozilla Firefox browser.) with a plain geometric icon and zero manual setup prompts.</div>
          <div class="whatsnew-item"><strong>WebKit Compass Icon (macOS/Linux):</strong> Uses a native WebKit compass icon in Settings, Welcome, Home, and Command Bar on macOS and Linux.</div>
          <div class="whatsnew-item"><strong>Command Bar Platform Polish:</strong> Shows <code>webkit · </code> and <code>gecko · </code> subtitles with macOS shortcuts (<code>^⌘F</code>, <code>⌥⌘I</code>, <code>⌘+</code>, <code>⌥+</code>), keeping dual-core actions visible everywhere.</div>
          <div class="whatsnew-item"><strong>Atomic Verified Downloads:</strong> Stages every download to <code>.download</code>, protects active download tabs from hibernation, verifies size on completion, and displays real file sizes in Downloads.</div>
          <div class="whatsnew-item"><strong>Shield Pause Persistence:</strong> Preserves per-site ad blocker pauses across reloads and navigations.</div>
          <div class="whatsnew-item"><strong>Dark Dust Slant Error Page:</strong> Replaces raw load error views with a Dust Slant error page meeting WCAG AA contrast.</div>
          <div class="whatsnew-item"><strong>Notes Space Sync (B-09/B-23):</strong> Keeps side-by-side Notes aligned with the active Space across switches.</div>
          <div class="whatsnew-item"><strong>Home Space Badge Refresh (B-24):</strong> Updates the Home space badge and profile footer live on Space switch without losing search focus, draft text, or selection.</div>
          <div class="whatsnew-item"><strong>WCAG AA Theme Contrast:</strong> Verified AA contrast across all 5 built-in themes (Dust Slant, Glass Dark, Glass Light, Night Sky, and Warm Paper).</div>
        </div>
        <div class="row-gap mt-12">
          <button class="btn-primary" id="wn-settings" type="button">Open Settings</button>
          <button class="btn-secondary" id="wn-home" type="button">Back to Home</button>
        </div>
      </div>
    </div>`;
}

function renderParity() {
  const rep = state?.parity_report;
  const pFull = primaryCoreLabel(false);
  const col = (m, label) => m ? `
    <div class="card">
      <div class="row-between mb-8">
        <strong>${label}</strong>
        <span class="pill-tag ${m.engine}">${esc(m.engine)}</span>
      </div>
      <div class="data-row"><span class="muted-copy">Title</span><strong class="parity-title">${esc(m.title || "(none)")}</strong></div>
      <div class="data-row"><span class="muted-copy">Viewport</span><span class="tabular">${m.viewport_w}x${m.viewport_h}</span></div>
      <div class="data-row"><span class="muted-copy">Scroll Height</span><span class="tabular">${m.scroll_h} px</span></div>
      <div class="data-row"><span class="muted-copy">DOM Nodes</span><span class="tabular">${m.dom_nodes}</span></div>
      <div class="data-row"><span class="muted-copy">Images (Broken / Total)</span><span class="tabular">${m.images_broken} / ${m.images_total}</span></div>
      <div class="data-row"><span class="muted-copy">Console Errors</span><span class="tabular">${m.console_errors}</span></div>
    </div>` : `<div class="card"><strong class="card-title">${label}</strong><div class="muted-copy">Open this URL in ${label} (use Compare Cores Split) to inspect parity side-by-side.</div></div>`;
  return `
    <div class="animate-in">
      <h1 class="ov-title">Dual-Core Parity</h1>
      <div class="ov-sub">Compare real ${esc(pFull)} and Gecko rendering metrics side-by-side for QA and web dev verification. Uses the Mozilla Firefox browser.</div>
      <div class="row-gap mb-14">
        <button class="btn-primary" id="parity-rerun" type="button">${icon("reload")}<span>Re-run Inspection</span></button>
        <button class="btn-secondary" id="parity-save-note" type="button" ${rep ? "" : "disabled"}>${icon("notes")}<span>Save Report to Note</span></button>
      </div>
      <div class="grid-2">
        ${col(rep?.chrome, pFull)}
        ${col(rep?.firefox, "Gecko")}
      </div>
    </div>`;
}

function wirePickTargets(root) {
  root.querySelectorAll("[data-pick-target]").forEach((b) => {
    b.onclick = () => post("pick_file", {
      target_id: b.dataset.pickTarget,
      folder: b.dataset.pickFolder === "1",
      title: b.dataset.pickTitle || "Choose file",
    });
  });
}

function wireThemesHandlers(root) {
  root.querySelectorAll("[data-pick-material]").forEach((b) => {
    b.onclick = () => post("set_window_material", { material: b.dataset.pickMaterial });
  });
  const thZo = root.querySelector("#th-ui-zoom-out");
  const thZr = root.querySelector("#th-ui-zoom-reset");
  const thZi = root.querySelector("#th-ui-zoom-in");
  if (thZo) thZo.onclick = () => post("set_ui_zoom", { delta: -1 });
  if (thZr) thZr.onclick = () => post("set_ui_zoom", { reset: true });
  if (thZi) thZi.onclick = () => post("set_ui_zoom", { delta: 1 });
  root.querySelectorAll("[data-pick-theme]").forEach((b) => {
    b.onclick = () => post("set_theme", { theme: b.dataset.pickTheme });
  });
  root.querySelectorAll("[data-del-theme]").forEach((b) => {
    b.onclick = () => post("delete_custom_theme", { id: b.dataset.delTheme });
  });
  const ctSave = root.querySelector("#ct-save");
  if (ctSave) {
    ctSave.onclick = () => {
      const name = root.querySelector("#ct-name").value.trim() || "Custom Theme";
      const canvas = root.querySelector("#ct-canvas").value;
      const text = root.querySelector("#ct-text").value;
      const dark = isDarkHex(canvas);
      post("save_custom_theme", {
        name,
        canvas,
        panel: root.querySelector("#ct-panel").value,
        poster: root.querySelector("#ct-primary").value,
        primary: root.querySelector("#ct-primary").value,
        accent: root.querySelector("#ct-accent").value,
        text,
        secondary: blendHex(text, canvas, dark ? 0.72 : 0.78),
        is_dark: dark,
      });
    };
  }
}

function wireExtensionsHandlers(root) {
  const scBtn = root.querySelector("#ext-store-chrome-btn");
  const sfBtn = root.querySelector("#ext-store-ff-btn");
  const runStore = (store, ref) => {
    if (!ref) return;
    extError = "";
    extBusy = true;
    renderSettingsPane("preserve");
    post("install_store_extension", { url_or_id: ref, store });
  };
  if (scBtn) scBtn.onclick = () => runStore("chrome", root.querySelector("#ext-store-url").value.trim());
  if (sfBtn) sfBtn.onclick = () => runStore("firefox", root.querySelector("#ext-store-url").value.trim());
  root.querySelectorAll("[data-curated-store]").forEach((b) => {
    b.onclick = () => runStore(b.dataset.curatedStore, b.dataset.curatedRef);
  });
  const cBtn = root.querySelector("#ext-chrome-btn");
  if (cBtn) cBtn.onclick = () => {
    const path = root.querySelector("#ext-chrome-path").value.trim();
    if (path) post("install_chrome_extension", { path });
  };
  const fBtn = root.querySelector("#ext-ff-btn");
  if (fBtn) fBtn.onclick = () => {
    const path = root.querySelector("#ext-ff-path").value.trim();
    if (path) post("install_firefox_xpi", { path });
  };
  root.querySelectorAll("[data-boost-preset]").forEach((b) => {
    b.onclick = () => {
      const bp = BOOST_PRESETS[Number(b.dataset.boostPreset)];
      if (bp) post("save_user_script", { name: bp.name, match_pattern: bp.match, css_code: bp.css, js_code: bp.js, enabled: true });
    };
  });
  const usSave = root.querySelector("#us-save-btn");
  if (usSave) {
    usSave.onclick = () => {
      const name = root.querySelector("#us-name").value.trim() || "Custom Script";
      const match_pattern = root.querySelector("#us-pat").value.trim() || "*";
      const css_code = root.querySelector("#us-css").value;
      const js_code = root.querySelector("#us-js").value;
      post("save_user_script", { name, match_pattern, css_code, js_code, enabled: true });
    };
  }
  root.querySelectorAll("[data-ext-toggle]").forEach((b) => {
    b.onclick = () => post("toggle_extension", { id: b.dataset.extToggle, enabled: b.dataset.extNext === "1" });
  });
  root.querySelectorAll("[data-ext-del]").forEach((b) => {
    b.onclick = () => post("remove_extension", { id: b.dataset.extDel });
  });
  root.querySelectorAll("[data-us-toggle]").forEach((b) => {
    b.onclick = () => post("toggle_user_script", { id: b.dataset.usToggle, enabled: b.dataset.usNext === "1" });
  });
  root.querySelectorAll("[data-us-del]").forEach((b) => {
    b.onclick = () => post("delete_user_script", { id: b.dataset.usDel });
  });
}

function wireRamHandlers(root) {
  root.querySelectorAll("[data-preset]").forEach((b) => {
    b.onclick = () => post("update_settings", { preset: b.dataset.preset });
  });
  const trimBtn = root.querySelector("#ram-trim-all");
  if (trimBtn) trimBtn.onclick = () => post("trim_ram");
  const sleepStale = root.querySelector("#ram-sleep-stale");
  if (sleepStale) sleepStale.onclick = () => post("sleep_stale_tabs", { idle_minutes: 10 });
  const unloadFf = root.querySelector("#ram-unload-ff");
  if (unloadFf) unloadFf.onclick = () => post("unload_firefox");
  root.querySelectorAll("[data-ram-sleep]").forEach((b) => { b.onclick = () => post("sleep_tab", { tab_id: b.dataset.ramSleep }); });
  root.querySelectorAll("[data-ram-wake]").forEach((b) => { b.onclick = () => post("activate_tab", { tab_id: b.dataset.ramWake }); });
  root.querySelectorAll("[data-ram-switch]").forEach((b) => { b.onclick = () => post("switch_engine", { tab_id: b.dataset.ramSwitch }); });
}

function wireSettingsCoreHandlers(root) {
  const topBtn = root.querySelector("#set-always-on-top");
  if (topBtn) topBtn.onclick = () => post("toggle_always_on_top");
  const startupSel = root.querySelector("#set-startup");
  if (startupSel) startupSel.addEventListener("change", (e) => post("update_settings", { startup_behavior: e.detail?.value ?? startupSel.value }));
  const setCoreCr = root.querySelector("#set-core-chrome");
  if (setCoreCr) setCoreCr.onclick = () => post("update_settings", { default_engine: "chrome" });
  const setCoreFf = root.querySelector("#set-core-firefox");
  if (setCoreFf) setCoreFf.onclick = () => post("update_settings", { default_engine: "firefox" });
  const setGeckoRemove = root.querySelector("#set-gecko-remove");
  if (setGeckoRemove) setGeckoRemove.onclick = () => post("gecko_remove_managed", {});
  const setGeckoRetry = root.querySelector("#set-gecko-retry");
  if (setGeckoRetry) setGeckoRetry.onclick = () => post("gecko_retry_setup", { override_metered: setGeckoRetry.dataset.overrideMetered === "1" });
  const setGeckoChkUpd = root.querySelector("#set-gecko-check-update");
  if (setGeckoChkUpd) setGeckoChkUpd.onclick = () => post("gecko_check_update", {});
  const setGeckoDismiss = root.querySelector("#set-gecko-dismiss-notice");
  if (setGeckoDismiss) setGeckoDismiss.onclick = () => post("gecko_dismiss_window_notice", {});
  const setSwAct = root.querySelector("#set-switch-active-core");
  if (setSwAct) setSwAct.onclick = () => post("switch_engine", { carry_cookies: true });
  const defPageZoom = root.querySelector("#set-default-page-zoom");
  if (defPageZoom) defPageZoom.addEventListener("change", (e) => post("update_settings", { default_page_zoom_pct: Number(e.detail?.value ?? defPageZoom.value) }));
  const extMini = root.querySelector("#set-external-mini");
  if (extMini) extMini.onclick = () => post("update_settings", { external_links_mini: !state?.settings?.external_links_mini });
  const mailtoSel = root.querySelector("#set-mailto");
  if (mailtoSel) mailtoSel.addEventListener("change", (e) => post("update_settings", { mailto_handler: e.detail?.value ?? mailtoSel.value }));
  const setDlPick = root.querySelector("#set-dl-pick");
  if (setDlPick) setDlPick.onclick = () => {
    let inp = document.getElementById("dl-dir-hidden");
    if (!inp) {
      inp = document.createElement("input");
      inp.id = "dl-dir-hidden";
      inp.className = "hidden";
      ov.appendChild(inp);
    }
    post("pick_file", { target_id: "dl-dir-hidden", folder: true, title: "Choose Download Folder" });
  };
  const setDlReset = root.querySelector("#set-dl-reset");
  if (setDlReset) setDlReset.onclick = () => post("update_settings", { download_dir: "" });
  const setAskDl = root.querySelector("#set-ask-download");
  if (setAskDl) setAskDl.onclick = () => post("update_settings", { ask_download_location: !state?.settings?.ask_download_location });
  const autoPlaySel = root.querySelector("#set-autoplay");
  if (autoPlaySel) autoPlaySel.addEventListener("change", (e) => post("update_settings", { autoplay_policy: e.detail?.value ?? autoPlaySel.value }));
  const autoPip = root.querySelector("#set-auto-pip");
  if (autoPip) autoPip.onclick = () => post("update_settings", { auto_pip_on_tab_switch: !state?.settings?.auto_pip_on_tab_switch });
  const httpsFirst = root.querySelector("#set-https-first");
  if (httpsFirst) httpsFirst.onclick = () => post("update_settings", { https_first: !state?.settings?.https_first });
  const strictTrack = root.querySelector("#set-strict-tracking");
  if (strictTrack) strictTrack.onclick = () => post("update_settings", { strict_tracking_protection: !state?.settings?.strict_tracking_protection });
  const excAdd = root.querySelector("#set-exc-add");
  if (excAdd) excAdd.onclick = () => {
    const h = root.querySelector("#set-exc-host")?.value.trim();
    if (h) post("toggle_site_shield", { host: h });
  };
  root.querySelectorAll("[data-exc-remove]").forEach((b) => {
    b.onclick = () => post("toggle_site_shield", { host: b.dataset.excRemove });
  });
  const fltSave = root.querySelector("#set-filter-save");
  if (fltSave) fltSave.onclick = () => {
    post("update_settings", {
      custom_filter_urls: root.querySelector("#set-filter-urls")?.value || "",
      custom_filter_rules: root.querySelector("#set-filter-rules")?.value || "",
    });
  };
  const permAdd = root.querySelector("#set-perm-add");
  if (permAdd) permAdd.onclick = () => {
    const host = root.querySelector("#set-perm-host")?.value.trim();
    const permission = root.querySelector("#set-perm-kind")?.value || "camera";
    const setting = root.querySelector("#set-perm-setting")?.value || "deny";
    if (host) post("set_site_permission", { host, permission, setting });
  };
  root.querySelectorAll("[data-perm-reset-host]").forEach((b) => {
    b.onclick = () => post("reset_site_permissions", { host: b.dataset.permResetHost });
  });
  const permResetAll = root.querySelector("#set-perm-reset-all");
  if (permResetAll) permResetAll.onclick = () => post("reset_site_permissions", {});
  const pwSave = root.querySelector("#set-pw-offer-save");
  if (pwSave) pwSave.onclick = () => post("update_settings", { password_offer_save: state?.settings?.password_offer_save === false });
  const pwFill = root.querySelector("#set-pw-autofill");
  if (pwFill) pwFill.onclick = () => post("update_settings", { password_autofill: state?.settings?.password_autofill === false });
  const vaultOsAuth = root.querySelector("#set-vault-os-auth");
  if (vaultOsAuth) vaultOsAuth.onclick = () => post("update_settings", { vault_require_os_auth: !state?.settings?.vault_require_os_auth });
  const autoUpd = root.querySelector("#set-auto-updates");
  if (autoUpd) autoUpd.onclick = () => post("update_settings", { auto_update_check: !state?.settings?.auto_update_check });
  const wnBtn = root.querySelector("#set-whats-new");
  if (wnBtn) wnBtn.onclick = () => switchView("whatsnew");
  const scSearch = root.querySelector("#sc-search");
  if (scSearch) {
    scSearch.oninput = (e) => {
      shortcutSearch = e.target.value;
      const q = shortcutSearch.trim().toLowerCase();
      let shown = 0;
      root.querySelectorAll("[data-sc-row]").forEach((row) => {
        const hit = !q || ((row.textContent || "") + " " + (row.innerText || "")).toLowerCase().includes(q) || row.dataset.scRow.toLowerCase().includes(q);
        row.classList.toggle("hidden", !hit);
        if (hit) shown += 1;
      });
      const badge = root.querySelector("#sc-shown-badge");
      if (badge) badge.textContent = `${shown} shown`;
    };
  }
  const matSel = root.querySelector("#set-window-material");
  if (matSel) matSel.addEventListener("change", (e) => post("set_window_material", { material: e.detail?.value ?? matSel.value }));
  const sZo = root.querySelector("#set-ui-zoom-out");
  const sZr = root.querySelector("#set-ui-zoom-reset");
  const sZi = root.querySelector("#set-ui-zoom-in");
  if (sZo) sZo.onclick = () => post("set_ui_zoom", { delta: -1 });
  if (sZr) sZr.onclick = () => post("set_ui_zoom", { reset: true });
  if (sZi) sZi.onclick = () => post("set_ui_zoom", { delta: 1 });
  const urlLoc = root.querySelector("#set-url-loc");
  if (urlLoc) urlLoc.addEventListener("change", (e) => post("update_settings", { url_bar_location: e.detail?.value ?? e.target.value }));
  const openVault = root.querySelector("#set-open-vault");
  if (openVault) openVault.onclick = () => switchView("vault");
  const openImp = root.querySelector("#set-open-import");
  if (openImp) openImp.onclick = () => switchView("migrate");
  const setArch = root.querySelector("#set-archive");
  if (setArch) setArch.addEventListener("change", (e) => post("update_settings", { auto_archive_hours: Number(e.detail?.value ?? e.target.value) }));
  const setDock = root.querySelector("#set-dock-mode");
  if (setDock) setDock.addEventListener("change", (e) => post("update_settings", { dock_mode: e.detail?.value ?? e.target.value }));
  const setAd = root.querySelector("#set-adblock");
  if (setAd) setAd.onclick = () => post("toggle_adblock");
  const setUpdFlt = root.querySelector("#set-update-filters");
  if (setUpdFlt) setUpdFlt.onclick = () => post("update_filter_lists");
  const setCk = root.querySelector("#set-cookie-reject");
  if (setCk) setCk.onclick = () => post("update_settings", { cookie_reject_enabled: state?.settings?.cookie_reject_enabled === false });
  const setAud = root.querySelector("#set-audio");
  if (setAud) setAud.onclick = () => post("update_settings", { protect_audio_tabs: !state?.settings?.protect_audio_tabs });
  const ahTog = root.querySelector("#set-auto-heal");
  if (ahTog) ahTog.onclick = () => post("update_settings", { auto_heal_enabled: state?.settings?.auto_heal_enabled === false });
  const fdSave = root.querySelector("#set-focus-domains-save");
  if (fdSave) fdSave.onclick = () => {
    post("update_settings", { focus_blocked_domains: root.querySelector("#set-focus-domains")?.value || "" });
  };
  const fdEnter = root.querySelector("#set-focus-enter");
  if (fdEnter) fdEnter.onclick = () => post("toggle_focus_mode", { active: true });
  const tcAdd = root.querySelector("#tc-add");
  if (tcAdd) tcAdd.onclick = () => {
    const pattern = root.querySelector("#tc-pattern").value.trim();
    if (!pattern) return;
    post("save_domain_route", {
      pattern,
      engine: root.querySelector("#tc-engine").value,
      space_id: root.querySelector("#tc-space").value || undefined,
    });
  };
  root.querySelectorAll("[data-tc-del]").forEach((b) => {
    b.onclick = () => post("delete_domain_route", { id: b.dataset.tcDel });
  });
  const mcpTog = root.querySelector("#set-mcp-toggle");
  if (mcpTog) mcpTog.onclick = () => post("toggle_mcp", { enabled: !state?.mcp_running });
  const mcpCopy = root.querySelector("#set-mcp-copy");
  if (mcpCopy) mcpCopy.onclick = () => post("copy_active_url", { url: `http://127.0.0.1:${state?.settings?.mcp_port || 3847}/mcp` });
  const seAdd = root.querySelector("#se-add");
  if (seAdd) seAdd.onclick = () => {
    const name = root.querySelector("#se-name").value.trim();
    const keyword = root.querySelector("#se-kw").value.trim();
    const url_template = root.querySelector("#se-tpl").value.trim();
    if (name && keyword && url_template) {
      post("save_search_engine", { name, keyword, url_template });
    }
  };
  root.querySelectorAll("[data-se-default]").forEach((b) => {
    b.onclick = () => post("set_default_search_engine", { id: b.dataset.seDefault });
  });
  root.querySelectorAll("[data-se-del]").forEach((b) => {
    b.onclick = () => post("delete_search_engine", { id: b.dataset.seDel });
  });
  const clrBtn = root.querySelector("#clr-data-btn");
  if (clrBtn) clrBtn.onclick = () => {
    post("clear_browsing_data", {
      history: root.querySelector("#clr-history").checked,
      archived: root.querySelector("#clr-archived").checked,
      site_prefs: root.querySelector("#clr-prefs").checked,
      cookies: root.querySelector("#clr-cookies").checked,
      cache: root.querySelector("#clr-cache")?.checked || false,
      time_range: root.querySelector("#clr-range")?.value || "all",
    });
  };
  const openW = root.querySelector("#set-open-welcome");
  if (openW) openW.onclick = () => switchView("welcome");
  const resetW = root.querySelector("#set-reset-welcome");
  if (resetW) resetW.onclick = () => post("reset_onboarding");
  const chkUpd = root.querySelector("#set-check-updates");
  if (chkUpd) chkUpd.onclick = () => {
    updateChecking = true;
    renderSettingsPane("preserve");
    post("check_for_updates");
  };
  const instUpd = root.querySelector("#set-install-update");
  if (instUpd) instUpd.onclick = () => {
    post("download_and_install_update");
  };
  const cancelUpd = root.querySelector("#set-cancel-update");
  if (cancelUpd) cancelUpd.onclick = () => {
    post("cancel_update_download");
  };
  const openRel = root.querySelector("#set-open-release");
  if (openRel && updateStatus?.release_url) {
    openRel.onclick = () => post("navigate", { url: updateStatus.release_url });
  }
  const defBr = root.querySelector("#set-default-browser");
  if (defBr) defBr.onclick = () => post("register_default_browser", { open_settings: true });
  const vbExp = root.querySelector("#vb-export-btn");
  if (vbExp) vbExp.onclick = () => {
    bundleFeedback = ""; bundleError = "";
    post("export_profile_bundle", {
      path: root.querySelector("#vb-path").value.trim(),
      passphrase: root.querySelector("#vb-pass").value,
      include_vault: root.querySelector("#vb-include-vault").checked,
    });
  };
  const vbImp = root.querySelector("#vb-import-btn");
  if (vbImp) vbImp.onclick = () => {
    bundleFeedback = ""; bundleError = "";
    post("import_profile_bundle", {
      path: root.querySelector("#vb-path").value.trim(),
      passphrase: root.querySelector("#vb-pass").value,
    });
  };
  const distTog = root.querySelector("#set-distiller-enabled");
  if (distTog) distTog.onclick = () => post("update_settings", { distiller_enabled: !state?.settings?.distiller_enabled });
  const distSave = root.querySelector("#set-distiller-save");
  if (distSave) distSave.onclick = () => {
    const payload = {
      distiller_provider: root.querySelector("#set-distiller-provider").value,
      distiller_endpoint: root.querySelector("#set-distiller-endpoint").value.trim(),
      distiller_model: root.querySelector("#set-distiller-model").value.trim(),
    };
    const k = root.querySelector("#set-distiller-key").value;
    if (k.trim()) payload.distiller_api_key = k;
    post("update_settings", payload);
  };
  const distClr = root.querySelector("#set-distiller-clear-key");
  if (distClr) distClr.onclick = () => post("save_distiller_key", { api_key: "" });
  const scSave = root.querySelector("#sc-save-btn");
  if (scSave) scSave.onclick = () => {
    const shortcuts = {};
    const seen = new Map();
    let dup = "";
    root.querySelectorAll("[data-sc-action]").forEach((inp) => {
      const val = inp.value.trim();
      shortcuts[inp.dataset.scAction] = val;
      if (val) {
        const norm = val.toLowerCase().replace(/\s+/g, "");
        if (seen.has(norm)) dup = `Duplicate shortcut "${val}" assigned to ${seen.get(norm)} and ${inp.dataset.scAction}.`;
        else seen.set(norm, inp.dataset.scAction);
      }
    });
    if (dup) {
      shortcutConflictMsg = dup;
      renderSettingsPane("preserve");
      return;
    }
    shortcutConflictMsg = "";
    post("update_settings", { shortcuts });
  };
  const scReset = root.querySelector("#sc-reset-btn");
  if (scReset) scReset.onclick = () => { shortcutConflictMsg = ""; post("update_settings", { reset_shortcuts: true }); };
}

function nodeMatchText(el) {
  return ((el.textContent || "") + " " + (el.innerText || "")).toLowerCase();
}

function applySettingsSearchFilter(root) {
  const q = settingsFilter.trim().toLowerCase();
  if (!q) return;
  let totalVisible = 0;
  root.querySelectorAll(".card").forEach((card) => {
    const headingText = Array.from(card.querySelectorAll(".section-label-plain, .block-heading, .card-title"))
      .map((el) => nodeMatchText(el))
      .join(" ");
    const groupEl = card.closest("[data-search-group]");
    const groupKey = (groupEl?.dataset?.searchGroup || "").toLowerCase();
    const headingMatch = headingText.includes(q) || (groupKey && groupKey.includes(q));
    const rows = card.querySelectorAll(".data-row");
    if (rows.length > 0) {
      let anyVisible = false;
      rows.forEach((row) => {
        const hit = headingMatch || nodeMatchText(row).includes(q);
        row.classList.toggle("hidden", !hit);
        if (hit) anyVisible = true;
      });
      const showCard = headingMatch || anyVisible;
      card.classList.toggle("hidden", !showCard);
      if (showCard) totalVisible += 1;
      return;
    }
    const themeCards = card.querySelectorAll(".theme-preview-card");
    if (themeCards.length > 0) {
      let anyTheme = false;
      themeCards.forEach((tc) => {
        const hit = headingMatch || nodeMatchText(tc).includes(q);
        tc.classList.toggle("hidden", !hit);
        if (hit) anyTheme = true;
      });
      card.classList.toggle("hidden", !anyTheme);
      if (anyTheme) totalVisible += 1;
      return;
    }
    const hit = headingMatch || nodeMatchText(card).includes(q);
    card.classList.toggle("hidden", !hit);
    if (hit) totalVisible += 1;
  });
  root.querySelectorAll(".theme-grid").forEach((grid) => {
    const groupEl = grid.closest("[data-search-group]");
    const groupKey = (groupEl?.dataset?.searchGroup || "").toLowerCase();
    const groupMatch = Boolean(groupKey && groupKey.includes(q));
    let any = false;
    grid.querySelectorAll(".theme-preview-card").forEach((tc) => {
      const hit = groupMatch || nodeMatchText(tc).includes(q);
      tc.classList.toggle("hidden", !hit);
      if (hit) any = true;
    });
    grid.classList.toggle("hidden", !any);
    if (any) totalVisible += 1;
  });
  root.querySelectorAll("[data-search-group]").forEach((grp) => {
    const anyCard = Array.from(grp.querySelectorAll(".card, .theme-grid")).some((el) => !el.classList.contains("hidden"));
    grp.classList.toggle("hidden", !anyCard);
  });
  let emptyEl = root.querySelector("#settings-search-empty");
  if (totalVisible === 0) {
    if (!emptyEl) {
      emptyEl = document.createElement("div");
      emptyEl.id = "settings-search-empty";
      emptyEl.className = "card settings-search-empty";
      root.appendChild(emptyEl);
    }
    emptyEl.textContent = `No settings matched "${settingsFilter.trim()}".`;
  } else if (emptyEl) {
    emptyEl.remove();
  }
}

function updateSettingsRailState() {
  const rail = ov.querySelector(".settings-rail");
  if (!rail) return;
  let activeBtn = null;
  rail.querySelectorAll("[data-set-cat]").forEach((b) => {
    const isAct = b.dataset.setCat === activeSettingsCat;
    b.classList.toggle("active", isAct);
    if (isAct) activeBtn = b;
  });
  if (activeBtn && typeof activeBtn.scrollIntoView === "function") {
    activeBtn.scrollIntoView({ block: "nearest", inline: "nearest" });
  }
  const backBtn = document.getElementById("ov-back");
  if (backBtn) backBtn.disabled = settingsHistory.length === 0;
}

function renderSettingsPane(scrollMode = "preserve") {
  const pane = document.getElementById("settings-pane");
  const mainEl = document.getElementById("settings-main");
  if (!pane || !mainEl) return;
  const savedScroll = mainEl.scrollTop;
  const q = settingsFilter.trim();
  let html = "";
  if (q) {
    html = `
      <div id="settings-search-all">
        ${renderSettingsCoreSections()}
        <div class="settings-search-group">${renderThemesContent()}</div>
        <div class="settings-search-group">${renderExtensionsContent()}</div>
        <div class="settings-search-group">${renderRamContent()}</div>
      </div>`;
  } else if (activeSettingsCat === "themes") {
    html = renderThemesContent();
  } else if (activeSettingsCat === "extensions") {
    html = renderExtensionsContent();
  } else if (activeSettingsCat === "ram") {
    html = renderRamContent();
  } else {
    html = renderSettingsCoreSections();
  }
  pane.innerHTML = html;
  wireGlassSelects(pane);
  wirePickTargets(pane);
  if (q) {
    wireSettingsCoreHandlers(pane);
    wireThemesHandlers(pane);
    wireExtensionsHandlers(pane);
    wireRamHandlers(pane);
    applySettingsSearchFilter(pane);
  } else if (activeSettingsCat === "themes") {
    wireThemesHandlers(pane);
  } else if (activeSettingsCat === "extensions") {
    wireExtensionsHandlers(pane);
  } else if (activeSettingsCat === "ram") {
    wireRamHandlers(pane);
  } else {
    wireSettingsCoreHandlers(pane);
  }
  updateSettingsRailState();

  if (scrollMode !== "preserve") {
    pulseSoftFade(pane);
  }
  settingsProgrammaticScrollUntil = Date.now() + 200;
  if (scrollMode === "top" || (q && scrollMode !== "preserve")) {
    mainEl.scrollTop = 0;
  } else if (scrollMode === "preserve") {
    mainEl.scrollTop = savedScroll;
  } else if (scrollMode === "section") {
    if (SETTINGS_EMBEDDED_VIEWS.has(activeSettingsCat)) {
      mainEl.scrollTop = settingsScrollBySection[activeSettingsCat] ?? 0;
    } else if (activeSettingsCat === "set-sec-general") {
      mainEl.scrollTop = 0;
    } else {
      const target = document.getElementById(activeSettingsCat);
      if (target) {
        const delta = target.getBoundingClientRect().top - mainEl.getBoundingClientRect().top + mainEl.scrollTop - 8;
        mainEl.scrollTop = Math.max(0, delta);
      }
    }
  } else if (scrollMode === "restore") {
    if (settingsScrollBySection[activeSettingsCat] !== undefined) {
      mainEl.scrollTop = settingsScrollBySection[activeSettingsCat];
    } else if (!SETTINGS_EMBEDDED_VIEWS.has(activeSettingsCat) && activeSettingsCat !== "set-sec-general") {
      const target = document.getElementById(activeSettingsCat);
      if (target) {
        const delta = target.getBoundingClientRect().top - mainEl.getBoundingClientRect().top + mainEl.scrollTop - 8;
        mainEl.scrollTop = Math.max(0, delta);
      }
    } else {
      mainEl.scrollTop = 0;
    }
  }
}

function selectSettingsSection(nextCat, { pushHistory = true, fromBack = false, syncHost = true, clearSearch = true } = {}) {
  const mainEl = document.getElementById("settings-main");
  const prevCat = activeSettingsCat;
  const prevWasSearch = Boolean(settingsFilter.trim());
  const prevWasPanel = SETTINGS_EMBEDDED_VIEWS.has(prevCat);
  const nextIsPanel = SETTINGS_EMBEDDED_VIEWS.has(nextCat);

  if (mainEl && !prevWasSearch) {
    settingsScrollBySection[prevCat] = mainEl.scrollTop;
  }
  if (pushHistory && nextCat !== prevCat) {
    settingsHistory.push(prevCat);
    if (settingsHistory.length > 40) settingsHistory.shift();
  }
  activeSettingsCat = nextCat;
  currentView = viewForSettingsCat(nextCat);
  lastRenderedView = currentView;
  if (clearSearch && settingsFilter) {
    settingsFilter = "";
    const inp = document.getElementById("set-search");
    if (inp) inp.value = "";
  }
  if (syncHost) post("sync_overlay_view", { view: currentView });
  if (nextCat === "extensions" && !extDataLoaded) {
    post("get_extensions");
    post("get_user_scripts");
  }
  if (!ov.querySelector(".settings-layout")) {
    mountSettingsShell(fromBack ? "restore" : "section");
    return;
  }
  if (!prevWasSearch && !prevWasPanel && !nextIsPanel && !fromBack) {
    updateSettingsRailState();
    const target = document.getElementById(nextCat);
    if (mainEl) {
      if (nextCat !== prevCat) {
        pulseSoftFade(document.getElementById("settings-pane"));
      }
      settingsProgrammaticScrollUntil = Date.now() + 200;
      if (nextCat === "set-sec-general") {
        mainEl.scrollTop = 0;
      } else if (target) {
        const delta = target.getBoundingClientRect().top - mainEl.getBoundingClientRect().top + mainEl.scrollTop - 8;
        mainEl.scrollTop = Math.max(0, delta);
      }
      settingsScrollBySection[nextCat] = mainEl.scrollTop;
    }
    return;
  }
  renderSettingsPane(fromBack ? "restore" : "section");
}

function handleSettingsBack() {
  if (settingsHistory.length > 0) {
    const prev = settingsHistory.pop();
    selectSettingsSection(prev, { pushHistory: false, fromBack: true, syncHost: true });
  } else {
    post("close_overlay");
  }
}

function mountSettingsShell(scrollMode = "section") {
  ov.innerHTML = `${renderPageBar()}<main class="ov-body settings-wide">${renderSettingsShell()}</main><div class="ov-scroll-fade" aria-hidden="true"></div>`;
  const closeBtn = document.getElementById("ov-close");
  if (closeBtn) closeBtn.onclick = () => { settingsHistory = []; post("close_overlay"); };
  const backBtn = document.getElementById("ov-back");
  if (backBtn) backBtn.onclick = () => handleSettingsBack();
  ov.querySelectorAll("[data-set-cat]").forEach((btn) => {
    btn.onclick = () => selectSettingsSection(btn.dataset.setCat, { pushHistory: true, syncHost: true, clearSearch: true });
  });
  const setSearch = document.getElementById("set-search");
  if (setSearch) {
    setSearch.oninput = (e) => {
      const next = e.target.value;
      const hadQ = Boolean(settingsFilter.trim());
      settingsFilter = next;
      const hasQ = Boolean(next.trim());
      if (hasQ && !extDataLoaded) {
        post("get_extensions");
        post("get_user_scripts");
      }
      if (!hadQ && hasQ) {
        const mainEl = document.getElementById("settings-main");
        if (mainEl) settingsScrollBySection[activeSettingsCat] = mainEl.scrollTop;
        renderSettingsPane("top");
      } else if (hadQ && !hasQ) {
        renderSettingsPane("restore");
      } else if (hasQ) {
        const pane = document.getElementById("settings-pane");
        if (pane) {
          if (!pane.querySelector("#settings-search-all")) renderSettingsPane("top");
          else {
            applySettingsSearchFilter(pane);
            const mainEl = document.getElementById("settings-main");
            if (mainEl) mainEl.scrollTop = 0;
          }
        }
      }
    };
  }
  renderSettingsPane(scrollMode);
  const mainEl = document.getElementById("settings-main");
  if (mainEl) {
    mainEl.addEventListener("scroll", () => {
      if (Date.now() < settingsProgrammaticScrollUntil) return;
      if (settingsFilter.trim()) return;
      if (SETTINGS_EMBEDDED_VIEWS.has(activeSettingsCat)) return;
      let nextCat = "set-sec-general";
      if (mainEl.scrollTop > 12) {
        const threshold = mainEl.getBoundingClientRect().top + 48;
        for (const [id] of SETTINGS_CORE_CATS) {
          const el = document.getElementById(id);
          if (el && el.getBoundingClientRect().top <= threshold) {
            nextCat = id;
          }
        }
      }
      if (nextCat !== activeSettingsCat) {
        activeSettingsCat = nextCat;
        updateSettingsRailState();
      }
    }, { passive: true });
  }
  const railEl = ov.querySelector(".settings-rail");
  if (settingsRailResizeObs) {
    settingsRailResizeObs.disconnect();
    settingsRailResizeObs = null;
  }
  if (railEl && typeof ResizeObserver !== "undefined") {
    settingsRailResizeObs = new ResizeObserver(() => {
      const act = railEl.querySelector(".settings-cat-btn.active");
      if (act && typeof act.scrollIntoView === "function") {
        act.scrollIntoView({ block: "nearest", inline: "nearest" });
      }
    });
    settingsRailResizeObs.observe(railEl);
  }
  lastRenderedView = currentView;
}

function render() {
  if (state) {
    if (state.os_name) applyOs(state.os_name);
    applyTheme(state.settings, state.active_custom_theme, state.supports_native_glass);
  }
  if (isSettingsView(currentView)) {
    if (ov.querySelector(".settings-layout")) {
      renderSettingsPane("preserve");
    } else {
      mountSettingsShell(settingsFilter.trim() ? "top" : "section");
    }
    lastRenderedView = currentView;
    return;
  }
  if (currentView === "welcome") {
    const existingStage = ov.querySelector(".welcome-stage");
    if (existingStage && lastRenderedView === "welcome") {
      const vp = document.getElementById("welcome-viewport");
      const bar = document.getElementById("welcome-step-bar");
      const stepChanged = lastWelcomeStep !== welcomeStep;
      if (vp) {
        vp.innerHTML = renderWelcomeViewport();
        if (stepChanged) {
          vp.scrollTop = 0;
          pulseSoftFade(vp.firstElementChild);
        }
      }
      if (bar) bar.innerHTML = renderWelcomeStepBarInner();
      lastWelcomeStep = welcomeStep;
      wireWelcomeHandlers();
      return;
    }
    ov.innerHTML = `<main class="ov-body full-bleed">${renderWelcome()}</main><div class="ov-scroll-fade" aria-hidden="true"></div>`;
    lastWelcomeStep = welcomeStep;
    lastRenderedView = "welcome";
    wireWelcomeHandlers();
    return;
  }
  const prevScroll = ov.querySelector(".ov-body")?.scrollTop || 0;
  let body = "";
  let fullBleed = false;
  if (currentView === "home") { body = renderHome(); fullBleed = false; }
  else if (currentView === "tabs") body = renderAllTabs();
  else if (currentView === "downloads") body = renderDownloads();
  else if (currentView === "site") body = renderSiteControls();
  else if (currentView === "migrate") body = renderMigrate();
  else if (currentView === "vault") body = renderVault();
  else if (currentView === "history") body = renderHistory();
  else if (currentView === "parity") body = renderParity();
  else if (currentView === "gecko_preparing") body = renderGeckoPreparing();
  else if (currentView === "whatsnew") body = renderWhatsNew();
  else { body = renderWelcome(); fullBleed = true; }

  ov.innerHTML = `${currentView === "welcome" ? "" : renderPageBar()}<main class="ov-body ${fullBleed ? "full-bleed" : ""}">${body}</main><div class="ov-scroll-fade" aria-hidden="true"></div>`;
  wireGlassSelects(ov);
  wirePickTargets(ov);

  document.getElementById("ov-close").onclick = () => post("close_overlay");

  if (currentView === "home") {
    const hs = document.getElementById("home-search");
    const hf = document.getElementById("home-search-form");
    let homeOmniTimer = 0;
    if (hs) {
      hs.oninput = (e) => {
        homeSearchDraft = e.target.value;
        homeOmniIdx = -1;
        clearTimeout(homeOmniTimer);
        const q = homeSearchDraft.trim();
        homeOmniTimer = setTimeout(() => post("omnibox_query", { source: "home", query: q }), 65);
      };
      hs.onkeydown = (e) => {
        const drop = document.getElementById("home-omni-drop");
        if (e.key === "ArrowDown" && homeOmniItems.length && drop && !drop.classList.contains("hidden")) {
          e.preventDefault();
          homeOmniIdx = (homeOmniIdx + 1) % homeOmniItems.length;
          drop.querySelectorAll(".omni-item").forEach((el, idx) => el.classList.toggle("selected", idx === homeOmniIdx));
        } else if (e.key === "ArrowUp" && homeOmniItems.length && drop && !drop.classList.contains("hidden")) {
          e.preventDefault();
          homeOmniIdx = (homeOmniIdx - 1 + homeOmniItems.length) % homeOmniItems.length;
          drop.querySelectorAll(".omni-item").forEach((el, idx) => el.classList.toggle("selected", idx === homeOmniIdx));
        } else if (e.key === "Enter" && e.altKey && hs.value.trim()) {
          e.preventDefault();
          const q = hs.value.trim();
          homeSearchDraft = "";
          drop?.classList.add("hidden");
          post("split_search", { query: q });
        } else if (e.key === "Enter" && homeOmniIdx >= 0 && homeOmniItems[homeOmniIdx]) {
          e.preventDefault();
          const pick = homeOmniItems[homeOmniIdx];
          homeOmniIdx = -1;
          homeSearchDraft = "";
          drop?.classList.add("hidden");
          if (pick.tab_id) post("activate_tab", { tab_id: pick.tab_id });
          else post("navigate", { url: pick.url });
        } else if (e.key === "Escape") {
          homeOmniIdx = -1;
          drop?.classList.add("hidden");
        }
      };
      hs.onblur = () => {
        homeOmniIdx = -1;
        setTimeout(() => document.getElementById("home-omni-drop")?.classList.add("hidden"), 160);
      };
    }
    const splitSearchBtn = document.getElementById("home-split-search");
    if (splitSearchBtn && hs) {
      splitSearchBtn.onclick = () => {
        const val = hs.value.trim();
        if (!val) { hs.focus(); return; }
        homeSearchDraft = "";
        document.getElementById("home-omni-drop")?.classList.add("hidden");
        post("split_search", { query: val });
      };
    }
    if (hf && hs) {
      hf.onsubmit = (e) => {
        e.preventDefault();
        const val = hs.value.trim();
        if (!val) return;
        homeSearchDraft = "";
        document.getElementById("home-omni-drop")?.classList.add("hidden");
        post("navigate", { url: val });
      };
    }
    ov.querySelectorAll("[data-home-bang]").forEach((b) => {
      b.onclick = () => {
        const prefix = `${b.dataset.homeBang} `;
        homeSearchDraft = prefix;
        if (hs) {
          hs.value = prefix;
          hs.focus();
          hs.setSelectionRange(prefix.length, prefix.length);
        }
      };
    });
    ov.querySelectorAll("[data-home-tab]").forEach((b) => {
      b.onclick = () => post("activate_tab", { tab_id: b.dataset.homeTab });
    });
    ov.querySelectorAll("[data-open-url]").forEach((b) => {
      b.onclick = () => post("new_tab", { url: b.dataset.openUrl });
    });
    const newTabFn = () => post("new_tab_focus");
    const dialAdd = document.getElementById("home-dial-add-btn");
    if (dialAdd) dialAdd.onclick = newTabFn;
    const bmImport = document.getElementById("home-bm-import");
    if (bmImport) bmImport.onclick = () => switchView("migrate");
    const coreChip = document.getElementById("home-core-chip");
    if (coreChip) coreChip.onclick = () => switchView("settings", true, undefined, "general");
    const goImport = document.getElementById("home-go-import");
    if (goImport) goImport.onclick = () => switchView("migrate");
    const goBackup = document.getElementById("home-go-backup");
    if (goBackup) goBackup.onclick = () => switchView("settings", true, undefined, "vault");
  } else if (currentView === "tabs") {
    const tf = document.getElementById("tabs-filter");
    if (tf) {
      tf.oninput = (e) => {
        tabsFilter = e.target.value;
        const pos = tf.selectionStart;
        render();
        const next = document.getElementById("tabs-filter");
        if (next) { next.focus(); next.setSelectionRange(pos, pos); }
      };
    }
    const snapSave = document.getElementById("snap-save-btn");
    if (snapSave) {
      snapSave.onclick = () => {
        const name = document.getElementById("snap-name")?.value.trim() || "";
        post("save_snapshot", { name });
      };
    }
    ov.querySelectorAll("[data-snap-restore]").forEach((b) => {
      b.onclick = () => post("restore_snapshot", { id: b.dataset.snapRestore });
    });
    ov.querySelectorAll("[data-snap-del]").forEach((b) => {
      b.onclick = () => post("delete_snapshot", { id: b.dataset.snapDel });
    });
    const pkExp = document.getElementById("pack-export-btn");
    if (pkExp) pkExp.onclick = () => {
      packFeedback = ""; packError = "";
      post("export_workspace_pack", { path: document.getElementById("pack-path")?.value.trim() || "" });
    };
    const pkImp = document.getElementById("pack-import-btn");
    if (pkImp) pkImp.onclick = () => {
      packFeedback = ""; packError = "";
      post("import_workspace_pack", { path: document.getElementById("pack-path")?.value.trim() || "" });
    };
    ov.querySelectorAll("[data-all-tab]").forEach((b) => {
      b.onclick = () => post("activate_tab", { tab_id: b.dataset.allTab });
    });
  } else if (currentView === "downloads") {
    const pickDir = document.getElementById("dl-pick-dir");
    if (pickDir) pickDir.onclick = () => {
      const inp = document.createElement("input");
      inp.id = "dl-dir-hidden";
      inp.className = "hidden";
      ov.appendChild(inp);
      post("pick_file", { target_id: "dl-dir-hidden", folder: true, title: "Choose Download Folder" });
    };
    const rstDir = document.getElementById("dl-reset-dir");
    if (rstDir) rstDir.onclick = () => post("update_settings", { download_dir: "" });
    const askTog = document.getElementById("dl-ask-toggle");
    if (askTog) askTog.onclick = () => post("update_settings", { ask_download_location: !state?.settings?.ask_download_location });
    const clr = document.getElementById("dl-clear");
    if (clr) clr.onclick = () => post("clear_downloads");
    ov.querySelectorAll("[data-dl-open]").forEach((b) => {
      b.onclick = () => post("open_download", { path: b.dataset.dlOpen, reveal: false });
    });
    ov.querySelectorAll("[data-dl-reveal]").forEach((b) => {
      b.onclick = () => post("open_download", { path: b.dataset.dlReveal, reveal: true });
    });
  } else if (currentView === "site") {
    const tab = (state?.tabs || []).find((t) => t.id === state?.active_tab_id);
    const host = tab ? hostFromUrl(tab.url) : "";
    const goHome = document.getElementById("site-go-home");
    if (goHome) goHome.onclick = () => switchView("home");
    const goSet = document.getElementById("site-open-settings");
    if (goSet) goSet.onclick = () => switchView("settings", true, undefined, "privacy");
    if (tab && host) {
      const prefs = (state?.site_prefs || []).find((p) => p.host === host) || {
        host, zoom_pct: 100, dark_page: false, compat_mode: false, cookie_reject: true, zapped_selectors: []
      };
      document.getElementById("site-switch-core").onclick = () => post("switch_engine", { tab_id: tab.id, carry_cookies: true });
      const cmp = document.getElementById("site-compare-cores");
      if (cmp) cmp.onclick = () => post("compare_cores", { url: tab.url });
      document.getElementById("site-always-ff").onclick = () => post("save_domain_route", { pattern: host, engine: "firefox" });
      document.getElementById("site-always-chrome").onclick = () => post("save_domain_route", { pattern: host, engine: "chrome" });
      document.getElementById("site-shield-toggle").onclick = () => post("toggle_site_shield", { host });
      document.getElementById("site-cookie-toggle").onclick = () => post("update_site_prefs", { host, cookie_reject: !prefs.cookie_reject });
      document.getElementById("site-dark-toggle").onclick = () => post("update_site_prefs", { host, dark_page: !prefs.dark_page });
      document.getElementById("site-zoom-out").onclick = () => post("update_site_prefs", { host, zoom_pct: Math.max(50, (prefs.zoom_pct || 100) - 10) });
      document.getElementById("site-zoom-in").onclick = () => post("update_site_prefs", { host, zoom_pct: Math.min(200, (prefs.zoom_pct || 100) + 10) });
      document.getElementById("site-zoom-reset").onclick = () => post("update_site_prefs", { host, zoom_pct: 100 });
      document.getElementById("site-zap-live").onclick = () => post("start_zap_element");
      const zc = document.getElementById("site-zap-clear");
      if (zc) zc.onclick = () => post("update_site_prefs", { host, clear_zaps: true });
      document.getElementById("site-zap-add").onclick = () => {
        const sel = document.getElementById("site-zap-sel").value.trim();
        if (sel) post("update_site_prefs", { host, add_zap: sel });
      };
      document.getElementById("site-compat-toggle").onclick = () => post("update_site_prefs", { host, compat_mode: !prefs.compat_mode });
      ov.querySelectorAll("[data-boost-font]").forEach((b) => {
        b.onclick = () => post("update_site_prefs", { host, font_override: b.dataset.boostFont });
      });
      ov.querySelectorAll("[data-boost-tint]").forEach((b) => {
        b.onclick = () => post("update_site_prefs", { host, page_tint: b.dataset.boostTint });
      });
      const bApply = document.getElementById("site-boost-apply");
      if (bApply) {
        bApply.onclick = () => post("update_site_prefs", { host, custom_css: document.getElementById("site-boost-css")?.value || "" });
      }
      const bReset = document.getElementById("site-boost-reset");
      if (bReset) {
        bReset.onclick = () => post("update_site_prefs", { host, reset_boost: true });
      }
      ov.querySelectorAll("[data-ram-policy]").forEach((b) => {
        b.onclick = () => post("update_site_prefs", { host, ram_policy: b.dataset.ramPolicy });
      });
      const clrSite = document.getElementById("site-clear-data");
      if (clrSite) clrSite.onclick = () => post("clear_site_data", { host });
      ov.querySelectorAll("[data-perm-kind]").forEach((sel) => {
        sel.addEventListener("change", (e) => {
          const val = e.detail?.value ?? sel.value;
          post("set_site_permission", { host, permission: sel.dataset.permKind, setting: val });
        });
      });
      const rstPerms = document.getElementById("site-reset-perms");
      if (rstPerms) rstPerms.onclick = () => post("reset_site_permissions", { host });
    }
  } else if (currentView === "welcome") {
    wireWelcomeHandlers();
  } else if (currentView === "migrate") {
    document.getElementById("mig-scan").onclick = () => { migBusy = true; render(); post("migration_detect"); };
    const undo = document.getElementById("mig-undo");
    if (undo) undo.onclick = () => post("migration_undo");
    ov.querySelectorAll("[data-prof]").forEach((el) => {
      el.onclick = () => {
        selectedProfile = detectedProfiles.find((p) => p.profile_path === el.dataset.prof);
        migrationResult = null;
        post("migration_preview", { profile_path: el.dataset.prof });
        render();
      };
    });
    document.getElementById("mig-preview-custom").onclick = () => {
      const path = document.getElementById("mig-custom-path").value.trim();
      if (path) {
        migBusy = true;
        render();
        post("migration_preview", { profile_path: path });
      }
    };
    const runBtn = document.getElementById("mig-run");
    if (runBtn && previewData) {
      runBtn.onclick = () => {
        post("migration_run", {
          profile_path: previewData.profile_path,
          browser_name: previewData.browser_name,
          engine_family: selectedProfile?.engine_family || "chromium",
          user_data_root: selectedProfile?.user_data_root || undefined,
          import_spaces_and_bookmarks: document.getElementById("opt-bm").checked,
          import_history: document.getElementById("opt-hist").checked,
          import_open_tabs: document.getElementById("opt-tabs").checked,
          import_cookies: document.getElementById("opt-cookies").checked,
          import_passwords: document.getElementById("opt-pw").checked,
          import_autofill: true,
          import_search_engines: document.getElementById("opt-search").checked,
          import_extensions: document.getElementById("opt-ext").checked,
          import_permissions: document.getElementById("opt-perm").checked,
          copy_firefox_profile_data: true,
        });
      };
    }
    document.getElementById("mig-file-btn").onclick = () => {
      const fpath = document.getElementById("mig-file-path").value.trim();
      const kind = document.getElementById("mig-file-kind").value;
      if (fpath) post("migration_import_file", { file_path: fpath, kind });
    };
  } else if (currentView === "vault") {
    document.getElementById("v-save").onclick = () => {
      const origin_url = document.getElementById("v-origin").value.trim();
      const username = document.getElementById("v-user").value.trim();
      const password = document.getElementById("v-pass").value;
      if (origin_url && username && password) {
        post("save_vault_login", { origin_url, username, password });
      }
    };
    ov.querySelectorAll("[data-vault-copy]").forEach((b) => {
      b.onclick = () => post("copy_vault_password", { id: b.dataset.vaultCopy });
    });
    ov.querySelectorAll("[data-vault-del]").forEach((b) => {
      b.onclick = () => post("delete_vault_login", { id: b.dataset.vaultDel });
    });
  } else if (currentView === "history") {
    const hs = document.getElementById("hist-search");
    if (hs) {
      hs.oninput = (e) => {
        histFilter = e.target.value;
        clearTimeout(histSearchTimer);
        histSearchTimer = setTimeout(() => {
          post("get_history", { query: histFilter });
          post("get_bookmarks", { query: histFilter });
        }, 160);
      };
    }
    const clr = document.getElementById("hist-clear-arch");
    if (clr) clr.onclick = () => post("clear_archived");
    const expBm = document.getElementById("hist-export-bm");
    if (expBm) expBm.onclick = () => post("export_bookmarks");
    const expCsv = document.getElementById("hist-export-csv");
    if (expCsv) expCsv.onclick = () => post("export_history");
    ov.querySelectorAll("[data-arch-restore]").forEach((b) => { b.onclick = () => post("restore_archived", { id: b.dataset.archRestore }); });
    ov.querySelectorAll("[data-bm-del]").forEach((b) => { b.onclick = () => post("delete_bookmark", { id: b.dataset.bmDel }); });
    ov.querySelectorAll("[data-open-url]").forEach((b) => { b.onclick = () => post("new_tab", { url: b.dataset.openUrl }); });
  } else if (currentView === "parity") {
    const rr = document.getElementById("parity-rerun");
    if (rr) rr.onclick = () => post("run_parity_check");
    const sn = document.getElementById("parity-save-note");
    if (sn) sn.onclick = () => post("save_parity_to_note");
  } else if (currentView === "gecko_preparing") {
    const gpRetry = document.getElementById("gp-retry");
    if (gpRetry) gpRetry.onclick = () => post("gecko_retry_setup", { override_metered: gpRetry.dataset.overrideMetered === "1" });
    const gpOpen = document.getElementById("gp-open-primary");
    if (gpOpen) gpOpen.onclick = () => post("gecko_open_in_primary", {});
  } else if (currentView === "whatsnew") {
    const wnSet = document.getElementById("wn-settings");
    if (wnSet) wnSet.onclick = () => switchView("settings");
    const wnHome = document.getElementById("wn-home");
    if (wnHome) wnHome.onclick = () => switchView("home");
  }
  const bodyEl = ov.querySelector(".ov-body");
  if (bodyEl) {
    if (currentView === lastRenderedView && prevScroll > 0) bodyEl.scrollTop = prevScroll;
    else bodyEl.scrollTop = 0;
  }
  lastRenderedView = currentView;
}

function switchView(v, syncHost = true, step = undefined, filter = undefined, focusSearch = true) {
  const prevView = currentView;
  feedbackMsg = "";
  if (isSettingsView(v)) {
    const rawFilter = typeof filter === "string" ? filter.trim() : "";
    const aliasKey = rawFilter.toLowerCase();
    const aliasTarget = SETTINGS_SECTION_ALIASES[aliasKey] || "";
    const isAlias = Boolean(aliasTarget);
    let targetCat = "set-sec-general";
    if (SETTINGS_EMBEDDED_VIEWS.has(v)) {
      targetCat = v;
    } else if (isAlias) {
      targetCat = aliasTarget;
    } else if (rawFilter) {
      targetCat = "set-sec-general";
    } else if (isSettingsView(prevView) && !SETTINGS_EMBEDDED_VIEWS.has(activeSettingsCat)) {
      targetCat = activeSettingsCat;
    }

    const searchQuery = isAlias ? "" : rawFilter;
    const alreadyMounted = Boolean(ov.querySelector(".settings-layout"));
    if (alreadyMounted) {
      if (searchQuery) {
        settingsFilter = searchQuery;
        const inp = document.getElementById("set-search");
        if (inp) inp.value = searchQuery;
        selectSettingsSection(targetCat, { pushHistory: targetCat !== activeSettingsCat, syncHost, clearSearch: false });
      } else {
        selectSettingsSection(targetCat, { pushHistory: targetCat !== activeSettingsCat, syncHost, clearSearch: true });
      }
      if (aliasKey === "shortcuts") {
        setTimeout(() => document.getElementById("sc-search")?.focus(), 40);
      }
      return;
    }

    settingsHistory = [];
    activeSettingsCat = targetCat;
    currentView = v;
    settingsFilter = searchQuery;
    if (syncHost) post("sync_overlay_view", { view: v });
    if (targetCat === "extensions" || settingsFilter.trim()) {
      post("get_extensions");
      post("get_user_scripts");
    }
    mountSettingsShell(settingsFilter.trim() ? "top" : "section");
    if (aliasKey === "shortcuts") {
      setTimeout(() => document.getElementById("sc-search")?.focus(), 40);
    }
    return;
  }

  currentView = v;
  if (v === "welcome") {
    welcomeStep = Number.isInteger(step) ? Math.max(0, Math.min(7, step)) : 0;
    welcomeSkipConfirm = false;
  }
  if (syncHost) post("sync_overlay_view", { view: v });
  if (v === "home") { post("get_history", { query: "" }); post("get_bookmarks", { query: "" }); }
  if (v === "migrate") post("migration_detect");
  if (v === "vault") post("get_vault");
  if (v === "history") { post("get_archived"); post("get_history", { query: "" }); post("get_bookmarks", { query: "" }); }
  render();
  if (v === "home" && focusSearch) {
    setTimeout(() => document.getElementById("home-search")?.focus(), 0);
  }
}

on("settings_back", () => {
  if (isSettingsView(currentView)) handleSettingsBack();
});
on("view", (d) => {
  initializedView = true;
  if (d.snapshot) state = d.snapshot;
  switchView(d.view || (state?.onboarding_completed ? "home" : "welcome"), false, d.step, d.filter, d.focus_search !== false);
});
on("state", (snap) => {
  state = snap;
  if (snap && snap.update_status !== undefined && snap.update_status !== null) {
    updateStatus = snap.update_status;
  }
  if (snap && snap.update_install !== undefined && snap.update_install !== null) {
    updateInstall = snap.update_install;
  }
  if (snap?.os_name) applyOs(snap.os_name);
  if (!initializedView) {
    initializedView = true;
    currentView = snap.active_overlay || (snap.onboarding_completed ? "home" : "welcome");
    if (SETTINGS_EMBEDDED_VIEWS.has(currentView)) {
      activeSettingsCat = currentView;
    }
    if (currentView === "home") {
      post("get_history", { query: "" });
      post("get_bookmarks", { query: "" });
    } else if (currentView === "extensions") {
      post("get_extensions");
      post("get_user_scripts");
    }
  }
  const active = document.activeElement;
  const selectOpen = Boolean(ov.querySelector('[data-glass-select][aria-expanded="true"]'));
  if (currentView === "home" && !selectOpen && active?.id === "home-search" && state?.active_space_id && state.active_space_id !== lastHomeSpaceId) {
    const savedVal = active.value;
    const savedStart = active.selectionStart;
    const savedEnd = active.selectionEnd;
    homeSearchDraft = savedVal;
    render();
    const nextInput = document.getElementById("home-search");
    if (nextInput) {
      nextInput.value = savedVal;
      nextInput.focus({ preventScroll: true });
      if (typeof savedStart === "number" && typeof savedEnd === "number") {
        nextInput.setSelectionRange(savedStart, savedEnd);
      }
    }
    return;
  }
  if (selectOpen || (active && ov.contains(active) && (active.tagName === "INPUT" || active.tagName === "TEXTAREA"))) {
    applyTheme(state.settings, state.active_custom_theme, state.supports_native_glass);
    return;
  }
  render();
});
on("migration_profiles", (d) => { migBusy = false; detectedProfiles = d.profiles || []; render(); });
on("migration_preview", (d) => { migBusy = false; previewData = d.preview; render(); });
on("migration_done", (d) => { migBusy = false; migrationResult = d.result; render(); });
on("vault_data", (d) => { vaultItems = d.items || []; render(); });
on("ext_error", (d) => { extBusy = false; extError = d?.message || "Extension install failed."; render(); });
on("history_data", (d) => {
  historyItems = d.items || [];
  if (currentView === "home" && document.activeElement?.id === "home-search") {
    const el = document.getElementById("home-recent-list");
    if (el) {
      el.innerHTML = renderHomeRecentHtml();
      el.querySelectorAll("[data-home-tab]").forEach((b) => { b.onclick = () => post("activate_tab", { tab_id: b.dataset.homeTab }); });
      el.querySelectorAll("[data-open-url]").forEach((b) => { b.onclick = () => post("new_tab", { url: b.dataset.openUrl }); });
    }
    return;
  }
  render();
});
on("bookmarks_data", (d) => {
  bookmarkItems = d.items || [];
  if (currentView === "home" && document.activeElement?.id === "home-search") {
    const el = document.getElementById("home-bm-list");
    if (el) {
      el.innerHTML = renderHomeBookmarksHtml();
      el.querySelectorAll("[data-open-url]").forEach((b) => { b.onclick = () => post("new_tab", { url: b.dataset.openUrl }); });
      const bmImport = document.getElementById("home-bm-import");
      if (bmImport) bmImport.onclick = () => switchView("migrate");
    }
    return;
  }
  render();
});
on("archived_data", (d) => { archivedItems = d.items || []; render(); });
on("extensions_data", (d) => {
  extBusy = false;
  extDataLoaded = true;
  extItems = d.items || [];
  if (isSettingsView(currentView) && (activeSettingsCat === "extensions" || settingsFilter.trim())) {
    renderSettingsPane("preserve");
  }
});
on("user_scripts_data", (d) => {
  userScripts = d.items || [];
  if (isSettingsView(currentView) && (activeSettingsCat === "extensions" || settingsFilter.trim())) {
    renderSettingsPane("preserve");
  }
});
on("bundle_result", (d) => {
  if (d?.ok) { bundleFeedback = d.message || "Backup operation complete."; bundleError = ""; }
  else { bundleError = d?.error || "Backup operation failed."; bundleFeedback = ""; }
  render();
});
on("pack_result", (d) => {
  if (d?.ok) { packFeedback = d.message || "Workspace pack operation complete."; packError = ""; }
  else { packError = d?.error || "Workspace pack operation failed."; packFeedback = ""; }
  render();
});
on("update_status", (d) => {
  updateChecking = false;
  updateStatus = d;
  if (isSettingsView(currentView)) renderSettingsPane("preserve");
});
on("update_install", (d) => {
  updateInstall = d;
  if (isSettingsView(currentView)) renderSettingsPane("preserve");
});
on("picked_file", (d) => {
  if (d?.target_id === "dl-dir-hidden" && d?.path) {
    post("update_settings", { download_dir: d.path });
    return;
  }
  const el = d?.target_id ? document.getElementById(d.target_id) : null;
  if (el && d?.path) {
    el.value = d.path;
    el.dispatchEvent(new Event("input", { bubbles: true }));
  }
});
on("omnibox_results", (d) => {
  const drop = document.getElementById("home-omni-drop");
  if (!drop) return;
  const items = d?.results || [];
  homeOmniItems = items;
  homeOmniIdx = -1;
  if (!items.length) { drop.classList.add("hidden"); drop.innerHTML = ""; return; }
  drop.innerHTML = items.map((r) => `
    <button class="omni-item" type="button" data-omni-url="${esc(r.url)}" data-omni-tab="${esc(r.tab_id || "")}">
      <div class="omni-item-body">
        <div class="omni-item-title">${esc(r.title)}</div>
        <div class="omni-item-sub">${esc(r.subtitle)}</div>
      </div>
      <span class="pill-tag">${esc(r.kind)}</span>
    </button>`).join("");
  drop.classList.remove("hidden");
  drop.querySelectorAll(".omni-item").forEach((b) => {
    b.onmousedown = (e) => {
      e.preventDefault();
      homeOmniIdx = -1;
      drop.classList.add("hidden");
      if (b.dataset.omniTab) post("activate_tab", { tab_id: b.dataset.omniTab });
      else post("navigate", { url: b.dataset.omniUrl });
      document.getElementById("home-search")?.blur();
    };
  });
});
on("toast", (d) => {
  feedbackMsg = d?.message || "";
  const active = document.activeElement;
  const selectOpen = Boolean(ov.querySelector('[data-glass-select][aria-expanded="true"]'));
  if (selectOpen || (active && ov.contains(active) && (active.tagName === "INPUT" || active.tagName === "TEXTAREA"))) {
    return;
  }
  render();
});

window.addEventListener("keydown", (e) => {
  const active = document.activeElement;
  if (e.key === "Escape") {
    if (active && (active.tagName === "INPUT" || active.tagName === "TEXTAREA" || active.tagName === "SELECT")) {
      active.blur();
    } else {
      post("close_overlay");
    }
    return;
  }
  if (currentView !== "welcome" || e.metaKey || e.ctrlKey || e.altKey) return;
  if (active && (active.tagName === "INPUT" || active.tagName === "TEXTAREA" || active.tagName === "SELECT" || active.tagName === "BUTTON" || active.getAttribute("role") === "switch")) {
    return;
  }
  if (e.key === "ArrowRight" && welcomeStep < 7) {
    e.preventDefault();
    welcomeStep += 1;
    welcomeSkipConfirm = false;
    render();
  } else if (e.key === "ArrowLeft" && welcomeStep > 0) {
    e.preventDefault();
    welcomeStep -= 1;
    welcomeSkipConfirm = false;
    render();
  }
});

post("init");

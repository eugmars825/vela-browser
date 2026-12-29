import { icon, primaryEngineIcon } from "./icons.js";
import { applyOs, applyTheme, on, post } from "./ipc.js";

const input = document.getElementById("cmd-input");
const resultsEl = document.getElementById("cmd-results");
const iconSlot = document.getElementById("cmd-icon");
iconSlot.innerHTML = icon("search");

const QUICK_ACTIONS = [
  { kind: "action", title: "Open Home Page", subtitle: "> home", action: "open_overlay", view: "home" },
  { kind: "action", title: "All Tabs Across Spaces", subtitle: "> tabs", action: "open_overlay", view: "tabs" },
  { kind: "action", title: "Compare Chrome vs Firefox Split", subtitle: "> compare cores", action: "compare_cores" },
  { kind: "action", title: "Compare Chrome vs Firefox Parity", subtitle: "> parity", action: "run_parity_check" },
  { kind: "action", title: "Capture Page Screenshot (Ctrl+Shift+S)", subtitle: "> screenshot", action: "capture_page" },
  { kind: "action", title: "Swap Split View Panes", subtitle: "> swap split", action: "swap_split" },
  { kind: "action", title: "Save Workspace Snapshot", subtitle: "> save snapshot", action: "save_snapshot" },
  { kind: "action", title: "New Browser Window (Ctrl+N)", subtitle: "> new window", action: "new_window" },
  { kind: "action", title: "Sleep Idle Tabs (>10m)", subtitle: "> sleep stale", action: "sleep_stale_tabs" },
  { kind: "action", title: "Toggle Split Scroll Sync", subtitle: "> sync scroll", action: "toggle_sync_scroll" },
  { kind: "action", title: "Clip Page to Encrypted Note", subtitle: "> clip to note", action: "clip_page_to_note" },
  { kind: "action", title: "Distill Page to Encrypted Note", subtitle: "> distill", action: "distill_page_to_note" },
  { kind: "action", title: "Print / Save as PDF (Ctrl+P)", subtitle: "> print", action: "print_page" },
  { kind: "action", title: "Toggle Fullscreen (F11)", subtitle: "> fullscreen", action: "toggle_fullscreen" },
  { kind: "action", title: "Toggle Focus Curtain (Ctrl+Shift+F)", subtitle: "> focus mode", action: "toggle_focus_mode" },
  { kind: "action", title: "Toggle Link-to-Right Split Mode", subtitle: "> link to right", action: "toggle_link_to_right" },
  { kind: "action", title: "Clear Site Data & Privacy X-Ray", subtitle: "> clear site data", action: "open_overlay", view: "site" },
  { kind: "action", title: "Export Workspace Pack (.vela-pack)", subtitle: "> export pack", action: "export_workspace_pack" },
  { kind: "action", title: "Open Developer Tools (F12)", subtitle: "> devtools", action: "open_devtools" },
  { kind: "action", title: "Open Downloads", subtitle: "> downloads", action: "open_overlay", view: "downloads" },
  { kind: "action", title: "Toggle Private Space", subtitle: "> private space", action: "toggle_private_space" },
  { kind: "action", title: "Bookmark Current Page", subtitle: "> bookmark page", action: "toggle_bookmark" },
  { kind: "action", title: "Export Encrypted Backup (.vela-vault)", subtitle: "> backup", action: "open_overlay", view: "settings" },
  { kind: "action", title: "Site Controls & Core Routing", subtitle: "> site", action: "open_overlay", view: "site" },
  { kind: "action", title: "Toggle Reader Mode", subtitle: "> reader", action: "toggle_reader_mode" },
  { kind: "action", title: "Find on Page", subtitle: "> find", action: "open_find" },
  { kind: "action", title: "Zap Page Element", subtitle: "> zap", action: "start_zap_element" },
  { kind: "action", title: "Split View (Chrome + Firefox)", subtitle: "> split", action: "toggle_split" },
  { kind: "action", title: "Toggle Encrypted Notes", subtitle: "> notes", action: "toggle_notes" },
  { kind: "action", title: "Open Mini Window", subtitle: "> mini", action: "open_mini_window" },
  { kind: "action", title: "Open Settings", subtitle: "> settings", action: "open_overlay", view: "settings" },
  { kind: "action", title: "Open Themes & Custom Builder", subtitle: "> themes", action: "open_overlay", view: "themes" },
  { kind: "action", title: "Open Memory & RAM", subtitle: "> memory ram", action: "open_overlay", view: "ram" },
  { kind: "action", title: "Zoom Interface In", subtitle: "> zoom interface in", action: "set_ui_zoom", payload: { delta: 1 } },
  { kind: "action", title: "Zoom Interface Out", subtitle: "> zoom interface out", action: "set_ui_zoom", payload: { delta: -1 } },
  { kind: "action", title: "Reset Interface Zoom (100%)", subtitle: "> zoom interface reset", action: "set_ui_zoom", payload: { reset: true } },
  { kind: "action", title: "Open Extensions Manager", subtitle: "> extensions", action: "open_overlay", view: "extensions" },
  { kind: "action", title: "Import Old Browser Data", subtitle: "> import", action: "open_overlay", view: "migrate" },
  { kind: "action", title: "Switch Active Tab Core", subtitle: "> switch core", action: "switch_engine" },
  { kind: "action", title: "Hibernate Idle Tabs & Trim RAM", subtitle: "> trim", action: "trim_ram" },
  { kind: "action", title: "Open History & Archive (Ctrl+Y)", subtitle: "> history", action: "open_overlay", view: "history" },
  { kind: "action", title: "Copy Clean Link (Ctrl+Alt+Shift+C)", subtitle: "> copy clean link", action: "copy_clean_url" },
  { kind: "action", title: "Paste and Go (Ctrl+Shift+V)", subtitle: "> paste and go", action: "paste_and_go" },
  { kind: "action", title: "Copy Link as Markdown (Ctrl+Alt+C)", subtitle: "> copy markdown", action: "copy_active_url_markdown" },
  { kind: "action", title: "Keep Window on Top", subtitle: "> keep on top", action: "toggle_always_on_top" },
  { kind: "action", title: "Open File...", subtitle: "> open file", action: "open_file" },
  { kind: "action", title: "Save Page As...", subtitle: "> save page as", action: "save_page_as" },
  { kind: "action", title: "Export Page as PDF...", subtitle: "> export pdf", action: "export_pdf" },
  { kind: "action", title: "Export Bookmarks (.html)", subtitle: "> export bookmarks", action: "export_bookmarks" },
  { kind: "action", title: "Export History (.csv)", subtitle: "> export history", action: "export_history" },
  { kind: "action", title: "Reload From Origin", subtitle: "> hard reload", action: "nav_hard_reload" },
  { kind: "action", title: "JavaScript Console", subtitle: "> console", action: "open_devtools" },
  { kind: "action", title: "Inspect Element", subtitle: "> inspect element", action: "open_devtools" },
  { kind: "action", title: "Picture-in-Picture", subtitle: "> pip floating video", action: "toggle_pip" },
  { kind: "action", title: "Rename Active Tab", subtitle: "> rename tab", action: "rename_active_tab" },
  { kind: "action", title: "What's New in Vela", subtitle: "> whats new release notes", action: "open_overlay", view: "whatsnew" },
  { kind: "action", title: "Check for Updates", subtitle: "> updates", action: "check_for_updates" },
];

const FIREFOX_ONLY_ACTIONS = new Set(["compare_cores", "run_parity_check", "switch_engine"]);

let results = [];
let selectedIdx = 0;
let inOmniMode = false;
let modKey = "Ctrl";
let cmdOsName = "";
let firefoxAvailable = true;

function esc(s) {
  return String(s || "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}

function effectiveOsName(osName) {
  if (osName !== undefined && osName !== null && String(osName).trim() !== "") return String(osName);
  if (cmdOsName) return cmdOsName;
  return typeof document !== "undefined" ? (document.documentElement.dataset.os || document.documentElement.getAttribute("data-os") || "") : "";
}

function availableActions() {
  return firefoxAvailable ? QUICK_ACTIONS : QUICK_ACTIONS.filter((a) => !FIREFOX_ONLY_ACTIONS.has(a.action));
}

function formatCmdTitle(title, osName) {
  let out = String(title || "");
  if (!firefoxAvailable && out === "Split View (Chrome + Firefox)") {
    out = "Split View";
  }
  const osNorm = effectiveOsName(osName).toLowerCase();
  if (modKey === "⌘" || osNorm.includes("mac")) {
    out = out
      .replaceAll("Ctrl+", "⌘+")
      .replaceAll("Alt+", "⌥+")
      .replaceAll("(F11)", "(^⌘F)")
      .replaceAll("(F12)", "(⌥⌘I)")
      .replaceAll("Chrome vs Firefox", "WebKit vs Firefox")
      .replaceAll("Chrome", "WebKit");
  } else if (osNorm.includes("linux")) {
    out = out.replaceAll("Chrome vs Firefox", "WebKitGTK vs Firefox").replaceAll("Chrome", "WebKitGTK");
  }
  return out;
}

function formatCmdSubtitle(sub, osName) {
  const s = String(sub || "");
  const osNorm = effectiveOsName(osName).toLowerCase();
  if (osNorm.includes("mac")) {
    return s.replace(/^chrome\s*·/i, "webkit ·");
  }
  if (osNorm.includes("linux")) {
    return s.replace(/^chrome\s*·/i, "webkitgtk ·");
  }
  return s;
}

function renderResults() {
  if (!results.length) {
    resultsEl.innerHTML = `<div class="empty-center">Type a URL, bang (@g, @ddg, @gh, @yt, @wiki), or &gt; for quick actions.</div>`;
    return;
  }
  const curOs = effectiveOsName();
  resultsEl.innerHTML = results.map((r, i) => {
    const ic = r.engine === "chrome"
      ? primaryEngineIcon(curOs)
      : (r.engine || (r.kind === "bang" ? "search" : r.kind === "action" ? "ramTrim" : "vela"));
    return `
    <button class="cmd-item ${i === selectedIdx ? "selected" : ""}" type="button" data-idx="${i}" role="option" aria-selected="${i === selectedIdx}">
      <span class="text-muted">${icon(ic)}</span>
      <div class="cmd-item-body">
        <div class="cmd-item-title">${esc(formatCmdTitle(r.title, curOs))}</div>
        <div class="cmd-item-sub">${esc(formatCmdSubtitle(r.subtitle, curOs))}</div>
      </div>
      <span class="cmd-badge">${esc(r.kind)}</span>
    </button>`;
  }).join("");
  resultsEl.querySelectorAll(".cmd-item").forEach((b) => {
    b.onmousedown = (e) => {
      if (inOmniMode) {
        e.preventDefault();
        submitIndex(Number(b.dataset.idx));
      }
    };
    b.onclick = () => {
      if (!inOmniMode) submitIndex(Number(b.dataset.idx));
    };
  });
}

function submitIndex(i) {
  const item = results[i];
  if (item && item.kind === "action") {
    post("close_command_bar");
    post(item.action, item.payload || (item.view ? { view: item.view } : {}));
    return;
  }
  if (item) {
    post("cmd_submit", { url: item.url, tab_id: item.tab_id || undefined });
  } else if (input.value.trim()) {
    post("cmd_submit", { url: input.value.trim() });
  }
}

input.addEventListener("input", () => {
  const q = input.value.trim();
  selectedIdx = 0;
  if (q.startsWith(">")) {
    const filter = q.slice(1).trim().toLowerCase();
    results = availableActions().filter((a) => !filter || formatCmdTitle(a.title).toLowerCase().includes(filter) || a.title.toLowerCase().includes(filter) || a.subtitle.includes(filter));
    renderResults();
    return;
  }
  post("cmd_query", { query: q });
});

input.addEventListener("keydown", (e) => {
  if (e.key === "Escape") post("close_command_bar");
  else if (e.key === "ArrowDown") { e.preventDefault(); selectedIdx = Math.min(results.length - 1, selectedIdx + 1); renderResults(); }
  else if (e.key === "ArrowUp") { e.preventDefault(); selectedIdx = Math.max(0, selectedIdx - 1); renderResults(); }
  else if (e.key === "Enter" && e.altKey && input.value.trim()) {
    e.preventDefault();
    const q = input.value.trim();
    post("close_command_bar");
    post("split_search", { query: q });
  }
  else if (e.key === "Enter") { e.preventDefault(); submitIndex(selectedIdx); }
});

on("open", (data) => {
  inOmniMode = false;
  if (data.os_name) { cmdOsName = data.os_name; applyOs(data.os_name); }
  if (data.mod_key) modKey = data.mod_key;
  if (typeof data.firefox_available === "boolean") firefoxAvailable = data.firefox_available;
  applyTheme({ theme: data.theme || "dust-slant", window_material: data.window_material || "mica", ui_zoom_pct: data.ui_zoom_pct || 100 }, data.custom_theme, data.supports_native_glass);
  document.querySelector(".cmd-input-row")?.classList.remove("hidden");
  results = [...(data.results || []), ...availableActions().slice(0, 4)];
  selectedIdx = 0;
  input.value = "";
  renderResults();
  setTimeout(() => input.focus(), 20);
});

on("omni_mode", (data) => {
  inOmniMode = true;
  if (data.os_name) { cmdOsName = data.os_name; applyOs(data.os_name); }
  if (data.mod_key) modKey = data.mod_key;
  if (typeof data.firefox_available === "boolean") firefoxAvailable = data.firefox_available;
  applyTheme({ theme: data.theme || "dust-slant", window_material: data.window_material || "mica", ui_zoom_pct: data.ui_zoom_pct || 100 }, data.custom_theme, data.supports_native_glass);
  document.querySelector(".cmd-input-row")?.classList.add("hidden");
  results = data.results || [];
  selectedIdx = 0;
  renderResults();
});

on("omni_nav", (data) => {
  if (!results.length) return;
  if (typeof data.delta === "number") {
    selectedIdx = (selectedIdx + data.delta + results.length) % results.length;
    renderResults();
    const cur = results[selectedIdx];
    if (cur) post("omni_preview", { text: cur.url || cur.title || "" });
  } else if (data.accept) {
    submitIndex(selectedIdx);
  }
});

on("results", (data) => {
  const q = input.value.trim().toLowerCase();
  const matchedActions = q.length >= 2
    ? availableActions().filter((a) => formatCmdTitle(a.title).toLowerCase().includes(q) || a.title.toLowerCase().includes(q)).slice(0, 2)
    : [];
  results = [...matchedActions, ...(data.results || [])];
  selectedIdx = 0;
  renderResults();
});

results = availableActions().slice(0, 6);
renderResults();
post("cmd_ready");

import { faviconHtml, icon, primaryEngineIcon } from "./icons.js";
import { applyOs, applyTheme, on, post } from "./ipc.js";

const app = document.getElementById("app");
const toastEl = document.getElementById("toast");
let state = null;
let toastTimer = null;
let toastLeaveTimer = null;
let toastGen = 0;
let colorPickerFolderId = null;
let editingFolderId = null;
let editingSpaceId = null;
let editingTabId = null;
let pocketOpen = false;
let archivedItems = [];
let ctxMenuEl = null;
let shieldPopEl = null;
let pendingRenderAfterBlur = false;
let sbOmniItems = [];
let sbOmniIdx = -1;

function isMacHost() {
  const os = String(state?.os_name || "").toLowerCase();
  return os.includes("mac") || state?.mod_key === "⌘";
}

function isWinHost() {
  const os = String(state?.os_name || "").toLowerCase();
  return os.includes("win") || (!os && !isMacHost());
}

function primaryCoreLabel(short = false) {
  if (isMacHost()) return "WebKit";
  if (!isWinHost()) return "WebKitGTK";
  return short ? "Chrome" : "Chrome Core";
}

function patchRamOnly() {
  const ram = state?.ram || {};
  const total = Number(ram.total_ram_mb || 0);
  const hostMb = Number(ram.host_ram_mb || 0);
  const chromeMb = Number(ram.chrome_ram_mb || 0);
  const ffMb = Number(ram.firefox_ram_mb || 0);
  const denom = Math.max(total, 1);
  const totEl = document.getElementById("ram-total");
  if (totEl) totEl.innerHTML = `${total.toFixed(0)}<span class="ram-unit">MB</span>`;
  const sh = app.querySelector(".ram-seg-host");
  const sc = app.querySelector(".ram-seg-chrome");
  const sf = app.querySelector(".ram-seg-firefox");
  if (sh) sh.style.width = `${Math.round((hostMb / denom) * 100)}%`;
  if (sc) sc.style.width = `${Math.round((chromeMb / denom) * 100)}%`;
  if (sf) sf.style.width = `${Math.round((ffMb / denom) * 100)}%`;
  const wkEl = document.getElementById("ram-primary-val");
  if (wkEl) {
    const pShort = isWinHost() ? "C" : "W";
    wkEl.textContent = `${pShort} ${ram.primary_ram_available === false ? "N/A" : chromeMb.toFixed(0)}`;
  }
}

const FOLDER_COLORS = ["slate", "lavender", "butter", "sage", "terracotta", "indigo", "teal", "rose"];

function esc(s) {
  return String(s || "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}

function cleanHost(url) {
  if (!url || url === "about:blank") return "Search or enter URL...";
  try {
    return new URL(url).hostname || url;
  } catch {
    return url.replace(/^https?:\/\//, "");
  }
}

function dismissToast() {
  const gen = ++toastGen;
  clearTimeout(toastTimer);
  clearTimeout(toastLeaveTimer);
  const reduced = window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  if (reduced) {
    toastEl.classList.remove("toast-leaving");
    toastEl.classList.add("hidden");
    return;
  }
  toastEl.classList.add("toast-leaving");
  toastLeaveTimer = setTimeout(() => {
    if (gen !== toastGen) return;
    toastEl.classList.remove("toast-leaving");
    toastEl.classList.add("hidden");
  }, 180);
}

function showToast(data) {
  if (!data || !data.message) return;
  toastGen += 1;
  clearTimeout(toastTimer);
  clearTimeout(toastLeaveTimer);
  toastEl.classList.remove("toast-leaving");
  toastEl.innerHTML = `<span>${esc(data.message)}</span>` +
    (data.undo_action ? `<button class="toast-undo" type="button" id="toast-undo-btn">Undo</button>` : "");
  toastEl.classList.remove("hidden");
  const btn = document.getElementById("toast-undo-btn");
  if (btn) {
    btn.onclick = () => {
      post(data.undo_action);
      dismissToast();
    };
  }
  toastTimer = setTimeout(dismissToast, 4500);
}

function ensureCtxMenu() {
  if (!ctxMenuEl) {
    ctxMenuEl = document.createElement("div");
    ctxMenuEl.className = "ctx-menu hidden";
    ctxMenuEl.setAttribute("role", "menu");
    document.body.appendChild(ctxMenuEl);
    document.addEventListener("click", () => ctxMenuEl.classList.add("hidden"));
    document.addEventListener("keydown", (e) => {
      if (e.key === "Escape") ctxMenuEl.classList.add("hidden");
    });
  }
  return ctxMenuEl;
}

function ensureShieldPopover() {
  if (!shieldPopEl) {
    shieldPopEl = document.createElement("div");
    shieldPopEl.className = "shield-popover hidden";
    shieldPopEl.id = "shield-popover";
    shieldPopEl.setAttribute("role", "dialog");
    shieldPopEl.setAttribute("aria-label", "Site Tracker Shield");
    document.body.appendChild(shieldPopEl);
    document.addEventListener("click", (e) => {
      if (!shieldPopEl.contains(e.target) && !e.target.closest("#btn-shield")) {
        shieldPopEl.classList.add("hidden");
      }
    });
    document.addEventListener("keydown", (e) => {
      if (e.key === "Escape") shieldPopEl.classList.add("hidden");
    });
  }
  return shieldPopEl;
}

function openShieldPopover(e) {
  e.preventDefault();
  e.stopPropagation();
  const pop = ensureShieldPopover();
  if (!pop.classList.contains("hidden")) {
    pop.classList.add("hidden");
    return;
  }
  const activeTab = state?.tabs?.find((t) => t.id === state?.active_tab_id);
  let host = "";
  try {
    const u = new URL(activeTab?.url || "");
    if (u.protocol === "http:" || u.protocol === "https:") host = u.hostname.replace(/^www\./i, "");
  } catch { host = ""; }
  const globalOn = state?.settings?.adblock_enabled !== false;
  const allowlisted = host ? (state?.adblock_allowlist || []).includes(host) : false;
  const siteOn = globalOn && !allowlisted;
  const blockedDomains = host ? (state?.blocked_by_site?.[host] || []) : [];
  const totalBlocked = Number(state?.ram?.blocked_requests || 0);
  pop.innerHTML = `
    <div class="shield-pop-hdr">
      <span class="shield-pop-host" title="${esc(host || "All Sites")}">${esc(host || "All Sites")}</span>
      <span class="shield-pop-status ${siteOn ? "on" : "off"}">${siteOn ? "Protected" : "Paused"}</span>
    </div>
    <div class="muted-copy tabular">${host ? `${blockedDomains.length} tracker${blockedDomains.length === 1 ? "" : "s"} blocked on this site` : `${totalBlocked} total blocked this session`}</div>
    ${blockedDomains.length ? `<div class="shield-pop-domains">${blockedDomains.slice(0, 8).map((d) => `<span class="pill-tag tabular">${esc(d)}</span>`).join("")}</div>` : ""}
    <div class="ctx-sep"></div>
    ${host ? `<div class="shield-pop-row">
      <span>Off for this site</span>
      <button class="toggle-switch" id="sp-site-toggle" type="button" role="switch" aria-checked="${allowlisted}" aria-label="Pause Shield for ${esc(host)}" ${globalOn ? "" : "disabled"}></button>
    </div>` : ""}
    <div class="shield-pop-row">
      <span>Global Shield</span>
      <button class="toggle-switch" id="sp-global-toggle" type="button" role="switch" aria-checked="${globalOn}" aria-label="Global Tracker Shield"></button>
    </div>
    <button class="btn-secondary btn-sm btn-block" id="sp-open-site" type="button">${icon("shield")}<span>Site Controls</span></button>
  `;
  const btn = document.getElementById("btn-shield");
  const rect = btn ? btn.getBoundingClientRect() : { left: 10, bottom: 80 };
  pop.classList.remove("hidden");
  const left = Math.min(Math.max(8, rect.left - 80), window.innerWidth - (pop.offsetWidth || 240) - 8);
  const top = Math.min(rect.bottom + 6, window.innerHeight - (pop.offsetHeight || 200) - 8);
  pop.style.left = `${Math.max(8, left)}px`;
  pop.style.top = `${Math.max(8, top)}px`;
  const st = document.getElementById("sp-site-toggle");
  if (st && host) st.onclick = (ev) => { ev.stopPropagation(); post("toggle_site_shield", { host }); pop.classList.add("hidden"); };
  const gt = document.getElementById("sp-global-toggle");
  if (gt) gt.onclick = (ev) => { ev.stopPropagation(); post("toggle_adblock"); pop.classList.add("hidden"); };
  const osb = document.getElementById("sp-open-site");
  if (osb) osb.onclick = () => { pop.classList.add("hidden"); post("open_overlay", { view: "site" }); };
}

function openTabMenu(e, tab) {
  e.preventDefault();
  e.stopPropagation();
  const menu = ensureCtxMenu();
  const isPinned = tab.group_kind === "pinned";
  const isMuted = (state?.muted_tab_ids || []).includes(tab.id);
  const ffAvail = Boolean(state?.firefox_available);
  const otherSpaces = (state?.spaces || []).filter((s) => s.id !== tab.space_id && s.id !== "space-private");
  const targetEngine = tab.engine === "chrome" ? "firefox" : "chrome";
  const switchDisabled = targetEngine === "firefox" && !ffAvail;
  const targetLbl = targetEngine === "firefox"
    ? (ffAvail ? "Firefox Core" : "Firefox Core (Not installed)")
    : primaryCoreLabel(false);
  menu.innerHTML = `
    <button class="ctx-item" data-act="peek" type="button">${icon("peek")}<span>Peek Preview</span></button>
    <button class="ctx-item" data-act="split" type="button">${icon("split")}<span>Open in Split View</span></button>
    <button class="ctx-item" data-act="mini" type="button">${icon("miniWindow")}<span>Open in Mini Window</span></button>
    <button class="ctx-item" data-act="switch" type="button" ${switchDisabled ? "disabled title=\"Install Firefox first\"" : ""}>${icon(targetEngine === "firefox" ? "firefox" : primaryEngineIcon(state?.os_name))}<span>Switch to ${esc(targetLbl)}</span></button>
    ${(tab.is_playing_audio || isMuted) ? `<button class="ctx-item" data-act="mute" type="button">${icon(isMuted ? "volume" : "volumeOff")}<span>${isMuted ? "Unmute Tab" : "Mute Tab"}</span></button>` : ""}
    <div class="ctx-sep"></div>
    <button class="ctx-item" data-act="rename" type="button">${icon("notes")}<span>Rename Tab</span></button>
    <button class="ctx-item" data-act="pin" type="button">${icon("pin")}<span>${isPinned ? "Unpin to Today" : "Pin to Space"}</span></button>
    ${otherSpaces.slice(0, 3).map((sp) => `<button class="ctx-item" data-act="move:${esc(sp.id)}" type="button">${icon(sp.icon)}<span>Move to ${esc(sp.name)}</span></button>`).join("")}
    <button class="ctx-item" data-act="copy" type="button">${icon("copy")}<span>Copy URL</span></button>
    <button class="ctx-item" data-act="copy_clean" type="button">${icon("shield")}<span>Copy Clean Link</span></button>
    <button class="ctx-item" data-act="copy_md" type="button">${icon("copy")}<span>Copy Link as Markdown</span></button>
    <button class="ctx-item" data-act="dup" type="button">${icon("plus")}<span>Duplicate Tab</span></button>
    ${tab.sleep_state !== "hibernated" ? `<button class="ctx-item" data-act="sleep" type="button">${icon("sleep")}<span>Sleep (0 MB)</span></button>` : ""}
    <div class="ctx-sep"></div>
    ${tab.group_kind === "today" ? `<button class="ctx-item" data-act="close_above" type="button">${icon("close")}<span>Close Tabs Above</span></button>
    <button class="ctx-item" data-act="close_below" type="button">${icon("close")}<span>Close Tabs Below</span></button>` : ""}
    <button class="ctx-item danger" data-act="close_others" type="button">${icon("close")}<span>Close Other Tabs</span></button>
    <button class="ctx-item danger" data-act="close" type="button">${icon("trash")}<span>Close Tab</span></button>
  `;
  const rawX = Number.isFinite(e.clientX) ? e.clientX : 12;
  const rawY = Number.isFinite(e.clientY) ? e.clientY : 12;
  menu.classList.remove("hidden");
  const mh = menu.offsetHeight || 380;
  const mx = Math.min(rawX, window.innerWidth - (menu.offsetWidth || 190) - 8);
  const my = Math.min(rawY, window.innerHeight - mh - 8);
  menu.style.left = `${Math.max(8, mx)}px`;
  menu.style.top = `${Math.max(8, my)}px`;

  menu.querySelectorAll("[data-act]").forEach((btn) => {
    btn.onclick = () => {
      if (btn.disabled) return;
      const a = btn.dataset.act;
      menu.classList.add("hidden");
      if (a === "peek") post("open_peek", { url: tab.url, engine: tab.engine });
      else if (a === "split") post("toggle_split", { secondary_tab_id: tab.id });
      else if (a === "mini") post("open_mini_window", { url: tab.url, engine: tab.engine });
      else if (a === "switch") post("switch_engine", { tab_id: tab.id });
      else if (a === "mute") post("toggle_mute_tab", { tab_id: tab.id });
      else if (a === "rename") {
        editingTabId = tab.id;
        render();
        setTimeout(() => document.getElementById("tab-rename-input")?.focus(), 0);
      }
      else if (a === "pin") post("move_tab", { tab_id: tab.id, group: isPinned ? "today" : "pinned" });
      else if (a.startsWith("move:")) post("move_tab", { tab_id: tab.id, space_id: a.slice(5) });
      else if (a === "copy") post("copy_active_url", { url: tab.url });
      else if (a === "copy_clean") post("copy_clean_url", { url: tab.url });
      else if (a === "copy_md") post("copy_active_url_markdown", { url: tab.url, title: tab.title });
      else if (a === "dup") post("duplicate_tab", { tab_id: tab.id });
      else if (a === "sleep") post("sleep_tab", { tab_id: tab.id });
      else if (a === "close_above") post("close_tabs_above", { tab_id: tab.id });
      else if (a === "close_below") post("close_tabs_below", { tab_id: tab.id });
      else if (a === "close_others") post("close_other_tabs", { tab_id: tab.id });
      else if (a === "close") post("close_tab", { tab_id: tab.id });
    };
  });
}

function openSpaceMenu(e, space) {
  e.preventDefault();
  e.stopPropagation();
  const menu = ensureCtxMenu();
  const ffAvail = Boolean(state?.firefox_available);
  const canDelete = (state?.spaces?.length || 0) > 1;
  const nextEng = space.default_engine === "firefox" ? "chrome" : "firefox";
  const nextDisabled = nextEng === "firefox" && !ffAvail;
  const nextLbl = nextEng === "firefox"
    ? (ffAvail ? "Firefox Core" : "Firefox Core (Not installed)")
    : primaryCoreLabel(false);
  menu.innerHTML = `
    <button class="ctx-item" data-sp-act="rename" type="button">${icon("folder")}<span>Rename Space</span></button>
    <button class="ctx-item" data-sp-act="eng:${nextEng}" type="button" ${nextDisabled ? "disabled title=\"Install Firefox first\"" : ""}>${icon(nextEng === "firefox" ? "firefox" : primaryEngineIcon(state?.os_name))}<span>Default: ${esc(nextLbl)}</span></button>
    <div class="ctx-sep"></div>
    <button class="ctx-item" data-sp-act="ico:spacePersonal" type="button">${icon("spacePersonal")}<span>Icon: Circle</span></button>
    <button class="ctx-item" data-sp-act="ico:spaceWork" type="button">${icon("spaceWork")}<span>Icon: Briefcase</span></button>
    <button class="ctx-item" data-sp-act="ico:spaceDev" type="button">${icon("spaceDev")}<span>Icon: Code</span></button>
    ${canDelete ? `<div class="ctx-sep"></div><button class="ctx-item danger" data-sp-act="delete" type="button">${icon("trash")}<span>Delete Space</span></button>` : ""}
  `;
  const rawX = Number.isFinite(e.clientX) ? e.clientX : 12;
  const rawY = Number.isFinite(e.clientY) ? e.clientY : window.innerHeight - 240;
  menu.classList.remove("hidden");
  const mh = menu.offsetHeight || (canDelete ? 220 : 180);
  const mx = Math.min(rawX, window.innerWidth - (menu.offsetWidth || 190) - 8);
  const my = Math.min(rawY - mh, window.innerHeight - mh - 8);
  menu.style.left = `${Math.max(8, mx)}px`;
  menu.style.top = `${Math.max(8, my)}px`;

  menu.querySelectorAll("[data-sp-act]").forEach((btn) => {
    btn.onclick = () => {
      if (btn.disabled) return;
      const a = btn.dataset.spAct;
      menu.classList.add("hidden");
      if (a === "rename") {
        editingSpaceId = space.id;
        render();
        setTimeout(() => document.getElementById("space-rename-input")?.focus(), 0);
      } else if (a.startsWith("eng:")) {
        post("update_space", { space_id: space.id, default_engine: a.slice(4) });
      } else if (a.startsWith("ico:")) {
        post("update_space", { space_id: space.id, icon: a.slice(4) });
      } else if (a === "delete") {
        post("delete_space", { space_id: space.id });
      }
    };
  });
}

function displayTabTitle(tab) {
  const raw = String(tab.title || "").trim();
  if (raw && !/^https?:\/\//i.test(raw)) return raw;
  const candidate = raw || String(tab.url || "").trim();
  try {
    const u = new URL(candidate);
    const host = u.hostname.replace(/^www\./i, "");
    const q = u.searchParams.get("q");
    if (q) return `${q} - ${host.split(".")[0]}`;
    return host || candidate || "New Tab";
  } catch {
    return candidate || "New Tab";
  }
}

function renderTabRow(tab, activeId) {
  const isAct = tab.id === activeId;
  const isHib = tab.sleep_state === "hibernated";
  const defEng = state?.settings?.default_engine || "chrome";
  const isMuted = (state?.muted_tab_ids || []).includes(tab.id);
  const showAudio = Boolean(tab.is_playing_audio) || isMuted;
  return `
    <div class="tab-row ${isAct ? "active" : ""} ${isHib ? "hibernated" : ""}" tabindex="0" draggable="true" data-tab-id="${esc(tab.id)}" role="listitem" aria-current="${isAct ? "true" : "false"}">
      ${faviconHtml(tab.url, tab.engine, defEng, tab.title)}
      ${editingTabId === tab.id
        ? `<input id="tab-rename-input" class="tab-rename-input" type="text" value="${esc(displayTabTitle(tab))}" aria-label="Rename tab" />`
        : `<span class="tab-title">${esc(displayTabTitle(tab))}</span>`}
      ${showAudio ? `<button class="tab-audio-btn" type="button" data-mute-tab="${esc(tab.id)}" title="${isMuted ? "Unmute tab" : "Mute tab"}" aria-label="${isMuted ? "Unmute tab" : "Mute tab"}">${icon(isMuted ? "volumeOff" : "volume")}</button>` : ""}
      ${isHib ? `<span class="tab-meta">0 MB</span>` : ""}
      <div class="tab-actions">
        ${!isHib ? `<button class="tab-act-btn" type="button" data-sleep="${esc(tab.id)}" title="Sleep (0 MB)" aria-label="Sleep tab">${icon("sleep")}</button>` : ""}
        <button class="tab-act-btn" type="button" data-close="${esc(tab.id)}" title="Close tab" aria-label="Close tab">${icon("close")}</button>
      </div>
    </div>`;
}

function render() {
  if (!state) return;
  if (!app.dataset.dragWired) {
    app.dataset.dragWired = "1";
    app.addEventListener("mousedown", (e) => {
      if (e.button === 0 && e.target.closest(".sb-poster-strip, .mac-traffic-spacer") && !e.target.closest("button, input, a")) {
        post("window_drag");
      }
    });
    app.addEventListener("dblclick", (e) => {
      if (e.target.closest(".sb-poster-strip, .mac-traffic-spacer") && !e.target.closest("button, input, a")) {
        post("window_toggle_maximize");
      }
    });
  }
  applyOs(state.os_name);
  const activeId = document.activeElement?.id;
  if (activeId === "sb-url" || activeId === "folder-rename-input" || activeId === "space-rename-input" || activeId === "tab-rename-input") {
    pendingRenderAfterBlur = true;
    applyTheme(state.settings, state.active_custom_theme, state.supports_native_glass);
    patchRamOnly();
    return;
  }
  pendingRenderAfterBlur = false;
  const prevScroll = app.querySelector(".sb-scroll")?.scrollTop || 0;
  applyTheme(state.settings, state.active_custom_theme, state.supports_native_glass);

  const space = state.spaces.find((s) => s.id === state.active_space_id) || state.spaces[0];
  const spaceTabs = state.tabs.filter((t) => t.space_id === state.active_space_id);
  const essentials = state.tabs.filter((t) => t.group_kind === "essential");
  const pinnedTabs = spaceTabs.filter((t) => t.group_kind === "pinned" && !t.folder_id);
  const spaceFolders = state.folders.filter((f) => f.space_id === state.active_space_id);
  const todayTabs = spaceTabs.filter((t) => t.group_kind === "today");

  const activeTab = state.tabs.find((t) => t.id === state.active_tab_id);
  const mod = state.mod_key || "Ctrl";
  const isMini = Boolean(state.sidebar_mini);
  app.classList.toggle("mini", isMini);
  const ram = state.ram || {};
  const total = Number(ram.total_ram_mb || 0);
  const hostMb = Number(ram.host_ram_mb || 0);
  const chromeMb = Number(ram.chrome_ram_mb || 0);
  const ffMb = Number(ram.firefox_ram_mb || 0);
  const denom = Math.max(total, 1);
  const hPct = Math.round((hostMb / denom) * 100);
  const cPct = Math.round((chromeMb / denom) * 100);
  const fPct = Math.round((ffMb / denom) * 100);
  const adblockOn = state.settings?.adblock_enabled !== false;
  const archiveHrs = Number(state.settings?.auto_archive_hours ?? 12);

  if (isMini) {
    const miniTabs = [...essentials, ...spaceTabs.filter((t) => t.group_kind !== "essential")];
    const playingTab = state.tabs.find((t) => t.is_playing_audio);
    const playingMuted = playingTab && (state.muted_tab_ids || []).includes(playingTab.id);
    const hasVaultPrompt = Boolean(state.pending_autofill || state.pending_save_login);
    const hasHealPrompt = Boolean(state.pending_auto_heal);
    app.innerHTML = `
      <div class="mac-traffic-spacer" id="mac-traffic-spacer" aria-hidden="true"></div>
      <div class="sb-poster-strip">
        <button class="brand-mark" id="btn-brand-home" type="button" title="Home" aria-label="Open Home page">${icon("vela")}</button>
        <button class="icon-btn active" id="btn-collapse" type="button" title="Expand sidebar (${mod}+B)" aria-label="Expand sidebar" aria-pressed="true">${icon("collapse")}</button>
      </div>
      <div class="mini-actions">
        <button class="icon-btn" id="btn-omnibox" type="button" title="Search (${mod}+L)" aria-label="Open command bar">${icon("search")}</button>
        <button class="icon-btn" id="btn-new-tab" type="button" title="New Tab (${mod}+T)" aria-label="New tab">${icon("plus")}</button>
        <button class="shield-btn ${adblockOn ? "" : "off"}" id="btn-shield" type="button" title="Tracker Shield: ${adblockOn ? "On" : "Off"} (${ram.blocked_requests || 0} blocked)" aria-label="Toggle tracker shield">${icon(adblockOn ? "shield" : "shieldOff")}</button>
        ${playingTab ? `<button class="icon-btn active" id="mini-audio-mute" type="button" title="${playingMuted ? "Unmute playing tab" : "Mute playing tab"}" aria-label="${playingMuted ? "Unmute playing tab" : "Mute playing tab"}">${icon(playingMuted ? "volumeOff" : "volume")}</button>` : ""}
        ${hasHealPrompt ? `<button class="icon-btn active" id="mini-heal-prompt" type="button" title="Auto-Heal core switch suggestion (click to expand)" aria-label="Open Auto-Heal prompt">${icon("swap")}</button>` : ""}
        ${hasVaultPrompt ? `<button class="icon-btn active" id="mini-vault-prompt" type="button" title="Vault login prompt waiting (click to expand)" aria-label="Open Vault login prompt">${icon("lock")}</button>` : ""}
      </div>
      <div class="sb-scroll mini-scroll" role="listbox" aria-label="Pinned tabs">
        ${miniTabs.map((t) => {
          const isAct = t.id === state.active_tab_id;
          const isHib = t.sleep_state === "hibernated";
          return `<button class="mini-tab-btn ${isAct ? "active" : ""} ${isHib ? "hibernated" : ""}" type="button" data-tab-id="${esc(t.id)}" title="${esc(t.title || t.url)}" aria-label="${esc(t.title || t.url)}" aria-selected="${isAct}">${faviconHtml(t.url, t.engine, state?.settings?.default_engine || "chrome")}</button>`;
        }).join("")}
      </div>
      <div class="mini-ram">
        <button class="mini-ram-pill tabular" id="btn-ram-view" type="button" title="RAM Monitor (${total.toFixed(0)} MB)" aria-label="Open RAM monitor">${total.toFixed(0)}M</button>
        <button class="icon-btn" id="btn-trim" type="button" title="Trim RAM" aria-label="Hibernate idle tabs and trim RAM">${icon("ramTrim")}</button>
      </div>
      <div class="sb-dock mini-dock">
        ${state.spaces.map((s) => `
          <button class="space-btn ${s.id === state.active_space_id ? "active" : ""}" type="button" data-space-id="${esc(s.id)}" title="${esc(s.name)}" aria-label="Switch to ${esc(s.name)} space">${icon(s.icon)}</button>`).join("")}
        <button class="icon-btn" id="btn-themes" type="button" title="Themes" aria-label="Open Themes">${icon("themes")}</button>
        <button class="icon-btn" id="btn-exts" type="button" title="Extensions" aria-label="Open Extensions">${icon("extensions")}</button>
        <button class="icon-btn" id="btn-settings" type="button" title="Settings" aria-label="Open Settings">${icon("settings")}</button>
      </div>
    `;
    document.getElementById("btn-brand-home").onclick = () => post("open_overlay", { view: "home" });
    document.getElementById("btn-collapse").onclick = () => post("toggle_sidebar");
    document.getElementById("btn-omnibox").onclick = () => post("focus_url_bar");
    document.getElementById("btn-new-tab").onclick = () => post("new_tab_focus");
    document.getElementById("btn-shield").onclick = (e) => openShieldPopover(e);
    const mAudio = document.getElementById("mini-audio-mute");
    if (mAudio && playingTab) mAudio.onclick = () => post("toggle_mute_tab", { tab_id: playingTab.id });
    const mHeal = document.getElementById("mini-heal-prompt");
    if (mHeal) mHeal.onclick = () => post("toggle_sidebar");
    const mVault = document.getElementById("mini-vault-prompt");
    if (mVault) mVault.onclick = () => post("toggle_sidebar");
    document.getElementById("btn-trim").onclick = () => post("trim_ram");
    document.getElementById("btn-ram-view").onclick = () => post("open_overlay", { view: "ram" });
    document.getElementById("btn-themes").onclick = () => post("open_overlay", { view: "themes" });
    document.getElementById("btn-exts").onclick = () => post("open_overlay", { view: "extensions" });
    document.getElementById("btn-settings").onclick = () => post("open_overlay", { view: "settings" });
    app.querySelectorAll("[data-tab-id]").forEach((el) => {
      const tid = el.dataset.tabId;
      const tabObj = state.tabs.find((t) => t.id === tid);
      el.onclick = () => post("activate_tab", { tab_id: tid });
      el.onauxclick = (e) => { if (e.button === 1) { e.preventDefault(); post("close_tab", { tab_id: tid }); } };
      if (tabObj) el.oncontextmenu = (e) => openTabMenu(e, tabObj);
    });
    app.querySelectorAll("[data-space-id]").forEach((b) => {
      const sp = state.spaces.find((s) => s.id === b.dataset.spaceId);
      b.onclick = () => post("switch_space", { space_id: b.dataset.spaceId });
      if (sp) b.oncontextmenu = (e) => openSpaceMenu(e, sp);
    });
    return;
  }

  const urlInSidebar = (state?.settings?.url_bar_location || "topbar") === "sidebar";
  const defEng = state?.settings?.default_engine || "chrome";
  const playingTabs = state.tabs.filter((t) => t.is_playing_audio);
  const mutedSet = new Set(state.muted_tab_ids || []);
  const sbFullUrl = state.active_overlay
    ? `vela://${state.active_overlay}`
    : (activeTab?.url && activeTab.url !== "about:blank" ? activeTab.url : "");
  const sbDisplayUrl = state.active_overlay
    ? sbFullUrl
    : sbFullUrl.replace(/^https?:\/\/(www\.)?/i, "").replace(/\/$/, "");
  const isHttps = !state.active_overlay && sbFullUrl.startsWith("https://");
  const containerLabel = state.is_private_space
    ? "0-Disk"
    : space?.id === "space-personal"
      ? "Default"
      : "Isolated";
  const containerTitle = state.is_private_space
    ? "Ephemeral 0-Disk Private Space"
    : space?.id === "space-personal"
      ? "Default Profile"
      : "Isolated Session Container";

  app.innerHTML = `
    <div class="sb-poster-strip">
      <button class="brand-mark" id="btn-brand-home" type="button" title="Home" aria-label="Open Home page">${icon("vela")}<span>Vela</span></button>
      <div class="nav-controls">
        <button class="icon-btn" id="btn-all-tabs" type="button" title="All Tabs (${mod}+Shift+\\)" aria-label="All Tabs">${icon("grid")}</button>
        <button class="icon-btn ${state.is_private_space ? "active" : ""}" id="btn-private" type="button" title="Private Space (${mod}+Shift+P)" aria-label="Toggle Private Space" aria-pressed="${Boolean(state.is_private_space)}">${icon("incognito")}</button>
        <button class="icon-btn" id="btn-collapse" type="button" title="Mini sidebar (${mod}+B)" aria-label="Mini sidebar" aria-pressed="false">${icon("collapse")}</button>
      </div>
    </div>

    <div class="url-wrap">
      ${urlInSidebar ? `
        <div class="sb-nav-strip">
          <button class="icon-btn" id="btn-back" type="button" title="Back (${state.mod_key === "⌘" ? "Option" : "Alt"}+Left)" aria-label="Back">${icon("back")}</button>
          <button class="icon-btn" id="btn-fwd" type="button" title="Forward (${state.mod_key === "⌘" ? "Option" : "Alt"}+Right)" aria-label="Forward">${icon("forward")}</button>
          <button class="icon-btn" id="btn-reload" type="button" title="Reload (${mod}+R)" aria-label="Reload">${icon("reload")}</button>
          <button class="icon-btn" id="btn-home" type="button" title="Home" aria-label="Open Home page">${icon("home")}</button>
          <button class="icon-btn" id="btn-copy-url" type="button" title="Copy URL (${mod}+Shift+C)" aria-label="Copy current URL">${icon("copy")}</button>
          <button class="icon-btn ${adblockOn ? "shield-on" : ""}" id="btn-shield" type="button" title="Tracker Shield: ${adblockOn ? "On" : "Off"} (${ram.blocked_requests || 0} blocked)" aria-label="Toggle tracker shield">${icon(adblockOn ? "shield" : "shieldOff")}</button>
        </div>
      ` : ""}
      <div class="url-row">
        ${urlInSidebar ? `
          <div class="omni-wrap flex-fill-min">
            <form class="url-pill" id="sb-url-form" role="search">
              <button class="sb-inline-btn ${isHttps ? "https-ok" : ""}" id="sb-site-btn" type="button" title="Site Controls" aria-label="Open Site Controls">${icon(state.active_overlay ? "vela" : (isHttps ? "lock" : "globe"))}</button>
              <input id="sb-url" class="url-input" type="text" value="${esc(sbDisplayUrl)}" data-full-url="${esc(sbFullUrl)}" placeholder="Search or type URL..." autocomplete="off" spellcheck="false" aria-label="Sidebar address bar" />
              <button class="sb-inline-btn ${state.active_bookmarked ? "active" : ""}" id="sb-bm-btn" type="button" title="Bookmark (${mod}+D)" aria-label="Bookmark page" aria-pressed="${Boolean(state.active_bookmarked)}">${icon(state.active_bookmarked ? "bookmarkFilled" : "bookmark")}</button>
            </form>
            <div class="omni-dropdown hidden" id="sb-omni-drop" role="listbox" aria-label="Suggestions"></div>
          </div>
        ` : `
          <button class="sb-cmd-btn" id="btn-cmd-trigger" type="button" title="Command bar (${mod}+K)" aria-label="Open command bar">
            ${icon("search")}
            <span>Search or command</span>
            <span class="kbd-hint">${mod}+K</span>
          </button>
          <button class="shield-btn ${adblockOn ? "" : "off"}" id="btn-shield" type="button" title="Tracker Shield: ${adblockOn ? "On" : "Off"} (${ram.blocked_requests || 0} blocked)" aria-label="Toggle tracker shield">
            ${icon(adblockOn ? "shield" : "shieldOff")}
          </button>
        `}
      </div>
    </div>

    <div class="sb-scroll">
      ${state.is_private_space ? `
        <div class="private-banner">
          <span class="inline-icon-label">${icon("incognito")}<span>Private Space</span></span>
          <button class="hdr-action" id="btn-end-private" type="button">End</button>
        </div>` : `
      <div class="essentials-grid">
        ${essentials.map((t) => `
          <button class="ess-tile ${t.id === state.active_tab_id ? "active" : ""}" type="button" data-tab-id="${esc(t.id)}" title="${esc(t.title)} (${esc(t.engine)})">
            ${faviconHtml(t.url, t.engine, defEng, t.title)}
            <span class="ess-label">${esc(t.title)}</span>
          </button>`).join("")}
      </div>`}

      <div>
        <div class="section-header" data-group-drop="pinned">
          ${editingSpaceId === space?.id
            ? `<input id="space-rename-input" class="folder-rename-input" type="text" value="${esc(space?.name || "")}" aria-label="Rename space" />`
            : `<span class="inline-icon-label"><span class="space-name-lbl">${esc(space?.name || "Space")}</span><span class="container-badge" title="${esc(containerTitle)}">${esc(containerLabel)}</span></span>`}
          <div class="hdr-btns">
            <button class="hdr-action" id="btn-add-folder" type="button" title="New color folder">${icon("plus")}<span>Folder</span></button>
          </div>
        </div>
        <div class="tab-list">
          ${pinnedTabs.map((t) => renderTabRow(t, state.active_tab_id)).join("")}
          ${spaceFolders.map((f) => {
            const kids = spaceTabs.filter((t) => t.folder_id === f.id);
            const showSwatches = colorPickerFolderId === f.id;
            return `
              <div class="folder-block">
                <div class="folder-hdr" data-folder-drop="${esc(f.id)}">
                  <button class="folder-dot" type="button" data-color-toggle="${esc(f.id)}" style="background:var(--folder-${esc(f.color_key || "slate")});" title="Change folder color" aria-label="Change folder color"></button>
                  ${editingFolderId === f.id
                    ? `<input id="folder-rename-input" class="folder-rename-input" type="text" value="${esc(f.name)}" aria-label="Rename folder" />`
                    : `<button class="folder-name" type="button" data-folder-id="${esc(f.id)}" title="Click to toggle, double-click to rename">${esc(f.name)}</button>`}
                  <button class="tab-act-btn" type="button" data-folder-del="${esc(f.id)}" title="Delete folder" aria-label="Delete folder">${icon("close")}</button>
                </div>
                ${showSwatches ? `
                  <div class="color-swatches">
                    ${FOLDER_COLORS.map((ck) => `
                      <button class="swatch ${f.color_key === ck ? "active" : ""}" type="button" data-set-fcolor="${esc(f.id)}:${ck}" style="background:var(--folder-${ck});" aria-label="Set folder color ${ck}"></button>`).join("")}
                  </div>` : ""}
                ${f.is_collapsed ? "" : `<div class="folder-children">${kids.map((t) => renderTabRow(t, state.active_tab_id)).join("")}</div>`}
              </div>`;
          }).join("")}
        </div>
      </div>

      <div>
        <div class="section-header" data-group-drop="today">
          <span>Today${archiveHrs > 0 ? ` (${archiveHrs}h)` : ""}</span>
          <div class="hdr-btns">
            <button class="hdr-action" id="btn-clear-today" type="button">Clear</button>
          </div>
        </div>
        <button class="new-tab-btn" id="btn-new-tab" type="button">${icon("plus")}<span>New Tab</span></button>
        <div class="tab-list" role="list" aria-label="Open tabs">
          ${todayTabs.length === 0
            ? `<div class="empty-copy-sm">No open tabs in Today.</div>`
            : todayTabs.map((t) => renderTabRow(t, state.active_tab_id)).join("")}
        </div>
      </div>

      ${state.is_private_space ? "" : `<div>
        <button class="pocket-btn" id="btn-pocket" type="button">
          <span class="inline-icon-label">${icon("archive")}<span>History Pocket</span></span>
          <span class="pocket-badge tabular">${state.archived_count || 0}</span>
        </button>
        ${pocketOpen ? `
          <div class="pocket-list">
            ${archivedItems.length === 0
              ? `<div class="empty-copy-sm">Cleared and auto-archived tabs appear here.</div>`
              : archivedItems.slice(0, 12).map((a) => `
                  <div class="pocket-item">
                    <span class="pocket-item-title" title="${esc(a.url)}">${esc(a.title)}</span>
                    <button class="hdr-action" data-restore="${esc(a.id)}" type="button">Restore</button>
                  </div>`).join("")}
            <div class="pocket-item"><button class="hdr-action" id="btn-open-history" type="button">All History &amp; Archive</button></div>
          </div>` : ""}
      </div>`}
    </div>

    ${playingTabs.slice(0, 2).map((t) => {
      const isMuted = mutedSet.has(t.id);
      return `
        <div class="now-playing">
          ${faviconHtml(t.url, t.engine, defEng)}
          <button class="np-title" type="button" data-np-jump="${esc(t.id)}" title="Jump to ${esc(t.title)}">${esc(t.title || t.url)}</button>
          <button class="icon-btn" type="button" data-np-mute="${esc(t.id)}" title="${isMuted ? "Unmute tab" : "Mute tab"}" aria-label="${isMuted ? "Unmute tab" : "Mute tab"}">${icon(isMuted ? "volumeOff" : "volume")}</button>
        </div>`;
    }).join("")}

    ${state.pending_autofill && state.pending_autofill.tab_id === state.active_tab_id ? `
      <div class="vault-banner">
        <strong>Fill login for ${esc(state.pending_autofill.host)}</strong>
        ${(state.pending_autofill.logins || []).slice(0, 2).map((l) => `
          <button class="btn-primary btn-sm btn-block" type="button" data-fill-login="${esc(l.id)}">${icon("lock")}<span>${esc(l.username)}</span></button>`).join("")}
      </div>` : ""}

    ${state.pending_auto_heal ? (() => {
      const h = state.pending_auto_heal;
      const tgt = h.target_engine === "firefox" ? "Firefox" : primaryCoreLabel(true);
      const tgtDisabled = h.target_engine === "firefox" && !state?.firefox_available;
      return `
      <div class="vault-banner" id="auto-heal-banner">
        <strong>${esc(h.host)} hit ${h.errors} error${h.errors === 1 ? "" : "s"}</strong>
        <span class="muted-copy">${tgtDisabled ? "Firefox is not installed." : `Reload in ${tgt}, cookies kept.`}</span>
        <div class="row-gap">
          <button class="btn-primary btn-sm" id="btn-heal-switch" type="button" ${tgtDisabled ? "disabled" : ""}>Fix in ${esc(tgt)}</button>
          <button class="btn-secondary btn-sm" id="btn-heal-always" type="button" ${tgtDisabled ? "disabled" : ""}>Always</button>
          <button class="btn-secondary btn-sm" id="btn-heal-dismiss" type="button">Dismiss</button>
        </div>
      </div>`;
    })() : ""}

    ${state.pending_save_login ? `
      <div class="vault-banner">
        <strong>Save login for ${esc(state.pending_save_login.host)}?</strong>
        <span class="muted-copy">${esc(state.pending_save_login.username || "Account")}</span>
        <div class="row-gap">
          <button class="btn-primary btn-sm" id="btn-save-login-yes" type="button">Save</button>
          <button class="btn-secondary btn-sm" id="btn-save-login-no" type="button">Dismiss</button>
        </div>
      </div>` : ""}

    <div class="ram-hud">
      <div class="ram-top">
        <span class="ram-total tabular" id="ram-total">${total.toFixed(0)}<span class="ram-unit">MB</span></span>
        <button class="ram-trim-btn" id="btn-trim" type="button" title="Hibernate idle tabs and trim RAM">${icon("ramTrim")}<span>Trim</span></button>
      </div>
      <div class="ram-bar" role="presentation">
        <div class="ram-seg-host" style="width:${hPct}%"></div>
        <div class="ram-seg-chrome" style="width:${cPct}%"></div>
        <div class="ram-seg-firefox" style="width:${fPct}%"></div>
      </div>
      <div class="ram-breakdown tabular">
        <span>H ${hostMb.toFixed(0)}</span>
        <span id="ram-primary-val">${isWinHost() ? "C" : "W"} ${ram.primary_ram_available === false ? "N/A" : chromeMb.toFixed(0)}</span>
        <span>F ${ram.firefox_running ? ffMb.toFixed(0) : "0 idle"}</span>
        <button type="button" id="btn-ram-view" class="ram-detail-btn">RAM</button>
      </div>
    </div>

    <div class="sb-dock">
      <div class="space-dots">
        ${state.spaces.map((s) => `
          <button class="space-btn ${s.id === state.active_space_id ? "active" : ""}" type="button" data-space-id="${esc(s.id)}" title="${esc(s.name)}" aria-label="Switch to ${esc(s.name)} space">${icon(s.icon)}</button>`).join("")}
        <button class="space-btn" id="btn-add-space" type="button" title="New Space" aria-label="Create new Space">${icon("plus")}</button>
      </div>
      <button class="icon-btn" id="btn-migrate" type="button" title="Import data" aria-label="Import browser data">${icon("migrate")}</button>
      <button class="icon-btn" id="btn-themes" type="button" title="Themes" aria-label="Open Themes">${icon("themes")}</button>
      <button class="icon-btn" id="btn-exts" type="button" title="Extensions" aria-label="Open Extensions">${icon("extensions")}</button>
      <button class="icon-btn" id="btn-settings" type="button" title="Settings" aria-label="Open Settings">${icon("settings")}</button>
    </div>
    <div class="resize-handle" id="resize-handle" title="Drag to resize sidebar"></div>
  `;

  document.getElementById("btn-brand-home").onclick = () => post("open_overlay", { view: "home" });
  const bBack = document.getElementById("btn-back");
  const bFwd = document.getElementById("btn-fwd");
  const bRel = document.getElementById("btn-reload");
  const bHome = document.getElementById("btn-home");
  if (bBack) bBack.onclick = () => post("nav_back");
  if (bFwd) bFwd.onclick = () => post("nav_forward");
  if (bRel) bRel.onclick = () => post("nav_reload");
  if (bHome) bHome.onclick = () => post("open_overlay", { view: "home" });
  const sbSite = document.getElementById("sb-site-btn");
  const sbBm = document.getElementById("sb-bm-btn");
  if (sbSite) sbSite.onclick = () => post("open_overlay", { view: "site" });
  if (sbBm) sbBm.onclick = () => post("toggle_bookmark");
  const bAll = document.getElementById("btn-all-tabs");
  if (bAll) bAll.onclick = () => post("open_overlay", { view: "tabs" });
  const bCmd = document.getElementById("btn-cmd-trigger");
  if (bCmd) bCmd.onclick = () => post("open_command_bar");
  document.getElementById("btn-collapse").onclick = () => post("toggle_sidebar");
  const sbUrlEl = document.getElementById("sb-url");
  const sbUrlForm = document.getElementById("sb-url-form");
  if (sbUrlEl && sbUrlForm) {
    const fullUrl = sbUrlEl.dataset.fullUrl || "";
    const shortUrl = sbUrlEl.value;
    let sbOmniTimer = 0;
    sbUrlEl.addEventListener("focus", () => {
      if (fullUrl) sbUrlEl.value = fullUrl;
      setTimeout(() => sbUrlEl.select(), 0);
    });
    sbUrlEl.addEventListener("input", () => {
      sbOmniIdx = -1;
      clearTimeout(sbOmniTimer);
      const q = sbUrlEl.value.trim();
      sbOmniTimer = setTimeout(() => {
        if (document.activeElement !== sbUrlEl) return;
        post("omnibox_query", { source: "sidebar", query: q });
      }, 65);
    });
    sbUrlEl.addEventListener("keydown", (e) => {
      const drop = document.getElementById("sb-omni-drop");
      if (e.key === "Escape") {
        e.preventDefault();
        clearTimeout(sbOmniTimer);
        sbOmniIdx = -1;
        drop?.classList.add("hidden");
        sbUrlEl.value = shortUrl;
        sbUrlEl.blur();
      } else if (e.key === "ArrowDown" && sbOmniItems.length && drop && !drop.classList.contains("hidden")) {
        e.preventDefault();
        sbOmniIdx = (sbOmniIdx + 1) % sbOmniItems.length;
        drop.querySelectorAll(".omni-item").forEach((el, idx) => el.classList.toggle("selected", idx === sbOmniIdx));
      } else if (e.key === "ArrowUp" && sbOmniItems.length && drop && !drop.classList.contains("hidden")) {
        e.preventDefault();
        sbOmniIdx = (sbOmniIdx - 1 + sbOmniItems.length) % sbOmniItems.length;
        drop.querySelectorAll(".omni-item").forEach((el, idx) => el.classList.toggle("selected", idx === sbOmniIdx));
      } else if (e.key === "Enter") {
        clearTimeout(sbOmniTimer);
        if (sbOmniIdx >= 0 && sbOmniItems[sbOmniIdx]) {
          e.preventDefault();
          const pick = sbOmniItems[sbOmniIdx];
          sbOmniIdx = -1;
          drop?.classList.add("hidden");
          pendingRenderAfterBlur = false;
          if (pick.tab_id) post("activate_tab", { tab_id: pick.tab_id });
          else post("navigate", { url: pick.url });
          sbUrlEl.blur();
        }
      }
    });
    sbUrlEl.addEventListener("blur", () => {
      clearTimeout(sbOmniTimer);
      setTimeout(() => document.getElementById("sb-omni-drop")?.classList.add("hidden"), 160);
      if (pendingRenderAfterBlur) {
        pendingRenderAfterBlur = false;
        setTimeout(() => render(), 0);
      } else if (shortUrl && sbUrlEl.value === fullUrl) {
        sbUrlEl.value = shortUrl;
      }
    });
    sbUrlForm.addEventListener("submit", (e) => {
      e.preventDefault();
      clearTimeout(sbOmniTimer);
      const val = sbUrlEl.value.trim();
      if (!val) return;
      document.getElementById("sb-omni-drop")?.classList.add("hidden");
      pendingRenderAfterBlur = false;
      post("navigate", { url: val });
      sbUrlEl.blur();
    });
  }
  app.querySelectorAll("[data-fill-login]").forEach((b) => {
    b.onclick = () => post("autofill_vault_login", { id: b.dataset.fillLogin });
  });
  const hSw = document.getElementById("btn-heal-switch");
  const hAl = document.getElementById("btn-heal-always");
  const hDi = document.getElementById("btn-heal-dismiss");
  if (hSw && state.pending_auto_heal) hSw.onclick = () => post("heal_tab_core", { tab_id: state.pending_auto_heal.tab_id, remember: false });
  if (hAl && state.pending_auto_heal) hAl.onclick = () => post("heal_tab_core", { tab_id: state.pending_auto_heal.tab_id, remember: true });
  if (hDi) hDi.onclick = () => post("dismiss_auto_heal");
  const svYes = document.getElementById("btn-save-login-yes");
  const svNo = document.getElementById("btn-save-login-no");
  if (svYes) svYes.onclick = () => post("confirm_save_login");
  if (svNo) svNo.onclick = () => post("dismiss_save_login");
  const bCopy = document.getElementById("btn-copy-url");
  if (bCopy) bCopy.onclick = () => post("copy_active_url");
  app.querySelectorAll("[data-np-jump]").forEach((b) => {
    b.onclick = () => post("activate_tab", { tab_id: b.dataset.npJump });
  });
  app.querySelectorAll("[data-np-mute]").forEach((b) => {
    b.onclick = () => post("toggle_mute_tab", { tab_id: b.dataset.npMute });
  });
  document.getElementById("btn-new-tab").onclick = () => post("new_tab_focus");
  document.getElementById("btn-shield").onclick = (e) => openShieldPopover(e);
  document.getElementById("btn-clear-today").onclick = () => post("clear_today");
  document.getElementById("btn-trim").onclick = () => post("trim_ram");
  document.getElementById("btn-ram-view").onclick = () => post("open_overlay", { view: "ram" });
  document.getElementById("btn-private").onclick = () => post("toggle_private_space");
  const endPriv = document.getElementById("btn-end-private");
  if (endPriv) endPriv.onclick = () => post("close_private_space");
  document.getElementById("btn-migrate").onclick = () => post("open_overlay", { view: "migrate" });
  document.getElementById("btn-themes").onclick = () => post("open_overlay", { view: "themes" });
  document.getElementById("btn-exts").onclick = () => post("open_overlay", { view: "extensions" });
  document.getElementById("btn-settings").onclick = () => post("open_overlay", { view: "settings" });
  document.getElementById("btn-add-folder").onclick = () => post("create_folder", { name: "New Folder", color_key: "butter" });
  document.getElementById("btn-add-space").onclick = () => post("create_space", { name: `Space ${state.spaces.length + 1}` });
  const pocketBtn = document.getElementById("btn-pocket");
  if (pocketBtn) {
    pocketBtn.onclick = () => {
      pocketOpen = !pocketOpen;
      if (pocketOpen) post("get_archived");
      render();
    };
  }
  const openHistBtn = document.getElementById("btn-open-history");
  if (openHistBtn) openHistBtn.onclick = () => post("open_overlay", { view: "history" });

  app.querySelectorAll("[data-tab-id]").forEach((el) => {
    const tid = el.dataset.tabId;
    const tabObj = state.tabs.find((t) => t.id === tid);
    el.onclick = (e) => {
      if (e.target.closest("[data-close]") || e.target.closest("[data-sleep]") || e.target.closest("[data-mute-tab]") || e.target.closest("#tab-rename-input")) return;
      post("activate_tab", { tab_id: tid });
    };
    el.onkeydown = (e) => {
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        post("activate_tab", { tab_id: tid });
      } else if (e.key === "Delete") {
        e.preventDefault();
        post("close_tab", { tab_id: tid });
      }
    };
    el.onauxclick = (e) => {
      if (e.button === 1) {
        e.preventDefault();
        post("close_tab", { tab_id: tid });
      }
    };
    if (tabObj) {
      el.oncontextmenu = (e) => openTabMenu(e, tabObj);
      el.ondragstart = (e) => e.dataTransfer.setData("text/plain", tid);
      el.ondragover = (e) => { e.preventDefault(); el.classList.add("drag-over"); };
      el.ondragleave = () => el.classList.remove("drag-over");
      el.ondrop = (e) => {
        e.preventDefault();
        e.stopPropagation();
        el.classList.remove("drag-over");
        const dragged = e.dataTransfer.getData("text/plain");
        if (dragged && dragged !== tid) {
          post("reorder_tab", { tab_id: dragged, target_tab_id: tid });
        }
      };
    }
  });
  app.querySelectorAll("[data-close]").forEach((b) => {
    b.onclick = (e) => { e.stopPropagation(); post("close_tab", { tab_id: b.dataset.close }); };
  });
  app.querySelectorAll("[data-mute-tab]").forEach((b) => {
    b.onclick = (e) => { e.stopPropagation(); post("toggle_mute_tab", { tab_id: b.dataset.muteTab }); };
  });
  app.querySelectorAll("[data-sleep]").forEach((b) => {
    b.onclick = (e) => { e.stopPropagation(); post("sleep_tab", { tab_id: b.dataset.sleep }); };
  });
  app.querySelectorAll("[data-space-id]").forEach((b) => {
    const sp = state.spaces.find((s) => s.id === b.dataset.spaceId);
    b.onclick = () => post("switch_space", { space_id: b.dataset.spaceId });
    if (sp) b.oncontextmenu = (e) => openSpaceMenu(e, sp);
  });
  app.querySelectorAll("[data-folder-id]").forEach((b) => {
    b.onclick = () => post("toggle_folder", { folder_id: b.dataset.folderId });
    b.ondblclick = (e) => {
      e.stopPropagation();
      editingFolderId = b.dataset.folderId;
      render();
      setTimeout(() => document.getElementById("folder-rename-input")?.focus(), 0);
    };
  });
  const fRen = document.getElementById("folder-rename-input");
  if (fRen && editingFolderId) {
    const fid = editingFolderId;
    let folderDone = false;
    fRen.select();
    const commitFolder = () => {
      if (folderDone) return;
      folderDone = true;
      const next = fRen.value.trim();
      editingFolderId = null;
      pendingRenderAfterBlur = false;
      if (next) post("rename_folder", { folder_id: fid, name: next });
      else render();
    };
    fRen.onkeydown = (e) => {
      if (e.key === "Enter") { e.preventDefault(); commitFolder(); }
      else if (e.key === "Escape") { e.preventDefault(); folderDone = true; editingFolderId = null; pendingRenderAfterBlur = false; render(); }
    };
    fRen.onblur = () => { setTimeout(commitFolder, 0); };
  }
  const sRen = document.getElementById("space-rename-input");
  if (sRen && editingSpaceId) {
    const sid = editingSpaceId;
    let spaceDone = false;
    sRen.select();
    const commitSpace = () => {
      if (spaceDone) return;
      spaceDone = true;
      const next = sRen.value.trim();
      editingSpaceId = null;
      pendingRenderAfterBlur = false;
      if (next) post("rename_space", { space_id: sid, name: next });
      else render();
    };
    sRen.onkeydown = (e) => {
      if (e.key === "Enter") { e.preventDefault(); commitSpace(); }
      else if (e.key === "Escape") { e.preventDefault(); spaceDone = true; editingSpaceId = null; pendingRenderAfterBlur = false; render(); }
    };
    sRen.onblur = () => { setTimeout(commitSpace, 0); };
  }
  const tRen = document.getElementById("tab-rename-input");
  if (tRen && editingTabId) {
    const tid = editingTabId;
    let tabDone = false;
    tRen.select();
    const commitTab = () => {
      if (tabDone) return;
      tabDone = true;
      const next = tRen.value.trim();
      editingTabId = null;
      pendingRenderAfterBlur = false;
      post("rename_tab", { tab_id: tid, title: next });
    };
    tRen.onclick = (e) => e.stopPropagation();
    tRen.onkeydown = (e) => {
      e.stopPropagation();
      if (e.key === "Enter") { e.preventDefault(); commitTab(); }
      else if (e.key === "Escape") { e.preventDefault(); tabDone = true; editingTabId = null; pendingRenderAfterBlur = false; render(); }
    };
    tRen.onblur = () => { setTimeout(commitTab, 0); };
  }
  app.querySelectorAll("[data-group-drop]").forEach((el) => {
    el.ondragover = (e) => { e.preventDefault(); el.classList.add("drag-over"); };
    el.ondragleave = () => el.classList.remove("drag-over");
    el.ondrop = (e) => {
      e.preventDefault();
      el.classList.remove("drag-over");
      const tid = e.dataTransfer.getData("text/plain");
      if (tid) post("move_tab", { tab_id: tid, group: el.dataset.groupDrop });
    };
  });
  app.querySelectorAll("[data-color-toggle]").forEach((b) => {
    b.onclick = (e) => {
      e.stopPropagation();
      const fid = b.dataset.colorToggle;
      colorPickerFolderId = colorPickerFolderId === fid ? null : fid;
      render();
    };
  });
  app.querySelectorAll("[data-set-fcolor]").forEach((b) => {
    b.onclick = () => {
      const [fid, ck] = b.dataset.setFcolor.split(":");
      colorPickerFolderId = null;
      post("set_folder_color", { folder_id: fid, color_key: ck });
    };
  });
  app.querySelectorAll("[data-folder-del]").forEach((b) => {
    b.onclick = (e) => { e.stopPropagation(); post("delete_folder", { folder_id: b.dataset.folderDel }); };
  });
  app.querySelectorAll("[data-folder-drop]").forEach((el) => {
    el.ondragover = (e) => { e.preventDefault(); el.classList.add("drag-over"); };
    el.ondragleave = () => el.classList.remove("drag-over");
    el.ondrop = (e) => {
      e.preventDefault();
      el.classList.remove("drag-over");
      const tid = e.dataTransfer.getData("text/plain");
      if (tid) post("move_tab", { tab_id: tid, group: "pinned", folder_id: el.dataset.folderDrop });
    };
  });
  app.querySelectorAll("[data-restore]").forEach((b) => {
    b.onclick = () => post("restore_archived", { id: b.dataset.restore });
  });

  const spaceDots = app.querySelector(".space-dots");
  if (spaceDots) {
    spaceDots.addEventListener("wheel", (e) => {
      if (Math.abs(e.deltaY) > Math.abs(e.deltaX)) {
        spaceDots.scrollLeft += e.deltaY;
      }
    }, { passive: true });
  }
  const scrollEl = app.querySelector(".sb-scroll");
  if (scrollEl && prevScroll > 0) scrollEl.scrollTop = prevScroll;

  const handle = document.getElementById("resize-handle");
  handle.ondblclick = () => post("resize_sidebar", { width: 256 });
  handle.onpointerdown = (ev) => {
    handle.classList.add("dragging");
    handle.setPointerCapture(ev.pointerId);
    let rafId = 0;
    let lastW = 0;
    const onMove = (m) => {
      lastW = Math.round(m.clientX);
      if (rafId) return;
      rafId = requestAnimationFrame(() => {
        rafId = 0;
        post("resize_sidebar", { width: lastW });
      });
    };
    const onUp = () => {
      if (rafId) cancelAnimationFrame(rafId);
      handle.classList.remove("dragging");
      handle.removeEventListener("pointermove", onMove);
      handle.removeEventListener("pointerup", onUp);
    };
    handle.addEventListener("pointermove", onMove);
    handle.addEventListener("pointerup", onUp);
  };
}

let swipeLock = 0;
window.addEventListener("wheel", (e) => {
  if (!state || Math.abs(e.deltaX) < 35 || Math.abs(e.deltaX) < Math.abs(e.deltaY)) return;
  const now = Date.now();
  if (now - swipeLock < 450) return;
  swipeLock = now;
  const idx = state.spaces.findIndex((s) => s.id === state.active_space_id);
  const next = e.deltaX > 0 ? idx + 1 : idx - 1;
  if (next >= 0 && next < state.spaces.length) {
    post("switch_space", { space_id: state.spaces[next].id });
  }
}, { passive: true });

on("state", (snap) => { state = snap; render(); });
on("archived_data", (d) => { archivedItems = d.items || []; render(); });
on("toast", showToast);
on("rename_active_tab", () => {
  if (!state?.active_tab_id) return;
  editingTabId = state.active_tab_id;
  render();
  setTimeout(() => document.getElementById("tab-rename-input")?.focus(), 0);
});
on("omnibox_results", (d) => {
  const drop = document.getElementById("sb-omni-drop");
  if (!drop) return;
  const items = d?.results || [];
  sbOmniItems = items;
  sbOmniIdx = -1;
  if (!items.length) { drop.classList.add("hidden"); drop.innerHTML = ""; return; }
  drop.innerHTML = items.map((r) => `
    <button class="omni-item" type="button" data-omni-url="${esc(r.url)}" data-omni-tab="${esc(r.tab_id || "")}">
      <div class="omni-item-body">
        <div class="omni-item-title">${esc(r.title)}</div>
        <div class="omni-item-sub">${esc(r.subtitle)}</div>
      </div>
    </button>`).join("");
  drop.classList.remove("hidden");
  drop.querySelectorAll(".omni-item").forEach((b) => {
    b.onmousedown = (e) => {
      e.preventDefault();
      sbOmniIdx = -1;
      drop.classList.add("hidden");
      pendingRenderAfterBlur = false;
      if (b.dataset.omniTab) post("activate_tab", { tab_id: b.dataset.omniTab });
      else post("navigate", { url: b.dataset.omniUrl });
      document.getElementById("sb-url")?.blur();
    };
  });
});
on("focus_url", () => {
  const el = document.getElementById("sb-url");
  if (el) {
    el.focus();
    setTimeout(() => el.select(), 0);
  } else {
    post("open_command_bar");
  }
});
post("init");

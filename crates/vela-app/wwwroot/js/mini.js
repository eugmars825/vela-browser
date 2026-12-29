import { icon } from "./icons.js";
import { applyOs, applyTheme, on, post } from "./ipc.js";

const bar = document.getElementById("mini-bar");
let miniData = { url: "about:blank", engine: "chrome", space_name: "Personal", theme: "dust-slant", window_material: "mica", supports_native_glass: false };

function esc(s) {
  return String(s || "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}

function render() {
  if (!bar.dataset.dragWired) {
    bar.dataset.dragWired = "1";
    bar.addEventListener("mousedown", (e) => {
      if (e.button === 0 && !e.target.closest("button, input, a")) {
        post("window_drag", { target: "mini" });
      }
    });
    bar.addEventListener("dblclick", (e) => {
      if (!e.target.closest("button, input, a")) {
        post("window_toggle_maximize", { target: "mini" });
      }
    });
  }
  applyOs(miniData.os_name);
  applyTheme({ theme: miniData.theme, window_material: miniData.window_material, ui_zoom_pct: miniData.ui_zoom_pct || 100 }, miniData.custom_theme, miniData.supports_native_glass);
  const osNorm = String(miniData.os_name || "").toLowerCase();
  const isGecko = miniData.engine === "firefox" || miniData.engine === "gecko";
  const engClass = isGecko ? "firefox" : "chrome";
  const engLbl = isGecko ? "gecko" : (osNorm.includes("mac") ? "webkit" : (osNorm.includes("linux") ? "webkitgtk" : "chrome"));
  bar.innerHTML = `
    <span class="pill-tag ${engClass}">${esc(engLbl)}</span>
    <input class="float-url" id="mini-url" type="text" value="${esc(miniData.url)}" aria-label="Mini window URL" />
    <button class="slant-chip active" id="mini-promote" type="button">Open in ${esc(miniData.space_name || "Space")}</button>
    <button class="icon-btn" id="mini-close" type="button" title="Close Mini Window (Esc)" aria-label="Close Mini Window">${icon("close")}</button>
  `;
  document.getElementById("mini-url").addEventListener("keydown", (e) => {
    if (e.key === "Enter") post("mini_navigate", { url: e.target.value });
  });
  document.getElementById("mini-promote").onclick = () => post("mini_to_space");
  document.getElementById("mini-close").onclick = () => post("close_mini_window");
}

window.addEventListener("keydown", (e) => {
  if (e.key === "Escape") post("close_mini_window");
});

on("mini_info", (d) => { miniData = { ...miniData, ...d }; render(); });
render();

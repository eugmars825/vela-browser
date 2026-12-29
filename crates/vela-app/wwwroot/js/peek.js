import { icon } from "./icons.js";
import { applyOs, applyTheme, on, post } from "./ipc.js";

const bar = document.getElementById("peek-bar");
let peekData = { url: "about:blank", engine: "chrome", theme: "dust-slant", window_material: "mica", supports_native_glass: false };

function esc(s) {
  return String(s || "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}

function render() {
  if (!bar.dataset.dragWired) {
    bar.dataset.dragWired = "1";
    bar.addEventListener("mousedown", (e) => {
      if (e.button === 0 && !e.target.closest("button, input, a")) {
        post("window_drag", { target: "peek" });
      }
    });
    bar.addEventListener("dblclick", (e) => {
      if (!e.target.closest("button, input, a")) {
        post("window_toggle_maximize", { target: "peek" });
      }
    });
  }
  applyOs(peekData.os_name);
  applyTheme({ theme: peekData.theme, window_material: peekData.window_material, ui_zoom_pct: peekData.ui_zoom_pct || 100 }, peekData.custom_theme, peekData.supports_native_glass);
  const osNorm = String(peekData.os_name || "").toLowerCase();
  const isGecko = peekData.engine === "firefox" || peekData.engine === "gecko";
  const engClass = isGecko ? "firefox" : "chrome";
  const engLbl = isGecko ? "gecko" : (osNorm.includes("mac") ? "webkit" : (osNorm.includes("linux") ? "webkitgtk" : "chrome"));
  bar.innerHTML = `
    <span class="pill-tag ${engClass}">${esc(engLbl)}</span>
    <span class="float-url" title="${esc(peekData.url)}">${esc(peekData.url)}</span>
    <button class="btn-secondary btn-sm" id="pk-split" type="button" title="Expand into Split View" aria-label="Expand into Split View">${icon("split")}<span>Split</span></button>
    <button class="slant-chip active" id="pk-keep" type="button">Keep in Space</button>
    <button class="icon-btn" id="pk-close" type="button" title="Close Peek (Esc)" aria-label="Close Peek">${icon("close")}</button>
  `;
  document.getElementById("pk-split").onclick = () => post("peek_to_split");
  document.getElementById("pk-keep").onclick = () => post("peek_keep_in_space");
  document.getElementById("pk-close").onclick = () => post("close_peek");
}

window.addEventListener("keydown", (e) => {
  if (e.key === "Escape") post("close_peek");
});

on("peek_info", (d) => { peekData = { ...peekData, ...d }; render(); });
render();

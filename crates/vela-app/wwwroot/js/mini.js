import { icon } from "./icons.js";
import { applyTheme, on, post } from "./ipc.js";

const bar = document.getElementById("mini-bar");
let miniData = { url: "about:blank", engine: "chrome", space_name: "Personal", theme: "dust-slant", window_material: "mica", supports_native_glass: false };

function esc(s) {
  return String(s || "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}

function render() {
  applyTheme({ theme: miniData.theme, window_material: miniData.window_material }, miniData.custom_theme, miniData.supports_native_glass);
  bar.innerHTML = `
    <span class="pill-tag ${esc(miniData.engine)}">${esc(miniData.engine)}</span>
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

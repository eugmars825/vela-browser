const CLOSE_MS = 150;
const CHEVRON_SVG = `<svg class="icon glass-select-chevron" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" focusable="false"><path d="M5.5 7.5L10 12l4.5-4.5"/></svg>`;

let menuEl = null;
let activeTrigger = null;
let activeOptions = [];
let activeIdx = -1;
let closeTimer = 0;
let closeGen = 0;
let lastCloseTrigger = null;
let lastCloseAt = 0;
let globalsBound = false;
let lastOpenAt = 0;

function esc(value) {
  return String(value ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function reducedMotion() {
  return typeof window !== "undefined" &&
    window.matchMedia &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

function serializeAttrs(attrs) {
  if (!attrs) return "";
  if (typeof attrs === "string") return attrs.trim() ? ` ${attrs.trim()}` : "";
  const parts = [];
  for (const [k, v] of Object.entries(attrs)) {
    if (v === false || v === null || v === undefined) continue;
    if (v === true) parts.push(k);
    else parts.push(`${k}="${esc(v)}"`);
  }
  return parts.length ? ` ${parts.join(" ")}` : "";
}

export function glassSelectHtml({
  id = "",
  attrs = "",
  value = "",
  options = [],
  ariaLabel = "",
  className = "",
  disabled = false,
} = {}) {
  const norm = options.map((opt) => ({
    value: String(opt.value ?? ""),
    label: String(opt.label ?? opt.value ?? ""),
    disabled: Boolean(opt.disabled),
  }));
  const strVal = String(value ?? "");
  const chosen = norm.find((opt) => opt.value === strVal) || norm[0] || { value: strVal, label: strVal };
  const idAttr = id ? ` id="${esc(id)}"` : "";
  const labelAttr = ariaLabel ? ` aria-label="${esc(ariaLabel)}"` : "";
  const extraClass = className ? ` ${esc(className)}` : "";
  const disAttr = disabled ? " disabled" : "";
  const dataOpts = esc(JSON.stringify(norm));

  return `<div class="glass-select-wrap${extraClass}"><button class="glass-select-trigger" type="button" role="combobox" aria-haspopup="listbox" aria-expanded="false" data-glass-select data-value="${esc(chosen.value)}" data-options="${dataOpts}"${idAttr}${labelAttr}${serializeAttrs(attrs)}${disAttr}><span class="glass-select-label">${esc(chosen.label)}</span>${CHEVRON_SVG}</button></div>`;
}

function parseOptions(trigger) {
  try {
    const parsed = JSON.parse(trigger.dataset.options || "[]");
    if (Array.isArray(parsed)) return parsed;
  } catch {
    return [];
  }
  return [];
}

function firstEnabledIndex(options) {
  for (let i = 0; i < options.length; i += 1) {
    if (!options[i].disabled) return i;
  }
  return -1;
}

function lastEnabledIndex(options) {
  for (let i = options.length - 1; i >= 0; i -= 1) {
    if (!options[i].disabled) return i;
  }
  return -1;
}

function stepEnabledIndex(options, start, delta) {
  if (!options.length) return -1;
  let idx = start;
  for (let i = 0; i < options.length; i += 1) {
    idx = (idx + delta + options.length) % options.length;
    if (!options[idx].disabled) return idx;
  }
  return -1;
}

function ensureMenu() {
  if (menuEl && menuEl.isConnected) return menuEl;
  menuEl = document.createElement("div");
  menuEl.className = "glass-menu";
  menuEl.id = "glass-select-listbox";
  menuEl.setAttribute("role", "listbox");
  menuEl.hidden = true;
  document.body.appendChild(menuEl);
  return menuEl;
}

function positionMenu(trigger, menu) {
  const rect = trigger.getBoundingClientRect();
  const margin = 8;
  const gap = 4;
  const vw = window.innerWidth;
  const vh = window.innerHeight;

  menu.style.minWidth = `${Math.max(120, Math.round(rect.width))}px`;
  menu.style.maxWidth = `${Math.max(160, vw - margin * 2)}px`;
  menu.style.maxHeight = `${Math.max(120, vh - margin * 2)}px`;
  menu.style.left = `${margin}px`;
  menu.style.top = `${margin}px`;

  const naturalH = menu.scrollHeight + 2;
  const spaceBelow = vh - rect.bottom - gap - margin;
  const spaceAbove = rect.top - gap - margin;
  const openAbove = spaceBelow < Math.min(naturalH, 220) && spaceAbove > spaceBelow;
  const availH = Math.max(88, openAbove ? spaceAbove : spaceBelow);
  const finalH = Math.min(naturalH, availH, 320);

  menu.style.maxHeight = `${Math.round(finalH)}px`;
  const renderedW = Math.min(Math.max(rect.width, menu.offsetWidth), vw - margin * 2);
  const left = Math.max(margin, Math.min(rect.left, vw - renderedW - margin));
  const top = openAbove
    ? Math.max(margin, rect.top - gap - finalH)
    : Math.min(vh - margin - finalH, rect.bottom + gap);

  menu.style.left = `${Math.round(left)}px`;
  menu.style.top = `${Math.round(top)}px`;
  menu.dataset.side = openAbove ? "top" : "bottom";
}

function ensureOptionVisible(menu, el) {
  const top = el.offsetTop;
  const bottom = top + el.offsetHeight;
  if (top < menu.scrollTop) menu.scrollTop = top;
  else if (bottom > menu.scrollTop + menu.clientHeight) menu.scrollTop = bottom - menu.clientHeight;
}

function updateActiveOption(menu, idx) {
  activeIdx = idx;
  const items = menu.querySelectorAll(".glass-option");
  items.forEach((el, i) => {
    const isAct = i === idx;
    el.classList.toggle("is-active", isAct);
    if (isAct) {
      ensureOptionVisible(menu, el);
      if (activeTrigger) activeTrigger.setAttribute("aria-activedescendant", el.id);
    }
  });
  if (idx < 0 && activeTrigger) activeTrigger.removeAttribute("aria-activedescendant");
}

function setTriggerValue(trigger, nextVal, emit = false) {
  const options = parseOptions(trigger);
  const strVal = String(nextVal ?? "");
  const matched = options.find((opt) => opt.value === strVal);
  if (!matched) return;
  const changed = trigger.dataset.value !== matched.value;
  trigger.dataset.value = matched.value;
  const labelEl = trigger.querySelector(".glass-select-label");
  if (labelEl) labelEl.textContent = matched.label;
  if (emit && changed) {
    trigger.dispatchEvent(new CustomEvent("change", { detail: { value: matched.value }, bubbles: true }));
  }
}

export function closeGlassSelect({ restoreFocus = false, recordBounce = false } = {}) {
  if (!menuEl || !activeTrigger) return;
  const prevTrigger = activeTrigger;
  prevTrigger.setAttribute("aria-expanded", "false");
  prevTrigger.removeAttribute("aria-controls");
  prevTrigger.removeAttribute("aria-activedescendant");
  activeTrigger = null;
  activeOptions = [];
  activeIdx = -1;

  if (recordBounce) {
    lastCloseTrigger = prevTrigger;
    lastCloseAt = performance.now();
  }

  const gen = ++closeGen;
  clearTimeout(closeTimer);
  menuEl.classList.remove("open");

  if (reducedMotion()) {
    menuEl.hidden = true;
    menuEl.innerHTML = "";
  } else {
    closeTimer = window.setTimeout(() => {
      if (gen !== closeGen || !menuEl) return;
      menuEl.hidden = true;
      menuEl.innerHTML = "";
    }, CLOSE_MS);
  }

  if (restoreFocus && prevTrigger.isConnected) {
    prevTrigger.focus({ preventScroll: true });
  }
}

function selectOption(idx) {
  if (!activeTrigger || idx < 0 || idx >= activeOptions.length) return;
  const opt = activeOptions[idx];
  if (!opt || opt.disabled) return;
  const trig = activeTrigger;
  setTriggerValue(trig, opt.value, true);
  closeGlassSelect({ restoreFocus: true });
}

function openGlassSelect(trigger, preferredIdx = null) {
  if (trigger.disabled) return;
  const options = parseOptions(trigger);
  if (!options.length) return;

  const gen = ++closeGen;
  clearTimeout(closeTimer);

  if (activeTrigger && activeTrigger !== trigger) {
    activeTrigger.setAttribute("aria-expanded", "false");
    activeTrigger.removeAttribute("aria-controls");
    activeTrigger.removeAttribute("aria-activedescendant");
  }

  const menu = ensureMenu();
  activeTrigger = trigger;
  activeOptions = options;
  const curVal = trigger.dataset.value ?? "";

  menu.innerHTML = options.map((opt, idx) => {
    const selected = opt.value === curVal;
    const disAttr = opt.disabled ? ' aria-disabled="true"' : "";
    const optId = `glass-opt-${idx}`;
    return `<button class="glass-option${selected ? " is-selected" : ""}${opt.disabled ? " is-disabled" : ""}" id="${optId}" type="button" role="option" data-opt-idx="${idx}" aria-selected="${selected}"${disAttr}><span>${esc(opt.label)}</span></button>`;
  }).join("");

  menu.querySelectorAll(".glass-option").forEach((el) => {
    const idx = Number(el.dataset.optIdx);
    el.addEventListener("pointerenter", () => {
      if (!activeOptions[idx]?.disabled) updateActiveOption(menu, idx);
    });
    el.addEventListener("pointerdown", (e) => {
      e.preventDefault();
    });
    el.addEventListener("click", (e) => {
      e.preventDefault();
      e.stopPropagation();
      selectOption(idx);
    });
  });

  menu.hidden = false;
  lastOpenAt = performance.now();
  positionMenu(trigger, menu);
  trigger.setAttribute("aria-expanded", "true");
  trigger.setAttribute("aria-controls", menu.id);

  let startIdx = preferredIdx;
  if (startIdx === null || startIdx < 0 || startIdx >= options.length || options[startIdx]?.disabled) {
    const curIdx = options.findIndex((o) => o.value === curVal && !o.disabled);
    startIdx = curIdx >= 0 ? curIdx : firstEnabledIndex(options);
  }
  updateActiveOption(menu, startIdx);

  if (reducedMotion()) {
    menu.classList.add("open");
  } else {
    menu.classList.remove("open");
    requestAnimationFrame(() => {
      if (gen === closeGen && activeTrigger === trigger && menuEl) {
        menuEl.classList.add("open");
      }
    });
  }
}

function bindGlobals() {
  if (globalsBound) return;
  globalsBound = true;

  document.addEventListener("pointerdown", (e) => {
    if (!activeTrigger || !menuEl) return;
    if (menuEl.contains(e.target) || activeTrigger.contains(e.target)) return;
    closeGlassSelect({ recordBounce: true });
  }, true);

  document.addEventListener("click", (e) => {
    const label = e.target.closest("label[for]");
    if (!label) return;
    const targetId = label.getAttribute("for");
    const target = targetId ? document.getElementById(targetId) : null;
    if (!target || !target.hasAttribute("data-glass-select")) return;
    if (lastCloseTrigger === target && performance.now() - lastCloseAt < 250) {
      e.preventDefault();
      e.stopPropagation();
    }
  }, true);

  document.addEventListener("keydown", (e) => {
    if (!activeTrigger || !menuEl) return;
    const k = e.key;
    if (k === "ArrowDown") {
      e.preventDefault();
      updateActiveOption(menuEl, stepEnabledIndex(activeOptions, activeIdx, 1));
    } else if (k === "ArrowUp") {
      e.preventDefault();
      updateActiveOption(menuEl, stepEnabledIndex(activeOptions, activeIdx, -1));
    } else if (k === "Home") {
      e.preventDefault();
      updateActiveOption(menuEl, firstEnabledIndex(activeOptions));
    } else if (k === "End") {
      e.preventDefault();
      updateActiveOption(menuEl, lastEnabledIndex(activeOptions));
    } else if (k === "Enter" || k === " ") {
      e.preventDefault();
      selectOption(activeIdx);
    } else if (k === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      closeGlassSelect({ restoreFocus: true });
    } else if (k === "Tab") {
      closeGlassSelect({ restoreFocus: true });
    }
  }, true);

  window.addEventListener("resize", () => closeGlassSelect());
  window.addEventListener("scroll", (e) => {
    if (!activeTrigger || !menuEl) return;
    if (menuEl.contains(e.target) || performance.now() - lastOpenAt < 80) return;
    closeGlassSelect();
  }, true);
}

function attachValueProp(trigger) {
  if (Object.prototype.hasOwnProperty.call(trigger, "value")) return;
  Object.defineProperty(trigger, "value", {
    configurable: true,
    enumerable: true,
    get() {
      return trigger.dataset.value ?? "";
    },
    set(next) {
      setTriggerValue(trigger, next, false);
    },
  });
}

export function wireGlassSelects(root = document) {
  bindGlobals();
  if (activeTrigger && (!activeTrigger.isConnected || (root !== document && root.contains && root.contains(activeTrigger)))) {
    closeGlassSelect();
  }
  const triggers = root.querySelectorAll("[data-glass-select]");
  triggers.forEach((trigger) => {
    attachValueProp(trigger);
    if (trigger.dataset.glassWired === "1") return;
    trigger.dataset.glassWired = "1";

    trigger.addEventListener("click", (e) => {
      e.preventDefault();
      e.stopPropagation();
      if (lastCloseTrigger === trigger && performance.now() - lastCloseAt < 250) {
        return;
      }
      if (activeTrigger === trigger) {
        closeGlassSelect({ restoreFocus: true });
      } else {
        openGlassSelect(trigger);
      }
    });

    trigger.addEventListener("keydown", (e) => {
      if (activeTrigger === trigger) return;
      const k = e.key;
      const options = parseOptions(trigger);
      if (k === "ArrowDown") {
        e.preventDefault();
        const cur = options.findIndex((o) => o.value === trigger.dataset.value && !o.disabled);
        openGlassSelect(trigger, stepEnabledIndex(options, cur, 1));
      } else if (k === "ArrowUp") {
        e.preventDefault();
        const cur = options.findIndex((o) => o.value === trigger.dataset.value && !o.disabled);
        openGlassSelect(trigger, cur >= 0 ? stepEnabledIndex(options, cur, -1) : lastEnabledIndex(options));
      } else if (k === "Home") {
        e.preventDefault();
        openGlassSelect(trigger, firstEnabledIndex(options));
      } else if (k === "End") {
        e.preventDefault();
        openGlassSelect(trigger, lastEnabledIndex(options));
      }
    });
  });
}

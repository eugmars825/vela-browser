const THEME_KEY = "vela_site_theme";
const MATERIAL_KEY = "vela_site_material";
const VALID_THEMES = new Set(["glass-dark", "glass-light", "dust-slant", "night-sky", "warm-paper"]);
const VALID_MATERIALS = new Set(["mica", "mica-alt", "acrylic", "solid"]);

const MATERIAL_LABELS = {
  mica: "Mica glass active",
  "mica-alt": "Mica Alt active",
  acrylic: "Acrylic frosted + grain",
  solid: "Solid matte (0 blur)",
};

const RAM_STATES = {
  startup: {
    total: "201.2",
    host: 7.7,
    chrome: 193.4,
    ff: 0.0,
    desc: "Measured via ram_probe.py with 0 awake tabs, 5 hibernated tabs, and Gecko completely unloaded.",
    meta: "Source: tests/ram_probe.py (v0.3.6 Win11) | Awake: 0 | Hibernated: 5 | macOS startup: 61.96 MB",
  },
  "five-tabs": {
    total: "344.9",
    host: 7.8,
    chrome: 337.0,
    ff: 0.0,
    desc: "Active benchmark load with 5 Chrome Core tabs awake simultaneously and 5 hibernated tabs at 0 MB.",
    meta: "Source: tests/ram_probe.py (v0.3.6 Win11) | Awake: 5 | Hibernated: 5",
  },
  "post-trim": {
    total: "274.4",
    host: 7.7,
    chrome: 266.6,
    ff: 0.0,
    desc: "After 1-click Trim hibernated 4 background tabs and ran working-set trim, reclaiming 70.5 MB.",
    meta: "Source: tests/ram_probe.py (v0.3.6 Win11) | Awake: 1 | Hibernated: 9 | Reclaimed: 70.5 MB",
  },
};

const SHOT_GROUPS = [
  [
    {
      src: "./assets/02_home_split_zoom.png",
      w: 1280,
      h: 820,
      title: "Dust Slant Home & Split View",
      desc: "Direct URL bar, Zoom reset pill, 50% split ratio control, Links toggle, Focus icon, and pinned RAM HUD.",
      alt: "Vela Browser Home view showing active Split View, Link-to-Right toggle, Focus Curtain icon, Zoom pill, and live RAM HUD",
    },
    {
      src: "./assets/11_live_dual_core_split.png",
      w: 1280,
      h: 820,
      title: "Live Compiled Dual-Core Split",
      desc: "WebView2 Chrome Core and chromeless Gecko running side-by-side inside Vela on Windows 11. Uses the Mozilla Firefox browser.",
      alt: "Live compiled Vela Browser running Chrome Core and Gecko side-by-side",
    },
  ],
  [
    {
      src: "./assets/05_site_boost_studio.png",
      w: 1024,
      h: 960,
      title: "Site Boost Studio & Site Receipt",
      desc: "Font Override, Page Tint, Custom CSS, blocked tracker pills, Memory Policy chips, and 1-click Clear Site Data.",
      alt: "Vela Browser Site Controls showing Site Boost Studio, blocked tracker receipt pills, Memory Policy chips, and Clear Site Data button",
    },
    {
      src: "./assets/06_workspace_snapshots.png",
      w: 1024,
      h: 820,
      title: "All Tabs, Snapshots & .vela-pack",
      desc: "Save and restore Space tab sets at 0 MB standby or share zero-secret .vela-pack workspace bundles.",
      alt: "Vela Browser All Tabs view showing Workspace Snapshots, Shareable Workspace Pack card, and 0 MB standby badges",
    },
  ],
  [
    {
      src: "./assets/07_sidebar_220_notes.png",
      w: 1280,
      h: 820,
      title: "220px Sidebar & Encrypted Notes",
      desc: "Scheme-stripped URL input, 6-column nav strip, Space container badge, and AES-256-GCM side-by-side Notes.",
      alt: "Vela Browser 220px sidebar URL mode paired with side-by-side Encrypted Notes checklist",
    },
    {
      src: "./assets/09_dual_core_parity.png",
      w: 1280,
      h: 820,
      title: "Dual-Core Parity Inspector",
      desc: "Side-by-side Chrome Core vs Gecko metrics: viewport, scroll height, DOM nodes, broken images, and errors.",
      alt: "Vela Browser Dual-Core Parity inspector comparing Chrome Core and Gecko rendering metrics",
    },
  ],
  [
    {
      src: "./assets/03_warm_paper_home.png",
      w: 1280,
      h: 820,
      title: "Warm Paper Daylight Theme",
      desc: "Tokenized daylight cardstock palette with cobalt primary accent and WCAG AA contrast across all views.",
      alt: "Vela Browser Home view styled in the Warm Paper daylight theme",
    },
    {
      src: "./assets/04_night_sky_home.png",
      w: 1280,
      h: 820,
      title: "Night Sky Dark Theme",
      desc: "Deep slate cardstock cards with periwinkle primary accent and restrained contrast for long sessions.",
      alt: "Vela Browser Home view styled in the Night Sky dark theme",
    },
  ],
];

const INSTALL_COMMANDS = {
  windows: {
    cmd: [
      "git clone https://github.com/eugmars825/vela-browser.git",
      "cd vela-browser",
      "powershell -ExecutionPolicy Bypass -File scripts/build_windows.ps1",
      "dist\\VelaBrowser\\Launch_Vela.cmd",
    ].join("\n"),
    note: 'Requires Edge WebView2 Runtime (preinstalled on Windows 11). Native DWM Mica, Mica Alt, and Acrylic require Windows 11 22H2+ (build 22621+); older builds fall back cleanly to Solid. Prebuilt Windows .zip and SHA256SUMS.txt are on <a href="https://github.com/eugmars825/vela-browser/releases/latest" target="_blank" rel="noopener noreferrer">GitHub Releases</a> (currently unsigned).',
  },
  macos: {
    cmd: [
      "git clone https://github.com/eugmars825/vela-browser.git",
      "cd vela-browser",
      "./scripts/build_macos.sh",
      "open dist/Vela.app",
    ].join("\n"),
    note: 'Requires macOS 12+ and Xcode Command Line Tools. Supports 4 native NSVisualEffectView glass materials (Under Window, Sidebar, Frosted, Solid) across Glass Dark, Glass Light, and Night Sky. Prebuilt universal .dmg on <a href="https://github.com/eugmars825/vela-browser/releases/latest" target="_blank" rel="noopener noreferrer">GitHub Releases</a> is <strong>ad-hoc signed (not Apple Developer notarized)</strong>. After verifying SHA256SUMS.txt and dragging Vela.app to /Applications, Gatekeeper will warn on first launch: open <strong>System Settings &gt; Privacy &amp; Security &gt; Open Anyway</strong>, or run <code>xattr -dr com.apple.quarantine /Applications/Vela.app</code>.',
  },
  linux: {
    cmd: [
      "sudo apt-get install -y libgtk-3-dev libwebkit2gtk-4.1-dev libjavascriptcoregtk-4.1-dev libsoup-3.0-dev libssl-dev pkg-config",
      "git clone https://github.com/eugmars825/vela-browser.git",
      "cd vela-browser",
      "./scripts/build_linux.sh",
      "./dist/VelaBrowser-linux/bin/vela-browser",
    ].join("\n"),
    note: 'Supports X11 and Wayland using GTK3 Fixed containers and WebKit2GTK 4.1. Prebuilt Linux .tar.gz and SHA256SUMS.txt are on <a href="https://github.com/eugmars825/vela-browser/releases/latest" target="_blank" rel="noopener noreferrer">GitHub Releases</a> (currently unsigned).',
  },
};

function isReducedMotion() {
  return Boolean(window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches);
}

function updateMaterialStatus() {
  const statusEl = document.getElementById("material-mode-label");
  if (!statusEl) return;
  const theme = document.documentElement.getAttribute("data-theme") || "dust-slant";
  const material = document.documentElement.getAttribute("data-material") || "mica";
  if (theme.startsWith("glass-")) {
    statusEl.textContent = MATERIAL_LABELS[material] || MATERIAL_LABELS.mica;
  } else {
    statusEl.textContent = "Opaque theme (native glass applies to Glass Dark/Light)";
  }
}

let lastSiteThemeKey = null;
let siteThemeSwitchTimer = 0;

function triggerSiteThemeCrossfade(nextKey) {
  const root = document.documentElement;
  if (lastSiteThemeKey !== null && lastSiteThemeKey !== nextKey && root.dataset.motionReady === "true") {
    root.setAttribute("data-theme-switching", "true");
    clearTimeout(siteThemeSwitchTimer);
    siteThemeSwitchTimer = setTimeout(() => {
      root.removeAttribute("data-theme-switching");
    }, 500);
  }
  lastSiteThemeKey = nextKey;
}

function applyTheme(theme, interactive = false) {
  const next = VALID_THEMES.has(theme) ? theme : "dust-slant";
  const curMat = document.documentElement.getAttribute("data-material") || "mica";
  triggerSiteThemeCrossfade(`${next}|${curMat}`);
  document.documentElement.setAttribute("data-theme", next);
  try {
    localStorage.setItem(THEME_KEY, next);
  } catch {
    /* ignore storage errors */
  }
  document.querySelectorAll("[data-theme-pick]").forEach((btn) => {
    btn.setAttribute("aria-pressed", String(btn.dataset.themePick === next));
  });
  updateMaterialStatus();
  if (interactive) {
    triggerAnim(document.getElementById("material-mode-label"), "anim-pop-in");
  }
}

function applyMaterial(material, interactive = false) {
  const next = VALID_MATERIALS.has(material) ? material : "mica";
  const curTheme = document.documentElement.getAttribute("data-theme") || "dust-slant";
  triggerSiteThemeCrossfade(`${curTheme}|${next}`);
  document.documentElement.setAttribute("data-material", next);
  try {
    localStorage.setItem(MATERIAL_KEY, next);
  } catch {
    /* ignore storage errors */
  }
  document.querySelectorAll("[data-material-pick]").forEach((btn) => {
    btn.setAttribute("aria-pressed", String(btn.dataset.materialPick === next));
  });
  updateMaterialStatus();
  if (interactive) {
    triggerAnim(document.getElementById("material-mode-label"), "anim-pop-in");
  }
}

function initAppearance() {
  let initialTheme = "dust-slant";
  let initialMaterial = "mica";
  try {
    const savedTheme = localStorage.getItem(THEME_KEY);
    if (savedTheme && VALID_THEMES.has(savedTheme)) initialTheme = savedTheme;
    const savedMat = localStorage.getItem(MATERIAL_KEY);
    if (savedMat && VALID_MATERIALS.has(savedMat)) initialMaterial = savedMat;
  } catch {
    /* ignore */
  }
  applyTheme(initialTheme);
  applyMaterial(initialMaterial);

  document.querySelectorAll("[data-theme-pick]").forEach((btn) => {
    btn.addEventListener("click", () => applyTheme(btn.dataset.themePick, true));
  });
  document.querySelectorAll("[data-material-pick]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const curTheme = document.documentElement.getAttribute("data-theme") || "glass-dark";
      if (!curTheme.startsWith("glass-")) {
        applyTheme("glass-dark", true);
      }
      applyMaterial(btn.dataset.materialPick, true);
    });
  });

  // Enable cross-fade transitions only after first paint (zero startup flash)
  requestAnimationFrame(() => {
    requestAnimationFrame(() => {
      document.documentElement.setAttribute("data-motion-ready", "true");
    });
  });
}

function initActiveNav() {
  const links = Array.from(document.querySelectorAll(".nav-links .nav-link[href^='#']"));
  if (!links.length || !("IntersectionObserver" in window)) return;
  const targets = links
    .map((l) => ({ link: l, section: document.getElementById(l.getAttribute("href").slice(1)) }))
    .filter((item) => item.section);

  const setActive = (id) => {
    for (const item of targets) {
      const on = item.section.id === id;
      item.link.classList.toggle("is-active", on);
      if (on) item.link.setAttribute("aria-current", "location");
      else item.link.removeAttribute("aria-current");
    }
  };

  const obs = new IntersectionObserver(
    (entries) => {
      const visible = entries
        .filter((e) => e.isIntersecting)
        .sort((a, b) => b.intersectionRatio - a.intersectionRatio);
      if (visible.length) setActive(visible[0].target.id);
    },
    { rootMargin: "-20% 0px -60% 0px", threshold: [0.1, 0.3, 0.6] },
  );
  targets.forEach((item) => obs.observe(item.section));
}

function initMobileMenu() {
  const toggle = document.getElementById("mobile-nav-toggle");
  const drawer = document.getElementById("mobile-drawer");
  if (!toggle || !drawer) return;

  const setOpen = (open, restoreFocus = false) => {
    drawer.classList.toggle("open", open);
    toggle.setAttribute("aria-expanded", String(open));
    if (!open && restoreFocus) toggle.focus();
  };

  toggle.addEventListener("click", () => {
    setOpen(!drawer.classList.contains("open"));
  });

  drawer.querySelectorAll("a").forEach((link) => {
    link.addEventListener("click", () => setOpen(false));
  });

  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && drawer.classList.contains("open")) {
      setOpen(false, true);
    }
  });
}

function initRamBoard() {
  const totalEl = document.getElementById("ram-total-val");
  const descEl = document.getElementById("ram-state-desc");
  const metaEl = document.getElementById("ram-state-meta");
  const bHost = document.getElementById("bar-host-fill");
  const bChr = document.getElementById("bar-chrome-fill");
  const bFf = document.getElementById("bar-ff-fill");
  const vHost = document.getElementById("bar-host-val");
  const vChr = document.getElementById("bar-chrome-val");
  const vFf = document.getElementById("bar-ff-val");
  const btns = Array.from(document.querySelectorAll("[data-ram-state]"));
  if (!totalEl || !btns.length) return;

  const maxRef = 350;
  const selectState = (key, interactive = false) => {
    const item = RAM_STATES[key];
    if (!item) return;
    renderOdometer(totalEl, item.total);
    descEl.textContent = item.desc;
    metaEl.textContent = item.meta;
    if (interactive) {
      triggerAnim(descEl, "anim-swap-in");
      triggerAnim(metaEl, "anim-swap-in");
    }
    vHost.textContent = `${item.host.toFixed(item.host % 1 === 0 ? 1 : 2).replace(/\.00$/, ".0")} MB`;
    vChr.textContent = `${item.chrome.toFixed(key === "e2e-standby" ? 2 : 1)} MB`;
    vFf.textContent = `${item.ff.toFixed(1)} MB`;
    bHost.style.height = `${Math.max(5, Math.round((item.host / maxRef) * 100))}%`;
    bChr.style.height = `${Math.max(10, Math.round((item.chrome / maxRef) * 100))}%`;
    bFf.style.height = item.ff > 0 ? `${Math.max(8, Math.round((item.ff / maxRef) * 100))}%` : "3%";
    btns.forEach((b) => {
      const on = b.dataset.ramState === key;
      b.classList.toggle("active", on);
      b.setAttribute("aria-pressed", String(on));
    });
  };

  btns.forEach((b) => b.addEventListener("click", () => selectState(b.dataset.ramState, true)));
  selectState("startup", false);
}

function initGallery() {
  const tabs = Array.from(document.querySelectorAll("[data-shot]"));
  const panel = document.getElementById("gallery-panel");
  const img = document.getElementById("wb-img");
  const title = document.getElementById("wb-title");
  const desc = document.getElementById("wb-desc");
  const openBtn = document.getElementById("lightbox-open-btn");
  const img2 = document.getElementById("wb-img-2");
  const title2 = document.getElementById("wb-title-2");
  const desc2 = document.getElementById("wb-desc-2");
  const openBtn2 = document.getElementById("lightbox-open-btn-2");
  const modal = document.getElementById("lightbox-modal");
  const closeBtn = document.getElementById("lightbox-close-btn");
  const lbImg = document.getElementById("lightbox-img");
  const lbTitle = document.getElementById("lightbox-title");
  if (!tabs.length || !img) return;

  let currentIdx = 0;
  let lastTriggerBtn = openBtn;
  let modalGen = 0;

  const applyCard = (shot, imgEl, titleEl, descEl, animCls, interactive) => {
    if (!shot || !imgEl) return;
    imgEl.src = shot.src;
    imgEl.width = shot.w;
    imgEl.height = shot.h;
    imgEl.alt = shot.alt;
    if (titleEl) titleEl.textContent = shot.title;
    if (descEl) descEl.textContent = shot.desc;
    if (interactive) {
      imgEl.classList.remove("anim-slide-next", "anim-slide-prev");
      triggerAnim(imgEl, animCls);
      triggerAnim(titleEl, "anim-swap-in");
      triggerAnim(descEl, "anim-swap-in");
    }
  };

  const selectShot = (idx, focusTab = false, interactive = false) => {
    const safeIdx = (idx + SHOT_GROUPS.length) % SHOT_GROUPS.length;
    const prevIdx = currentIdx;
    currentIdx = safeIdx;
    const pair = SHOT_GROUPS[safeIdx];
    const anim = safeIdx !== prevIdx
      ? (((safeIdx - prevIdx + SHOT_GROUPS.length) % SHOT_GROUPS.length <= SHOT_GROUPS.length / 2)
        ? "anim-slide-next"
        : "anim-slide-prev")
      : "";
    const shouldAnim = Boolean(interactive && anim);
    applyCard(pair[0], img, title, desc, anim, shouldAnim);
    applyCard(pair[1], img2, title2, desc2, anim, shouldAnim);
    if (panel && tabs[safeIdx].id) {
      panel.setAttribute("aria-labelledby", tabs[safeIdx].id);
    }
    tabs.forEach((t, i) => {
      const active = i === safeIdx;
      t.classList.toggle("active", active);
      t.setAttribute("aria-selected", String(active));
      t.tabIndex = active ? 0 : -1;
    });
    if (focusTab) tabs[safeIdx].focus();
  };

  tabs.forEach((t) => {
    t.addEventListener("click", () => selectShot(Number(t.dataset.shot), false, true));
    t.addEventListener("keydown", (e) => {
      const baseIdx = Number(t.dataset.shot);
      if (e.key === "ArrowRight") {
        e.preventDefault();
        selectShot(baseIdx + 1, true, true);
      } else if (e.key === "ArrowLeft") {
        e.preventDefault();
        selectShot(baseIdx - 1, true, true);
      } else if (e.key === "Home") {
        e.preventDefault();
        selectShot(0, true, true);
      } else if (e.key === "End") {
        e.preventDefault();
        selectShot(SHOT_GROUPS.length - 1, true, true);
      }
    });
  });

  if (openBtn && modal && closeBtn && lbImg && lbTitle) {
    const openModalFor = (cardIdx, triggerEl) => {
      const s = SHOT_GROUPS[currentIdx]?.[cardIdx];
      if (!s) return;
      modalGen += 1;
      lastTriggerBtn = triggerEl || openBtn;
      lbImg.src = s.src;
      lbImg.width = s.w;
      lbImg.height = s.h;
      lbImg.alt = s.alt;
      lbTitle.textContent = s.title;
      if (!modal.open) modal.showModal();
      requestAnimationFrame(() => {
        modal.classList.add("open");
      });
      closeBtn.focus();
    };

    const closeModal = () => {
      const gen = ++modalGen;
      modal.classList.remove("open");
      const finish = () => {
        if (gen !== modalGen) return;
        if (modal.open) modal.close();
        (lastTriggerBtn || openBtn).focus();
      };
      if (isReducedMotion()) finish();
      else setTimeout(finish, 195);
    };

    openBtn.addEventListener("click", () => openModalFor(0, openBtn));
    img.style.cursor = "pointer";
    img.addEventListener("click", () => openModalFor(0, openBtn));
    if (openBtn2 && img2) {
      openBtn2.addEventListener("click", () => openModalFor(1, openBtn2));
      img2.style.cursor = "pointer";
      img2.addEventListener("click", () => openModalFor(1, openBtn2));
    }
    closeBtn.addEventListener("click", closeModal);
    modal.addEventListener("click", (e) => {
      if (e.target === modal) closeModal();
    });
    modal.addEventListener("cancel", (e) => {
      e.preventDefault();
      closeModal();
    });
  }

  selectShot(0);
}

function initCompareFilter() {
  const chips = Array.from(document.querySelectorAll("[data-cmp-filter]"));
  const search = document.getElementById("compare-search");
  const rows = Array.from(document.querySelectorAll("#compare-tbody tr"));
  const table = document.getElementById("compare-table");
  const empty = document.getElementById("compare-empty");
  const resetBtn = document.getElementById("compare-reset-btn");
  if (!rows.length) return;

  let activeCat = "all";

  const applyFilter = (interactive = false) => {
    const q = (search?.value || "").trim().toLowerCase();
    let visible = 0;
    for (const row of rows) {
      const catOk = activeCat === "all" || row.dataset.cat === activeCat;
      const textOk = !q || row.textContent.toLowerCase().includes(q);
      const show = catOk && textOk;
      row.classList.toggle("hidden", !show);
      if (show) {
        if (interactive) triggerAnim(row, "anim-row-in", visible * 28);
        visible++;
      }
    }
    if (empty) {
      empty.classList.toggle("hidden", visible > 0);
      if (interactive && visible === 0) triggerAnim(empty, "anim-swap-in");
    }
    if (table) table.classList.toggle("hidden", visible === 0);
  };

  chips.forEach((c) => {
    c.addEventListener("click", () => {
      activeCat = c.dataset.cmpFilter;
      chips.forEach((x) => {
        const on = x.dataset.cmpFilter === activeCat;
        x.classList.toggle("active", on);
        x.setAttribute("aria-pressed", String(on));
      });
      applyFilter(true);
    });
  });

  if (search) search.addEventListener("input", () => applyFilter(true));
  if (resetBtn) {
    resetBtn.addEventListener("click", () => {
      activeCat = "all";
      if (search) search.value = "";
      chips.forEach((x) => {
        const on = x.dataset.cmpFilter === "all";
        x.classList.toggle("active", on);
        x.setAttribute("aria-pressed", String(on));
      });
      applyFilter(true);
    });
  }
}

function initInstall() {
  const tabs = Array.from(document.querySelectorAll("[data-os]"));
  const panel = document.getElementById("install-panel");
  const cmdEl = document.getElementById("install-cmd");
  const noteEl = document.getElementById("install-note");
  const copyBtn = document.getElementById("copy-cmd-btn");
  const statusEl = document.getElementById("copy-status");
  if (!tabs.length || !cmdEl || !copyBtn) return;

  let currentOs = "windows";
  let statusTimer = 0;

  const setOs = (os, focusTab = false, interactive = false) => {
    const data = INSTALL_COMMANDS[os];
    if (!data) return;
    currentOs = os;
    cmdEl.textContent = data.cmd;
    if (noteEl) noteEl.innerHTML = data.note;
    if (statusEl) statusEl.textContent = "";
    if (interactive) {
      triggerAnim(cmdEl, "anim-swap-in");
      if (noteEl) triggerAnim(noteEl, "anim-swap-in");
    }
    tabs.forEach((t) => {
      const on = t.dataset.os === os;
      t.classList.toggle("active", on);
      t.setAttribute("aria-selected", String(on));
      t.tabIndex = on ? 0 : -1;
      if (on && panel && t.id) panel.setAttribute("aria-labelledby", t.id);
      if (on && focusTab) t.focus();
    });
  };

  tabs.forEach((t, idx) => {
    t.addEventListener("click", () => setOs(t.dataset.os, false, true));
    t.addEventListener("keydown", (e) => {
      if (e.key === "ArrowRight") {
        e.preventDefault();
        setOs(tabs[(idx + 1) % tabs.length].dataset.os, true, true);
      } else if (e.key === "ArrowLeft") {
        e.preventDefault();
        setOs(tabs[(idx - 1 + tabs.length) % tabs.length].dataset.os, true, true);
      } else if (e.key === "Home") {
        e.preventDefault();
        setOs(tabs[0].dataset.os, true, true);
      } else if (e.key === "End") {
        e.preventDefault();
        setOs(tabs[tabs.length - 1].dataset.os, true, true);
      }
    });
  });

  setOs("windows", false, false);

  copyBtn.addEventListener("click", async () => {
    const text = INSTALL_COMMANDS[currentOs].cmd;
    clearTimeout(statusTimer);
    try {
      if (navigator.clipboard && navigator.clipboard.writeText) {
        await navigator.clipboard.writeText(text);
      } else {
        const ta = document.createElement("textarea");
        ta.value = text;
        ta.setAttribute("readonly", "");
        ta.style.position = "fixed";
        ta.style.opacity = "0";
        document.body.appendChild(ta);
        ta.select();
        const ok = document.execCommand("copy");
        ta.remove();
        if (!ok) throw new Error("copy failed");
      }
      if (statusEl) {
        statusEl.textContent = "Copied command";
        triggerAnim(statusEl, "anim-pop-in");
      }
    } catch {
      if (statusEl) {
        statusEl.textContent = "Copy blocked; select command manually";
        triggerAnim(statusEl, "anim-pop-in");
      }
    }
    statusTimer = setTimeout(() => {
      if (statusEl) statusEl.textContent = "";
    }, 3500);
  });
}

function renderOdometer(el, numStr) {
  if (!el) return;
  const s = String(numStr);
  if (isReducedMotion()) {
    el.innerHTML = `${s}<span class="unit">MB</span>`;
    return;
  }
  const digits = s.split("").map((ch) => {
    if (ch >= "0" && ch <= "9") {
      const n = Number(ch);
      const strip = "01234567890123456789".split("").map((d) => `<span>${d}</span>`).join("");
      return `<span class="odo-digit"><span class="odo-strip" data-target="${n}">${strip}</span></span>`;
    }
    return `<span class="odo-sep">${ch}</span>`;
  }).join("");
  el.innerHTML = `<span class="sr-only">${s} MB</span><span class="odo-visual" aria-hidden="true">${digits}</span><span class="unit" aria-hidden="true">MB</span>`;
  requestAnimationFrame(() => {
    el.querySelectorAll(".odo-strip").forEach((strip, idx) => {
      const target = Number(strip.dataset.target || 0);
      strip.style.transitionDelay = `${idx * 45}ms`;
      strip.style.transform = `translateY(-${(10 + target) * 5}%)`;
    });
  });
}

function initCurtainBend() {
  const sheet = document.getElementById("curtain-sheet");
  const rimSvg = document.getElementById("bend-rim");
  const rimGlow = document.getElementById("bend-rim-glow");
  const rimCore = document.getElementById("bend-rim-core");
  if (!sheet || !rimSvg || !rimGlow || !rimCore || isReducedMotion()) return;

  let lastY = window.scrollY;
  let lastT = performance.now();
  let bend = 0;

  const tick = (now) => {
    const dt = Math.max(8, now - lastT);
    const y = window.scrollY;
    const vel = Math.abs(y - lastY) / dt;
    lastY = y;
    lastT = now;

    const wide = window.innerWidth >= 860;
    const r = sheet.getBoundingClientRect();
    const edgeVisible = wide && r.top > -90 && r.top < window.innerHeight + 20;
    const target = edgeVisible ? Math.min(44, vel * 19) : 0;
    bend += (target - bend) * 0.18;
    if (bend < 0.25 && target === 0) bend = 0;

    if (bend > 0.4 && edgeVisible) {
      const w = Math.max(1, r.width);
      const h = Math.max(1, r.height);
      const p = bend.toFixed(1);
      sheet.style.clipPath = `path("M0 ${p} Q${(w / 2).toFixed(1)} 0 ${w.toFixed(1)} ${p} V${h.toFixed(1)} H0 Z")`;
      const yEdge = (r.top + bend).toFixed(1);
      const yPeak = r.top.toFixed(1);
      const d = `M0 ${yEdge} Q${(window.innerWidth / 2).toFixed(1)} ${yPeak} ${window.innerWidth} ${yEdge}`;
      rimGlow.setAttribute("d", d);
      rimCore.setAttribute("d", d);
      rimSvg.classList.add("is-bending");
    } else {
      sheet.style.clipPath = "";
      rimSvg.classList.remove("is-bending");
    }
    requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
}

function initHeroSpotlight() {
  const poster = document.querySelector(".hero-poster");
  const lit = document.getElementById("poster-silhouettes-lit");
  const ring = document.getElementById("hero-spotlight-ring");
  if (!poster || !lit || !ring || isReducedMotion()) return;
  if (!window.matchMedia("(hover: hover) and (pointer: fine)").matches) return;

  let tx = 0;
  let ty = 0;
  let x = 0;
  let y = 0;
  let tr = 0;
  let r = 0;
  let active = false;
  let rafId = 0;

  const step = () => {
    x += (tx - x) * 0.22;
    y += (ty - y) * 0.22;
    r += (tr - r) * 0.2;
    lit.style.clipPath = `circle(${Math.max(0, r).toFixed(1)}px at ${x.toFixed(1)}px ${y.toFixed(1)}px)`;
    lit.style.opacity = r > 2 ? "1" : "0";
    ring.style.transform = `translate3d(${(x - 90).toFixed(1)}px, ${(y - 90).toFixed(1)}px, 0) scale(${Math.max(0.01, r / 90).toFixed(3)})`;
    ring.style.opacity = r > 6 ? "1" : "0";
    if (active || r > 0.5) {
      rafId = requestAnimationFrame(step);
    } else {
      rafId = 0;
      lit.style.opacity = "0";
      ring.style.opacity = "0";
    }
  };

  poster.addEventListener("pointermove", (e) => {
    const theme = document.documentElement.getAttribute("data-theme") || "dust-slant";
    if (theme.startsWith("glass-")) {
      tr = 0;
      return;
    }
    const rect = poster.getBoundingClientRect();
    tx = e.clientX - rect.left;
    ty = e.clientY - rect.top;
    if (!active) {
      x = tx;
      y = ty;
    }
    const inRightBand = tx > rect.width * 0.42;
    tr = inRightBand ? 90 : 0;
    active = true;
    if (!rafId) rafId = requestAnimationFrame(step);
  });

  poster.addEventListener("pointerleave", () => {
    active = false;
    tr = 0;
    if (!rafId) rafId = requestAnimationFrame(step);
  });
}

function initRollingText() {
  if (isReducedMotion()) return;
  document.querySelectorAll("[data-roll]").forEach((el) => {
    const text = el.textContent.trim();
    if (!text) return;
    el.setAttribute("aria-label", text);
    const wrap = document.createElement("span");
    wrap.className = "rolling-text";
    wrap.setAttribute("aria-hidden", "true");
    Array.from(text).forEach((ch, idx) => {
      const slot = document.createElement("span");
      slot.className = "rt-char";
      slot.style.setProperty("--rt-d", `${idx * 18}ms`);
      const safe = ch === " " ? "\u00a0" : ch;
      const orig = document.createElement("span");
      orig.className = "rt-orig";
      orig.textContent = safe;
      const clone = document.createElement("span");
      clone.className = "rt-clone";
      clone.textContent = safe;
      slot.appendChild(orig);
      slot.appendChild(clone);
      wrap.appendChild(slot);
    });
    el.textContent = "";
    el.appendChild(wrap);
  });
}

function initLetterReveals() {
  const headings = Array.from(document.querySelectorAll("h2.section-title"));
  if (!headings.length) return;
  if (isReducedMotion() || !("IntersectionObserver" in window)) {
    headings.forEach((h) => h.classList.add("is-revealed"));
    return;
  }
  headings.forEach((h) => {
    const raw = h.textContent.trim();
    if (!raw) return;
    h.setAttribute("aria-label", raw);
    h.textContent = "";
    raw.split(/\s+/).forEach((word, wi) => {
      const mask = document.createElement("span");
      mask.className = "lr-mask";
      mask.setAttribute("aria-hidden", "true");
      const inner = document.createElement("span");
      inner.className = "lr-word";
      inner.style.setProperty("--lr-d", `${wi * 65}ms`);
      inner.textContent = word;
      mask.appendChild(inner);
      h.appendChild(mask);
      h.appendChild(document.createTextNode(" "));
    });
  });

  const obs = new IntersectionObserver((entries) => {
    entries.forEach((en) => {
      if (en.isIntersecting) {
        en.target.classList.add("is-revealed");
        obs.unobserve(en.target);
      }
    });
  }, { threshold: 0.12 });
  headings.forEach((h) => obs.observe(h));
}

function triggerAnim(el, cls, delayMs = 0) {
  if (!el || isReducedMotion()) return;
  el.classList.remove(cls);
  if (delayMs > 0) {
    el.style.setProperty("--row-d", `${delayMs}ms`);
  } else {
    el.style.removeProperty("--row-d");
  }
  void el.offsetWidth;
  el.classList.add(cls);
  const cleanup = () => {
    el.classList.remove(cls);
    el.style.removeProperty("--row-d");
  };
  el.addEventListener("animationend", cleanup, { once: true });
}

function initClickAnimations() {
  if (isReducedMotion()) return;
  document.addEventListener("click", (e) => {
    const target = e.target && e.target.closest ? e.target.closest('button, a[href], [role="tab"]') : null;
    if (!target) return;

    if (e.clientX || e.clientY) {
      const ripple = document.createElement("span");
      ripple.className = "click-ripple";
      ripple.setAttribute("aria-hidden", "true");
      ripple.style.left = `${e.clientX}px`;
      ripple.style.top = `${e.clientY}px`;
      document.body.appendChild(ripple);
      let removed = false;
      const done = () => {
        if (removed) return;
        removed = true;
        ripple.remove();
      };
      ripple.addEventListener("animationend", done, { once: true });
      setTimeout(done, 420);
    }

    const link = target.matches('a[href^="#"]') ? target : null;
    if (link) {
      const id = link.getAttribute("href").slice(1);
      const sec = id ? document.getElementById(id) : null;
      if (sec) {
        triggerAnim(sec, "anim-section-arrive");
      }
    }
  });
}

function initHeroVideo() {
  const v = document.getElementById("hero-demo-video");
  if (!v) return;
  if (isReducedMotion()) {
    v.removeAttribute("autoplay");
    v.pause();
  }
}

initAppearance();
initActiveNav();
initMobileMenu();
initRamBoard();
initGallery();
initCompareFilter();
initInstall();
initCurtainBend();
initHeroSpotlight();
initRollingText();
initLetterReveals();
initClickAnimations();
initHeroVideo();

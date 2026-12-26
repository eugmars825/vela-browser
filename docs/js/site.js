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
    total: "190.6",
    host: 6.5,
    chrome: 184.2,
    ff: 0.0,
    desc: "Measured via ram_probe.py with 0 awake tabs, 5 hibernated tabs, and Firefox Core completely unloaded.",
    meta: "Source: tests/ram_probe.py | Awake: 0 | Hibernated: 5",
  },
  "five-tabs": {
    total: "346.9",
    host: 7.4,
    chrome: 339.4,
    ff: 0.0,
    desc: "Active benchmark load with 5 Chrome Core tabs awake simultaneously and 5 hibernated tabs at 0 MB.",
    meta: "Source: tests/ram_probe.py | Awake: 5 | Hibernated: 5",
  },
  "post-trim": {
    total: "277.4",
    host: 7.4,
    chrome: 270.0,
    ff: 0.0,
    desc: "After 1-click Trim hibernated 4 background tabs and ran working-set trim, reclaiming 69.5 MB.",
    meta: "Source: tests/ram_probe.py | Awake: 1 | Hibernated: 9 | Reclaimed: 69.5 MB",
  },
  "e2e-standby": {
    total: "193.15",
    host: 6.96,
    chrome: 186.19,
    ff: 0.0,
    desc: "Live desktop E2E startup inside frameless Win32 shell (caption=1px, visible_toplevel_leaks=0, supports_native_glass=true).",
    meta: "Source: tests/verify_live_browser.py | Standby Firefox: 0.0 MB",
  },
};

const SHOTS = [
  {
    src: "./assets/02_home_split_zoom.png",
    w: 1280,
    h: 820,
    title: "Home with Split View, Link-to-Right & Focus Curtain",
    desc: "Direct URL bar, Zoom reset pill, 50% split ratio control, Links toggle, Focus icon, and pinned RAM HUD.",
    alt: "Vela Browser Home view showing active Split View, Link-to-Right toggle, Focus Curtain icon, Zoom pill, and live RAM HUD",
  },
  {
    src: "./assets/05_site_boost_studio.png",
    w: 1024,
    h: 960,
    title: "Site Boost Studio & Privacy / RAM X-Ray (Site Receipt)",
    desc: "Font Override, Page Tint, Custom CSS, blocked tracker pills, Memory Policy chips, and 1-click Clear Site Data.",
    alt: "Vela Browser Site Controls showing Site Boost Studio, blocked tracker receipt pills, Memory Policy chips, and Clear Site Data button",
  },
  {
    src: "./assets/06_workspace_snapshots.png",
    w: 1024,
    h: 820,
    title: "All Tabs, Workspace Snapshots & .vela-pack",
    desc: "Save and restore Space tab sets at 0 MB standby or share zero-secret .vela-pack workspace bundles.",
    alt: "Vela Browser All Tabs view showing Workspace Snapshots, Shareable Workspace Pack card, and 0 MB standby badges",
  },
  {
    src: "./assets/07_sidebar_220_notes.png",
    w: 1280,
    h: 820,
    title: "220px Sidebar URL Mode & Encrypted Notes",
    desc: "Scheme-stripped URL input, 6-column nav strip, Space container badge, and AES-256-GCM side-by-side Notes.",
    alt: "Vela Browser 220px sidebar URL mode paired with side-by-side Encrypted Notes checklist",
  },
  {
    src: "./assets/09_dual_core_parity.png",
    w: 1280,
    h: 820,
    title: "Dual-Core Parity Inspector",
    desc: "Side-by-side Chrome Core vs Firefox Core metrics: viewport, scroll height, DOM nodes, broken images, and errors.",
    alt: "Vela Browser Dual-Core Parity inspector comparing Chrome Core and Firefox Core rendering metrics",
  },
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
    title: "Night Sky Dark Cardstock Theme",
    desc: "Deep slate cardstock cards with periwinkle primary accent and restrained contrast for long sessions.",
    alt: "Vela Browser Home view styled in the Night Sky dark theme",
  },
  {
    src: "./assets/11_live_dual_core_split.png",
    w: 1280,
    h: 820,
    title: "Live Compiled Dual-Core Split Reference",
    desc: "WebView2 Chrome Core and chromeless Mozilla Firefox running side-by-side inside Vela on Windows 11.",
    alt: "Live compiled Vela Browser running Chrome Core and Firefox Core side-by-side",
  },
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
    note: 'Requires macOS 12+ and Xcode Command Line Tools. Prebuilt universal .dmg (Vela.app + /Applications, ad-hoc signed for Apple Silicon and Intel) and SHA256SUMS.txt are on <a href="https://github.com/eugmars825/vela-browser/releases/latest" target="_blank" rel="noopener noreferrer">GitHub Releases</a>. Package locally with scripts/package_macos_dmg.sh.',
  },
  linux: {
    cmd: [
      "sudo apt-get install -y libgtk-3-dev libwebkit2gtk-4.1-dev libjavascriptcoregtk-4.1-dev libsoup-3.0-dev pkg-config",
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
    statusEl.textContent = "Opaque theme (DWM applies to Glass Dark/Light)";
  }
}

function applyTheme(theme) {
  const next = VALID_THEMES.has(theme) ? theme : "dust-slant";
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
}

function applyMaterial(material) {
  const next = VALID_MATERIALS.has(material) ? material : "mica";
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
    btn.addEventListener("click", () => applyTheme(btn.dataset.themePick));
  });
  document.querySelectorAll("[data-material-pick]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const curTheme = document.documentElement.getAttribute("data-theme") || "glass-dark";
      if (!curTheme.startsWith("glass-")) {
        applyTheme("glass-dark");
      }
      applyMaterial(btn.dataset.materialPick);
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
  const selectState = (key) => {
    const item = RAM_STATES[key];
    if (!item) return;
    renderOdometer(totalEl, item.total);
    descEl.textContent = item.desc;
    metaEl.textContent = item.meta;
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

  btns.forEach((b) => b.addEventListener("click", () => selectState(b.dataset.ramState)));
  selectState("startup");
}

function initGallery() {
  const tabs = Array.from(document.querySelectorAll("[data-shot]"));
  const panel = document.getElementById("gallery-panel");
  const img = document.getElementById("wb-img");
  const title = document.getElementById("wb-title");
  const desc = document.getElementById("wb-desc");
  const openBtn = document.getElementById("lightbox-open-btn");
  const modal = document.getElementById("lightbox-modal");
  const closeBtn = document.getElementById("lightbox-close-btn");
  const lbImg = document.getElementById("lightbox-img");
  const lbTitle = document.getElementById("lightbox-title");
  if (!tabs.length || !img) return;

  let currentIdx = 0;
  let modalGen = 0;

  const selectShot = (idx, focusTab = false) => {
    const safeIdx = (idx + SHOTS.length) % SHOTS.length;
    currentIdx = safeIdx;
    const s = SHOTS[safeIdx];
    img.src = s.src;
    img.width = s.w;
    img.height = s.h;
    img.alt = s.alt;
    title.textContent = s.title;
    desc.textContent = s.desc;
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
    t.addEventListener("click", () => selectShot(Number(t.dataset.shot)));
    t.addEventListener("keydown", (e) => {
      const baseIdx = Number(t.dataset.shot);
      if (e.key === "ArrowRight") {
        e.preventDefault();
        selectShot(baseIdx + 1, true);
      } else if (e.key === "ArrowLeft") {
        e.preventDefault();
        selectShot(baseIdx - 1, true);
      } else if (e.key === "Home") {
        e.preventDefault();
        selectShot(0, true);
      } else if (e.key === "End") {
        e.preventDefault();
        selectShot(SHOTS.length - 1, true);
      }
    });
  });

  if (openBtn && modal && closeBtn && lbImg && lbTitle) {
    const openModal = () => {
      modalGen += 1;
      const s = SHOTS[currentIdx];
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
        openBtn.focus();
      };
      if (isReducedMotion()) finish();
      else setTimeout(finish, 195);
    };

    openBtn.addEventListener("click", openModal);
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

  const applyFilter = () => {
    const q = (search?.value || "").trim().toLowerCase();
    let visible = 0;
    for (const row of rows) {
      const catOk = activeCat === "all" || row.dataset.cat === activeCat;
      const textOk = !q || row.textContent.toLowerCase().includes(q);
      const show = catOk && textOk;
      row.classList.toggle("hidden", !show);
      if (show) visible++;
    }
    if (empty) empty.classList.toggle("hidden", visible > 0);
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
      applyFilter();
    });
  });

  if (search) search.addEventListener("input", applyFilter);
  if (resetBtn) {
    resetBtn.addEventListener("click", () => {
      activeCat = "all";
      if (search) search.value = "";
      chips.forEach((x) => {
        const on = x.dataset.cmpFilter === "all";
        x.classList.toggle("active", on);
        x.setAttribute("aria-pressed", String(on));
      });
      applyFilter();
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

  const setOs = (os, focusTab = false) => {
    const data = INSTALL_COMMANDS[os];
    if (!data) return;
    currentOs = os;
    cmdEl.textContent = data.cmd;
    if (noteEl) noteEl.innerHTML = data.note;
    if (statusEl) statusEl.textContent = "";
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
    t.addEventListener("click", () => setOs(t.dataset.os));
    t.addEventListener("keydown", (e) => {
      if (e.key === "ArrowRight") {
        e.preventDefault();
        setOs(tabs[(idx + 1) % tabs.length].dataset.os, true);
      } else if (e.key === "ArrowLeft") {
        e.preventDefault();
        setOs(tabs[(idx - 1 + tabs.length) % tabs.length].dataset.os, true);
      } else if (e.key === "Home") {
        e.preventDefault();
        setOs(tabs[0].dataset.os, true);
      } else if (e.key === "End") {
        e.preventDefault();
        setOs(tabs[tabs.length - 1].dataset.os, true);
      }
    });
  });

  setOs("windows");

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
      if (statusEl) statusEl.textContent = "Copied command";
    } catch {
      if (statusEl) statusEl.textContent = "Copy blocked; select command manually";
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

function initScrubStatement() {
  const el = document.getElementById("scrub-statement");
  const band = el?.closest(".scrub-band");
  if (!el || !band) return;

  const words = [];
  const collect = (node, isEm) => {
    if (node.nodeType === 3) {
      node.textContent.split(/(\s+)/).forEach((part) => {
        if (!part) return;
        if (/^\s+$/.test(part)) {
          words.push({ space: true, text: part });
        } else {
          words.push({ space: false, text: part, isEm });
        }
      });
    } else if (node.nodeType === 1) {
      const nextEm = isEm || node.classList.contains("scrub-em");
      Array.from(node.childNodes).forEach((child) => collect(child, nextEm));
    }
  };
  collect(el, false);
  el.textContent = "";
  const wordEls = [];
  words.forEach((w) => {
    if (w.space) {
      el.appendChild(document.createTextNode(" "));
      return;
    }
    const sp = document.createElement("span");
    sp.className = w.isEm ? "scrub-word scrub-em" : "scrub-word";
    if (isReducedMotion()) sp.classList.add("is-lit");
    sp.textContent = w.text;
    el.appendChild(sp);
    wordEls.push(sp);
  });

  if (isReducedMotion() || !wordEls.length) return;
  const update = () => {
    const r = band.getBoundingClientRect();
    const start = window.innerHeight * 0.88;
    const end = window.innerHeight * 0.28;
    const progress = Math.max(0, Math.min(1, (start - r.top) / Math.max(1, start - end)));
    const litCount = Math.round(progress * wordEls.length);
    wordEls.forEach((w, i) => w.classList.toggle("is-lit", i < litCount));
  };
  window.addEventListener("scroll", update, { passive: true });
  window.addEventListener("resize", update, { passive: true });
  update();
}

function initMarquees() {
  if (isReducedMotion()) return;
  const stroke = document.getElementById("stroke-marquee");
  const tracks = Array.from(document.querySelectorAll(".vel-marquee")).map((wrap) => ({
    wrap,
    track: wrap.querySelector(".vel-track"),
    dir: Number(wrap.dataset.dir || 1),
    x: wrap.dataset.dir === "-1" ? -50 : 0,
    hoverFactor: 1,
    targetHover: 1,
  })).filter((item) => item.track);

  tracks.forEach((item) => {
    item.wrap.addEventListener("pointerenter", () => { item.targetHover = 0.08; });
    item.wrap.addEventListener("pointerleave", () => { item.targetHover = 1; });
  });

  let lastY = window.scrollY;
  let velSmoothed = 0;
  let strokeX = 0;
  let lastT = performance.now();

  const tick = (now) => {
    const dt = Math.min(48, Math.max(4, now - lastT));
    lastT = now;
    const y = window.scrollY;
    const dy = y - lastY;
    lastY = y;
    velSmoothed += (Math.max(-2.6, Math.min(2.6, dy * 0.045)) - velSmoothed) * 0.14;

    if (stroke) {
      const targetStrokeX = -((y * 0.12) % 360);
      strokeX += (targetStrokeX - strokeX) * 0.12;
      stroke.style.transform = `translate3d(${strokeX.toFixed(1)}px, 0, 0)`;
    }

    tracks.forEach((item) => {
      item.hoverFactor += (item.targetHover - item.hoverFactor) * 0.12;
      const baseSpeed = 0.0028 * dt * item.dir;
      const scrollBoost = velSmoothed * 0.09 * item.dir;
      item.x -= (baseSpeed + scrollBoost) * item.hoverFactor;
      if (item.x <= -50) item.x += 50;
      if (item.x >= 0) item.x -= 50;
      item.track.style.transform = `translate3d(${item.x.toFixed(3)}%, 0, 0)`;
    });

    requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
}

function initSpecAccordion() {
  const container = document.getElementById("spec-accordion");
  const preview = document.getElementById("spec-float-preview");
  const previewImg = document.getElementById("spec-float-img");
  if (!container) return;

  const items = Array.from(container.querySelectorAll(".spec-acc-item"));
  const openItem = (target) => {
    items.forEach((it) => {
      const on = it === target;
      it.classList.toggle("is-open", on);
      const btn = it.querySelector(".spec-acc-btn");
      if (btn) btn.setAttribute("aria-expanded", String(on));
    });
  };

  items.forEach((it) => {
    const btn = it.querySelector(".spec-acc-btn");
    if (btn) {
      btn.addEventListener("click", () => openItem(it));
    }
  });

  if (!preview || !previewImg || isReducedMotion()) return;
  if (!window.matchMedia("(hover: hover) and (pointer: fine)").matches) return;

  let tx = 0;
  let ty = 0;
  let x = 0;
  let y = 0;
  let shown = false;
  let rafId = 0;

  const step = () => {
    x += (tx - x) * 0.18;
    y += (ty - y) * 0.18;
    preview.style.transform = `translate3d(${(x + 28).toFixed(1)}px, ${(y - 74).toFixed(1)}px, 0) scale(${shown ? 1 : 0.84})`;
    if (shown || Math.abs(tx - x) > 0.5 || Math.abs(ty - y) > 0.5) {
      rafId = requestAnimationFrame(step);
    } else {
      rafId = 0;
    }
  };

  items.forEach((it) => {
    it.addEventListener("pointerenter", (e) => {
      const src = it.dataset.preview;
      if (src && previewImg.getAttribute("src") !== src) {
        previewImg.setAttribute("src", src);
      }
      tx = e.clientX;
      ty = e.clientY;
      if (!shown) {
        x = tx;
        y = ty;
      }
      shown = true;
      preview.classList.add("is-visible");
      if (!rafId) rafId = requestAnimationFrame(step);
    });
    it.addEventListener("pointermove", (e) => {
      tx = e.clientX;
      ty = e.clientY;
    });
  });

  container.addEventListener("pointerleave", () => {
    shown = false;
    preview.classList.remove("is-visible");
  });
}

function initFloatingVelaDock() {
  const dock = document.getElementById("floating-vela-dock");
  const btn = document.getElementById("floating-vela-btn");
  const menu = document.getElementById("floating-vela-menu");
  const glyph = document.getElementById("floating-vela-glyph");
  if (!dock || !btn || !menu) return;

  const setOpen = (open, restoreFocus = false) => {
    dock.classList.toggle("is-open", open);
    btn.setAttribute("aria-expanded", String(open));
    if (!open && restoreFocus) btn.focus();
  };

  btn.addEventListener("click", (e) => {
    e.stopPropagation();
    setOpen(!dock.classList.contains("is-open"));
  });

  menu.querySelectorAll("a").forEach((a) => {
    a.addEventListener("click", () => setOpen(false));
  });

  document.addEventListener("click", (e) => {
    if (dock.classList.contains("is-open") && !dock.contains(e.target)) {
      setOpen(false);
    }
  });

  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && dock.classList.contains("is-open")) {
      setOpen(false, true);
    }
  });

  let lastY = window.scrollY;
  let rotY = 0;
  let spinVel = 0;

  const onScroll = () => {
    const y = window.scrollY;
    dock.classList.toggle("is-visible", y > 260);
    spinVel += Math.max(-18, Math.min(18, (y - lastY) * 0.12));
    lastY = y;
  };
  window.addEventListener("scroll", onScroll, { passive: true });
  onScroll();

  if (!glyph || isReducedMotion()) return;
  const spinLoop = () => {
    if (Math.abs(spinVel) > 0.08) {
      rotY += spinVel;
      spinVel *= 0.9;
      glyph.style.transform = `rotateY(${rotY.toFixed(1)}deg)`;
    } else if (Math.abs(rotY % 360) > 0.5) {
      const rem = rotY % 360;
      const target = Math.abs(rem) > 180 ? rotY + (360 * Math.sign(rem) - rem) : rotY - rem;
      rotY += (target - rotY) * 0.12;
      glyph.style.transform = `rotateY(${rotY.toFixed(1)}deg)`;
    }
    requestAnimationFrame(spinLoop);
  };
  requestAnimationFrame(spinLoop);
}

function initCustomCursor() {
  const ring = document.getElementById("vela-cursor");
  const dot = document.getElementById("vela-cursor-dot");
  const label = document.getElementById("vela-cursor-label");
  if (!ring || !dot || !label || isReducedMotion()) return;
  if (!window.matchMedia("(hover: hover) and (pointer: fine)").matches) return;

  let tx = -100;
  let ty = -100;
  let x = -100;
  let y = -100;
  let vis = false;

  const updateTarget = (el) => {
    if (!el || !el.closest) {
      ring.classList.remove("is-link", "is-label");
      return;
    }
    const labeled = el.closest("[data-cursor]");
    if (labeled && labeled.dataset.cursor) {
      label.textContent = labeled.dataset.cursor;
      ring.classList.add("is-label");
      ring.classList.remove("is-link");
      return;
    }
    ring.classList.remove("is-label");
    ring.classList.toggle("is-link", Boolean(el.closest("a, button, input, [role='tab']")));
  };

  window.addEventListener("pointermove", (e) => {
    tx = e.clientX;
    ty = e.clientY;
    dot.style.transform = `translate3d(${tx}px, ${ty}px, 0) translate(-50%, -50%)`;
    if (!vis) {
      x = tx;
      y = ty;
      vis = true;
      ring.classList.add("is-visible");
      dot.classList.add("is-visible");
    }
    updateTarget(e.target);
  }, { passive: true });

  window.addEventListener("pointerdown", () => ring.classList.add("is-pressed"), { passive: true });
  window.addEventListener("pointerup", () => ring.classList.remove("is-pressed"), { passive: true });
  document.addEventListener("mouseleave", () => {
    vis = false;
    ring.classList.remove("is-visible");
    dot.classList.remove("is-visible");
  });

  const loop = () => {
    if (vis) {
      x += (tx - x) * 0.2;
      y += (ty - y) * 0.2;
      ring.style.transform = `translate3d(${x.toFixed(1)}px, ${y.toFixed(1)}px, 0) translate(-50%, -50%)`;
    }
    requestAnimationFrame(loop);
  };
  requestAnimationFrame(loop);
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
initScrubStatement();
initMarquees();
initSpecAccordion();
initFloatingVelaDock();
initCustomCursor();

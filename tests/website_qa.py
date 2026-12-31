"""Playwright QA & R-35 click-through verification for Vela Browser website (docs/)."""
import functools
import http.server
import os
import re
import socketserver
import sys
import tempfile
import threading
import urllib.error
import urllib.request
from pathlib import Path
from playwright.sync_api import sync_playwright

DOCS_DIR = Path(__file__).resolve().parent.parent / "docs"
SHOT_DIR = Path(os.environ.get("VELA_SHOT_DIR", str(Path(tempfile.gettempdir()) / "vela_website_verify")))


class QuietHandler(http.server.SimpleHTTPRequestHandler):
    def log_message(self, format, *args):
        pass


AUDIT_JS = r"""() => {
  function parseColor(str) {
    const m = (str || '').match(/rgba?\((\d+),\s*(\d+),\s*(\d+)(?:,\s*([\d.]+))?\)/);
    if (!m) return null;
    return [+m[1], +m[2], +m[3], m[4] === undefined ? 1 : +m[4]];
  }
  function blend(fg, bg) {
    const a = fg[3];
    return [fg[0]*a + bg[0]*(1-a), fg[1]*a + bg[1]*(1-a), fg[2]*a + bg[2]*(1-a), 1];
  }
  function relLum([r, g, b]) {
    const f = c => { c /= 255; return c <= 0.03928 ? c/12.92 : Math.pow((c+0.055)/1.055, 2.4); };
    return 0.2126*f(r) + 0.7152*f(g) + 0.0722*f(b);
  }
  function contrast(c1, c2) {
    const l1 = relLum(c1), l2 = relLum(c2);
    return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
  }
  function rootAmbientColor() {
    const htmlBg = parseColor(getComputedStyle(document.documentElement).backgroundColor);
    if (htmlBg && htmlBg[3] > 0.9) return htmlBg;
    const bodyBg = parseColor(getComputedStyle(document.body).backgroundColor);
    if (bodyBg && bodyBg[3] > 0.9) return bodyBg;
    return [18, 18, 21, 1];
  }
  function effectiveBg(el) {
    const stack = [];
    let cur = el;
    while (cur && cur.nodeType === 1) {
      const c = parseColor(getComputedStyle(cur).backgroundColor);
      if (c && c[3] > 0) stack.push(c);
      cur = cur.parentElement;
    }
    let bg = rootAmbientColor();
    for (let i = stack.length - 1; i >= 0; i--) bg = blend(stack[i], bg);
    return bg;
  }
  function effectiveBgWithPseudo(el) {
    const after = getComputedStyle(el, '::after');
    const ac = parseColor(after.backgroundColor);
    if (ac && ac[3] > 0 && after.content && after.content !== 'none' && after.display !== 'none') {
      return blend(ac, effectiveBg(el));
    }
    const before = getComputedStyle(el, '::before');
    const bc = parseColor(before.backgroundColor);
    if (bc && bc[3] > 0 && before.content && before.content !== 'none' && before.display !== 'none') {
      return blend(bc, effectiveBg(el));
    }
    return effectiveBg(el);
  }
  const fails = [];
  const nontextFails = [];
  const clipped = [];
  const unlabeled = [];
  const deadLinks = [];
  const blurViolations = [];
  let svgMissing = 0;

  const theme = document.documentElement.getAttribute('data-theme') || '';
  const material = document.documentElement.getAttribute('data-material') || '';
  const isGlass = theme.startsWith('glass-');

  function checkBorderContrast(el, label, minRatio = 3.0) {
    if (!el) return;
    const cs = getComputedStyle(el);
    const bw = parseFloat(cs.borderTopWidth || '0');
    const bc = parseColor(cs.borderTopColor);
    if (!bw || !bc || bc[3] === 0) {
      nontextFails.push({label, reason: 'missing border'});
      return;
    }
    const parentBg = effectiveBg(el.parentElement || document.body);
    const effBorder = blend(bc, parentBg);
    const ratio = contrast(effBorder, parentBg);
    if (ratio < minRatio) {
      nontextFails.push({label, ratio: +ratio.toFixed(2), minRatio, border: cs.borderTopColor});
    }
  }
  function checkPseudoEdgeContrast(el, pseudo, label, minRatio = 3.0) {
    if (!el) return;
    const ps = getComputedStyle(el, pseudo);
    const pc = parseColor(ps.backgroundColor);
    if (!pc || pc[3] === 0 || ps.display === 'none' || !ps.content || ps.content === 'none') {
      nontextFails.push({label, reason: 'missing ' + pseudo});
      return;
    }
    const parentBg = effectiveBg(el.parentElement || document.body);
    const effEdge = blend(pc, parentBg);
    const ratio = contrast(effEdge, parentBg);
    if (ratio < minRatio) {
      nontextFails.push({label, ratio: +ratio.toFixed(2), minRatio, color: ps.backgroundColor});
    }
  }

  checkBorderContrast(document.getElementById('compare-search'), 'compare-search border');
  checkBorderContrast(document.querySelector('.hero-frame'), 'hero-frame border');
  checkBorderContrast(document.querySelector('.code-block-wrap'), 'code-block-wrap border');
  checkBorderContrast(document.querySelector('.header-actions .theme-btn:not([aria-pressed="true"])'), 'theme-btn border');
  checkBorderContrast(document.querySelector('.surface-bar .material-btn:not([aria-pressed="true"])'), 'material-btn border');

  checkPseudoEdgeContrast(document.querySelector('.hero-poster .slant-btn-orange'), '::before', 'hero Build From Source rim');
  checkPseudoEdgeContrast(document.querySelector('.slant-chip:not(.active)'), '::before', 'slant-chip idle rim');
  checkPseudoEdgeContrast(document.querySelector('.workbench-bar .slant-btn-quiet'), '::before', 'slant-btn-quiet rim');

  // Check hero focus-ring contrast against poster-bg blended over ambient
  const poster = document.querySelector('.hero-poster');
  if (poster) {
    const pBg = effectiveBg(poster);
    const tmp = document.createElement('span');
    tmp.style.color = 'var(--focus-ring)';
    tmp.style.position = 'absolute';
    poster.appendChild(tmp);
    const fr = parseColor(getComputedStyle(tmp).color);
    tmp.remove();
    if (pBg && fr) {
      const frRatio = contrast(blend(fr, pBg), pBg);
      if (frRatio < 3.0) {
        nontextFails.push({label: 'hero focus-ring vs poster-bg', ratio: +frRatio.toFixed(2), minRatio: 3.0});
      }
    }
    const streak = poster.querySelector('.poster-streak');
    const lead = poster.querySelector('.hero-lead');
    if (streak && lead && pBg && getComputedStyle(streak).display !== 'none') {
      const sCol = parseColor(getComputedStyle(streak).backgroundColor);
      const lCol = parseColor(getComputedStyle(lead).color);
      if (sCol && lCol) {
        const sEff = blend(sCol, pBg);
        const sRatio = contrast(blend(lCol, sEff), sEff);
        if (sRatio < 4.5) {
          nontextFails.push({label: 'hero-lead vs poster-streak', ratio: +sRatio.toFixed(2), minRatio: 4.5});
        }
      }
    }
  }

  // Strict blur dose cap check across ALL elements
  const allowedBlur = new Set(['site-header', 'mobile-drawer', 'lightbox-modal']);
  for (const el of document.querySelectorAll('*')) {
    const cs = getComputedStyle(el);
    const bf = cs.backdropFilter || cs.webkitBackdropFilter || 'none';
    if (bf && bf !== 'none') {
      const isAllowed = Array.from(allowedBlur).some(c => el.classList.contains(c));
      if (!isGlass || material === 'solid' || !isAllowed) {
        blurViolations.push({cls: String(el.className || el.tagName), bf, theme, material});
      }
    }
    const r = el.getBoundingClientRect();
    if (r.width === 0 || r.height === 0) continue;
    if (cs.visibility === 'hidden' || cs.display === 'none' || +cs.opacity < 0.05) continue;
    if (el.matches('button, a, input, [tabindex]') && cs.clipPath && cs.clipPath !== 'none') {
      clipped.push(el.className || el.tagName);
    }
    if (el.tagName === 'svg' && el.getAttribute('aria-hidden') !== 'true' && !el.getAttribute('aria-label')) {
      svgMissing++;
    }
    if (el.matches('input, select, textarea')) {
      const lbl = el.id ? document.querySelector('label[for="'+el.id+'"]') : null;
      const hasVisibleLbl = lbl && !lbl.classList.contains('sr-only') && getComputedStyle(lbl).display !== 'none' && lbl.getBoundingClientRect().width > 1;
      if (!hasVisibleLbl && !el.closest('label')) {
        unlabeled.push(el.id || el.tagName);
      }
    }
    if (el.tagName === 'A') {
      const href = el.getAttribute('href') || '';
      if (href.startsWith('#') && href.length > 1 && !document.getElementById(href.slice(1))) {
        deadLinks.push(href);
      }
    }
    const ownText = Array.from(el.childNodes).filter(n => n.nodeType === 3 && n.textContent.trim()).map(n => n.textContent.trim()).join(' ');
    if (ownText) {
      const fg = parseColor(cs.color);
      if (fg) {
        let bg = effectiveBgWithPseudo(el);
        if (el.parentElement && bg[0] === effectiveBg(el)[0] && el.closest('.slant-chip, .slant-btn-bone, .slant-btn-orange, .slant-btn-quiet')) {
          bg = effectiveBgWithPseudo(el.closest('.slant-chip, .slant-btn-bone, .slant-btn-orange, .slant-btn-quiet'));
        }
        const effFg = blend([fg[0], fg[1], fg[2], fg[3] * parseFloat(cs.opacity || 1)], bg);
        const ratio = contrast(effFg, bg);
        const size = parseFloat(cs.fontSize);
        const bold = parseInt(cs.fontWeight, 10) >= 700;
        const req = (size >= 24 || (size >= 18.66 && bold)) ? 3.0 : 4.5;
        if (ratio < req && !el.classList.contains('sr-only') && !el.classList.contains('skip-link')) {
          fails.push({cls: String(el.className || el.tagName), text: ownText.slice(0, 24), ratio: +ratio.toFixed(2), req, fg: cs.color, bg: bg.map(Math.round)});
        }
      }
    }
  }
  return {fails, nontextFails, clipped, unlabeled, deadLinks, blurViolations, svgMissing};
}"""


def check_external_links():
    urls = set()
    for rel in ("index.html", "js/site.js"):
        txt = (DOCS_DIR / rel).read_text(encoding="utf-8")
        for m in re.findall(r'https://[^\s"\'<>)]+', txt):
            urls.add(m.rstrip(".,;"))
    results = []
    for u in sorted(urls):
        req = urllib.request.Request(u, method="HEAD", headers={"User-Agent": "Mozilla/5.0 vela-website-qa"})
        try:
            with urllib.request.urlopen(req, timeout=12) as r:
                assert r.status == 200, f"HTTP {r.status} for {u}"
                results.append(f"{r.status}:{u}")
        except urllib.error.HTTPError as e:
            if e.code in (403, 405):
                req2 = urllib.request.Request(u, method="GET", headers={"User-Agent": "Mozilla/5.0 vela-website-qa"})
                with urllib.request.urlopen(req2, timeout=12) as r2:
                    assert r2.status == 200, f"HTTP {r2.status} for {u}"
                    results.append(f"{r2.status}:{u}")
            else:
                raise AssertionError(f"External link failed: HTTP {e.code} {u}")
    return results


def check_header_single_row(page, width):
    page.set_viewport_size({"width": width, "height": 820})
    page.wait_for_timeout(80)
    info = page.evaluate("""() => {
      const hdr = document.querySelector('.header-inner');
      const items = Array.from(hdr.querySelectorAll('.brand-link, .nav-link, .theme-btn')).filter(el => {
        const r = el.getBoundingClientRect();
        return r.width > 0 && r.height > 0;
      });
      const tops = items.map(el => Math.round(el.getBoundingClientRect().top + el.getBoundingClientRect().height / 2));
      const minT = Math.min(...tops), maxT = Math.max(...tops);
      const ov = document.documentElement.scrollWidth > document.documentElement.clientWidth;
      const hdrOv = hdr.scrollWidth > hdr.clientWidth + 1;
      const wrapped = items.filter(el => el.getBoundingClientRect().height > 46).map(el => el.innerText.trim());
      return {midSpread: maxT - minT, ov, hdrOv, wrapped, hdrH: Math.round(hdr.getBoundingClientRect().height), count: items.length};
    }""")
    assert not info["ov"], f"Horizontal page overflow at {width}px: {info}"
    assert not info["hdrOv"], f"Header overflow at {width}px: {info}"
    assert info["midSpread"] <= 4, f"Header items misaligned/wrapped at {width}px: {info}"
    assert not info["wrapped"], f"Wrapped header items at {width}px: {info}"
    return info


def main():
    SHOT_DIR.mkdir(parents=True, exist_ok=True)
    handler = functools.partial(QuietHandler, directory=str(DOCS_DIR))
    httpd = socketserver.TCPServer(("127.0.0.1", 0), handler)
    port = httpd.server_address[1]
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    url = f"http://127.0.0.1:{port}/index.html"

    errors = []
    failed_reqs = []
    checks = []

    with sync_playwright() as p:
        browser = p.chromium.launch()
        ctx = browser.new_context(viewport={"width": 1280, "height": 820})
        page = ctx.new_page()
        page.on("console", lambda m: errors.append(f"console.{m.type}: {m.text}") if m.type == "error" else None)
        page.on("pageerror", lambda e: errors.append(f"pageerror: {e}"))
        page.on("requestfailed", lambda r: failed_reqs.append(f"{r.url}: {r.failure}"))
        page.on("response", lambda r: failed_reqs.append(f"HTTP {r.status}: {r.url}") if r.status >= 400 else None)

        page.goto(url, wait_until="networkidle")
        page.wait_for_timeout(180)

        # 1. Default theme/material, HTML semantics, hero image, zero em/en dashes, zero native selects
        meta = page.evaluate("""() => {
          const imgs = Array.from(document.querySelectorAll('img')).map(i => ({
            src: i.getAttribute('src'),
            w: i.getAttribute('width'),
            h: i.getAttribute('height'),
            alt: i.getAttribute('alt'),
            loading: i.getAttribute('loading'),
            fp: i.getAttribute('fetchpriority'),
            natW: i.naturalWidth,
          }));
          const vp = document.querySelector('meta[name="viewport"]')?.getAttribute('content') || '';
          return {
            lang: document.documentElement.lang,
            theme: document.documentElement.getAttribute('data-theme'),
            material: document.documentElement.getAttribute('data-material'),
            motionReady: document.documentElement.getAttribute('data-motion-ready'),
            title: document.title,
            h1Count: document.querySelectorAll('h1').length,
            landmarks: ['header','nav','main','footer'].every(t => document.querySelector(t)),
            nativeSelects: document.querySelectorAll('select').length,
            vp,
            imgs,
            hasEmDash: document.body.innerText.includes('\\u2014'),
            hasEnDash: document.body.innerText.includes('\\u2013'),
            hasV030: document.body.innerText.includes('v0.3.6'),
          };
        }""")
        assert meta["lang"] == "en" and meta["title"] and meta["h1Count"] == 1 and meta["landmarks"], meta
        assert meta["theme"] == "dust-slant" and meta["material"] == "mica", meta
        assert meta["motionReady"] == "true", meta
        assert meta["nativeSelects"] == 0, f"Unexpected native <select>: {meta['nativeSelects']}"
        assert meta["hasV030"], "Missing v0.3.6 copy"
        assert "user-scalable=no" not in meta["vp"] and "maximum-scale=1" not in meta["vp"], meta["vp"]
        assert not meta["hasEmDash"] and not meta["hasEnDash"], "Em or en dash detected in rendered body text!"
        scroll_pad = page.evaluate("() => ({pad: parseFloat(getComputedStyle(document.documentElement).scrollPaddingTop || '0'), hdr: document.querySelector('.site-header').getBoundingClientRect().height})")
        assert scroll_pad["pad"] >= scroll_pad["hdr"], f"scroll-padding-top obscured by sticky header: {scroll_pad}"
        hero = meta["imgs"][0]
        assert hero["fp"] == "high" and hero["loading"] != "lazy" and hero["natW"] > 0, hero
        for im in meta["imgs"]:
            if "lightbox" in (im["src"] or ""):
                continue
            assert im["w"] and im["h"] and im["alt"], f"Image missing dims/alt: {im}"
        assert page.evaluate("() => getComputedStyle(document.querySelector('.surface-bar')).display") == "none", "Expected .surface-bar hidden on default dust-slant"
        checks.append(f"semantics & defaults: dust-slant/mica, surface-bar hidden on dust-slant, motionReady=true, v0.3.6, 0 native select, 0 em/en dashes, scrollPaddingTop={scroll_pad['pad']}px >= hdr {scroll_pad['hdr']:.0f}px")

        # Verify macOS tab includes honest Gatekeeper install guidance
        page.click("#os-tab-macos")
        page.wait_for_timeout(40)
        mac_note = page.inner_text("#install-note")
        assert "ad-hoc signed" in mac_note and "Open Anyway" in mac_note and "xattr" in mac_note, f"Missing macOS Gatekeeper steps: {mac_note}"
        page.click("#os-tab-windows")
        page.wait_for_timeout(40)
        checks.append("macOS Gatekeeper safe install steps verified")

        # 2. Single-row header verification at 1280px and 960px
        h1280 = check_header_single_row(page, 1280)
        h960 = check_header_single_row(page, 960)
        page.set_viewport_size({"width": 1280, "height": 820})
        page.wait_for_timeout(120)
        checks.append(f"header single-row: 1280px (h={h1280['hdrH']}px, spread={h1280['midSpread']}px, items={h1280['count']}), 960px (h={h960['hdrH']}px, spread={h960['midSpread']}px, items={h960['count']}) OK")

        # 3. Capture default Glass Dark Mica desktop screenshot
        page.screenshot(path=str(SHOT_DIR / "desktop_glass_dark_mica_1280.png"))

        # 4. ALL 8 glass combinations + strict blur dose cap + AA text & 1.4.11 non-text audit
        page.evaluate("() => window.scrollTo({top: 0, behavior: 'instant'})")
        page.wait_for_timeout(80)
        combos = [
            (th, mat)
            for th in ("glass-dark", "glass-light")
            for mat in ("mica", "mica-alt", "acrylic", "solid")
        ]
        for th, mat in combos:
            page.click(f'.header-actions [data-theme-pick="{th}"]')
            page.click(f'.surface-bar [data-material-pick="{mat}"]')
            page.wait_for_timeout(420)
            assert page.get_attribute("html", "data-theme") == th
            assert page.get_attribute("html", "data-material") == mat
            assert page.get_attribute(f'.header-actions [data-theme-pick="{th}"]', "aria-pressed") == "true"
            assert page.get_attribute(f'.surface-bar [data-material-pick="{mat}"]', "aria-pressed") == "true"
            streak_disp = page.evaluate("() => getComputedStyle(document.querySelector('.poster-streak')).display")
            assert streak_disp == "none", f"Expected poster streaks hidden in {th}/{mat}, got {streak_disp}"
            hdr_bf = page.evaluate("() => getComputedStyle(document.querySelector('.site-header')).backdropFilter || getComputedStyle(document.querySelector('.site-header')).webkitBackdropFilter || 'none'")
            if mat == "solid":
                assert hdr_bf == "none", f"Expected blur cleared in {th}/solid, got {hdr_bf}"
            else:
                assert "blur(" in hdr_bf, f"Expected blur on .site-header in {th}/{mat}, got {hdr_bf}"
            aud = page.evaluate(AUDIT_JS)
            assert not aud["fails"], f"Contrast fail in {th}/{mat}: {aud['fails'][:6]}"
            assert not aud["nontextFails"], f"Non-text contrast fail in {th}/{mat}: {aud['nontextFails']}"
            assert not aud["blurViolations"], f"Blur dose cap violation in {th}/{mat}: {aud['blurViolations'][:6]}"
            assert not aud["clipped"], f"Clipped focus ring in {th}/{mat}: {aud['clipped']}"
            assert not aud["unlabeled"], f"Unlabeled input in {th}/{mat}: {aud['unlabeled']}"
            assert not aud["deadLinks"], f"Dead anchor in {th}/{mat}: {aud['deadLinks']}"
            assert aud["svgMissing"] == 0, f"SVG missing aria-hidden in {th}/{mat}: {aud['svgMissing']}"
            if th == "glass-light" and mat == "mica":
                page.screenshot(path=str(SHOT_DIR / "desktop_glass_light_mica_1280.png"))
        checks.append("8 glass modes (dark/light x mica/mica-alt/acrylic/solid): 0 text/non-text/blur-cap/focus/label/dead-link errors, streaks hidden OK")

        # 5. localStorage persistence check across reload
        page.click('.header-actions [data-theme-pick="glass-light"]')
        page.click('.surface-bar [data-material-pick="acrylic"]')
        page.reload(wait_until="networkidle")
        assert page.get_attribute("html", "data-theme") == "glass-light"
        assert page.get_attribute("html", "data-material") == "acrylic"
        checks.append("localStorage persistence: glass-light + acrylic persisted across reload OK")

        # 6. ALL 3 preserved legacy themes + AA audit + Dust Slant streaks visible + zero-shake slanted chips across all 5 themes
        for th in ("dust-slant", "night-sky", "warm-paper"):
            page.click(f'.header-actions [data-theme-pick="{th}"]')
            page.wait_for_timeout(420)
            assert page.get_attribute("html", "data-theme") == th
            assert page.get_attribute(f'.header-actions [data-theme-pick="{th}"]', "aria-pressed") == "true"
            if th == "dust-slant":
                streak_disp = page.evaluate("() => getComputedStyle(document.querySelector('.poster-streak')).display")
                assert streak_disp != "none", "Expected Dust Slant poster streaks visible"
                page.screenshot(path=str(SHOT_DIR / "desktop_dust_slant_1280.png"))
            aud = page.evaluate(AUDIT_JS)
            assert not aud["fails"], f"Contrast fail in {th}: {aud['fails'][:6]}"
            assert not aud["nontextFails"], f"Non-text contrast fail in {th}: {aud['nontextFails']}"
            assert not aud["blurViolations"], f"Blur violation in {th}: {aud['blurViolations'][:6]}"
            assert not aud["clipped"], f"Clipped focus ring in {th}: {aud['clipped']}"
        def measure_chips():
            return page.evaluate("""() => {
              return [...document.querySelectorAll('.slant-chip')].map((el, i) => {
                const r = el.getBoundingClientRect();
                const pr = (el.parentElement || document.body).getBoundingClientRect();
                const ps = getComputedStyle(el, '::before');
                const cs = getComputedStyle(el);
                return { i, text: el.innerText.trim(), x: r.x, relY: r.y - pr.y, w: r.width, h: r.height, clip: ps.clipPath || ps.webkitClipPath || '', bg: ps.backgroundColor, fg: cs.color, active: el.classList.contains('active') || el.getAttribute('aria-pressed') === 'true' || el.getAttribute('aria-selected') === 'true' };
              });
            }""")
        page.click('.header-actions [data-theme-pick="dust-slant"]')
        page.wait_for_timeout(560)
        base_chips = measure_chips()
        assert base_chips and all(c["clip"].startswith("polygon(") for c in base_chips), f"Expected polygon() clip-path on all .slant-chip: {[c['clip'] for c in base_chips[:3]]}"
        for th in ("glass-dark", "glass-light", "night-sky", "warm-paper", "dust-slant"):
            page.click(f'.header-actions [data-theme-pick="{th}"]')
            page.wait_for_timeout(560)
            cur_chips = measure_chips()
            assert len(cur_chips) == len(base_chips)
            for b, c in zip(base_chips, cur_chips):
                d = max(abs(c["x"] - b["x"]), abs(c["relY"] - b["relY"]), abs(c["w"] - b["w"]), abs(c["h"] - b["h"]))
                assert d <= 0.5, f".slant-chip '{c['text']}' drifted {d:.2f}px under {th}: {b} vs {c}"
                assert c["clip"].startswith("polygon("), f".slant-chip '{c['text']}' lost polygon() under {th}: {c['clip']}"
                if th in ("glass-dark", "glass-light") and c["active"]:
                    assert c["bg"] == "rgb(255, 75, 10)", f"Active .slant-chip '{c['text']}' bg under {th}: {c['bg']}"
                    assert c["fg"] == "rgb(10, 10, 10)", f"Active .slant-chip '{c['text']}' fg under {th}: {c['fg']}"
        page.click('.header-actions [data-theme-pick="glass-dark"]')
        page.click('.surface-bar [data-material-pick="mica"]')
        checks.append("3 legacy themes + zero-shake slanted .slant-chip across all 5 themes (<=0.5px drift, polygon() kept, #ff4b0a/#0a0a0a on glass) OK")

        # 7. RAM Timing Board interactive click-through (3 states) + italic digit overhang padding
        assert page.locator("[data-ram-state]").count() == 3, "Expected 3 RAM state buttons"
        odo_pad = page.evaluate("() => parseFloat(getComputedStyle(document.querySelector('.odo-digit')).paddingRight || '0')")
        assert odo_pad > 0, f"Expected .odo-digit paddingRight > 0 to avoid italic clipping, got {odo_pad}"
        for key, expected in [
            ("startup", "201.2"),
            ("five-tabs", "344.9"),
            ("post-trim", "274.4"),
        ]:
            page.click(f'[data-ram-state="{key}"]')
            assert expected in page.inner_text("#ram-total-val"), f"RAM state {key} mismatch"
            assert page.get_attribute(f'[data-ram-state="{key}"]', "aria-pressed") == "true"
        page.click('[data-ram-state="startup"]')
        checks.append(f"ram board: 3 states (201.2/344.9/274.4), .odo-digit paddingRight={odo_pad:.2f}px OK")

        # 8. Screenshot workbench click-through (4 single-row paired tabs) + keyboard ArrowRight + dual lightbox open/close/focus restore
        assert page.locator("[data-shot]").count() == 4, "Expected 4 grouped gallery tabs"
        assert "Dust Slant" in page.inner_text("#shot-tab-0"), "Expected Dust Slant first in gallery tabs"
        for gw in (1280, 960):
            page.set_viewport_size({"width": gw, "height": 820})
            page.wait_for_timeout(40)
            spread = page.evaluate("""() => {
              const tops = Array.from(document.querySelectorAll('[data-shot]')).map(el => Math.round(el.getBoundingClientRect().top + el.getBoundingClientRect().height / 2));
              return Math.max(...tops) - Math.min(...tops);
            }""")
            assert spread <= 4, f"Gallery tabs wrapped at {gw}px (spread={spread}px)"
        page.set_viewport_size({"width": 1280, "height": 820})
        for i in range(4):
            page.click(f'[data-shot="{i}"]')
            page.wait_for_timeout(60)
            assert page.get_attribute(f'[data-shot="{i}"]', "aria-selected") == "true"
            assert page.get_attribute(f'[data-shot="{i}"]', "aria-controls") == "gallery-panel"
            assert page.get_attribute("#gallery-panel", "aria-labelledby") == f"shot-tab-{i}"
            for img_id in ("wb-img", "wb-img-2"):
                nat_w = page.evaluate(f"() => {{ const i = document.getElementById('{img_id}'); return i.complete ? i.naturalWidth : -1; }}")
                if nat_w == -1:
                    page.wait_for_timeout(200)
                    nat_w = page.evaluate(f"() => document.getElementById('{img_id}').naturalWidth")
                assert nat_w > 0, f"Gallery image {img_id} failed to load on tab {i}"
        page.focus('[data-shot="0"]')
        page.keyboard.press("ArrowRight")
        assert page.get_attribute('[data-shot="1"]', "aria-selected") == "true"
        page.click("#lightbox-open-btn")
        assert page.evaluate("() => document.getElementById('lightbox-modal').open") is True
        page.click("#lightbox-close-btn")
        page.wait_for_timeout(260)
        assert page.evaluate("() => document.getElementById('lightbox-modal').open") is False
        assert page.evaluate("() => document.activeElement?.id === 'lightbox-open-btn'") is True
        page.click("#lightbox-open-btn-2")
        assert page.evaluate("() => document.getElementById('lightbox-modal').open") is True
        page.keyboard.press("Escape")
        page.wait_for_timeout(260)
        assert page.evaluate("() => document.getElementById('lightbox-modal').open") is False
        assert page.evaluate("() => document.activeElement?.id === 'lightbox-open-btn-2'") is True
        page.click('[data-shot="0"]')
        checks.append("gallery & lightbox: 4 single-row paired tabs (Dust Slant first), 8/8 images loaded, dual lightbox & focus restore OK")

        # 9. Comparison table filter chips + search empty state + Reset
        assert page.locator("#compare-tbody tr:not(.hidden)").count() == 7
        for cat, exp_cnt in [("engine", 3), ("workflow", 2), ("privacy", 2), ("all", 7)]:
            page.click(f'[data-cmp-filter="{cat}"]')
            assert page.locator("#compare-tbody tr:not(.hidden)").count() == exp_cnt, f"Filter {cat} count mismatch"
        page.fill("#compare-search", "split")
        split_cnt = page.locator("#compare-tbody tr:not(.hidden)").count()
        assert 0 < split_cnt < 7, f"Expected non-empty subset for 'split', got {split_cnt}"
        page.fill("#compare-search", "zzzzz_no_match")
        assert page.locator("#compare-empty:not(.hidden)").count() == 1
        assert page.locator("#compare-table.hidden").count() == 1
        page.click("#compare-reset-btn")
        assert page.locator("#compare-tbody tr:not(.hidden)").count() == 7
        assert page.locator("#compare-empty.hidden").count() == 1
        checks.append(f"comparison filter: all/engine(3)/workflow(2)/privacy(2), 'split' match({split_cnt}), empty state, Reset restores 7 rows OK")

        # 10. Install OS tabs (click + keyboard nav) + Copy button feedback + capture lower desktop
        page.click('[data-os="macos"]')
        assert "build_macos.sh" in page.inner_text("#install-cmd")
        assert page.get_attribute("#install-panel", "aria-labelledby") == "os-tab-macos"
        page.click('[data-os="linux"]')
        assert "build_linux.sh" in page.inner_text("#install-cmd")
        assert page.get_attribute("#install-panel", "aria-labelledby") == "os-tab-linux"
        page.click('[data-os="windows"]')
        assert "build_windows.ps1" in page.inner_text("#install-cmd")
        page.focus("#os-tab-windows")
        page.keyboard.press("ArrowRight")
        assert page.get_attribute("#os-tab-macos", "aria-selected") == "true"
        page.keyboard.press("End")
        assert page.get_attribute("#os-tab-linux", "aria-selected") == "true"
        page.keyboard.press("Home")
        assert page.get_attribute("#os-tab-windows", "aria-selected") == "true"
        page.click("#copy-cmd-btn")
        page.wait_for_timeout(80)
        copy_txt = page.inner_text("#copy-status").strip()
        assert copy_txt in ("Copied command", "Copy blocked; select command manually"), f"Unexpected copy status: {copy_txt!r}"
        page.click('nav a[href="#compare"]')
        page.wait_for_timeout(350)
        page.screenshot(path=str(SHOT_DIR / "desktop_compare_install_1280.png"))
        checks.append(f"install tabs & copy: windows/macos/linux + ArrowRight/End/Home + copy ({copy_txt!r}) OK")

        # 11. Check every loaded image across the entire page succeeded
        broken = page.evaluate("""() => Array.from(document.querySelectorAll('img')).filter(i => i.complete && i.naturalWidth === 0).map(i => i.src)""")
        assert not broken, f"Broken images: {broken}"

        # 12. Mobile 402x874 and 375x812 + 200% zoom + mobile menu + 5 themes + 4 materials + >=44px tap targets
        for mw, mh in ((402, 874), (375, 812)):
            page.set_viewport_size({"width": mw, "height": mh})
            page.evaluate("() => window.scrollTo({top: 0, behavior: 'instant'})")
            page.wait_for_timeout(120)
            ov = page.evaluate("document.documentElement.scrollWidth > document.documentElement.clientWidth")
            assert not ov, f"Horizontal overflow at {mw}x{mh}"
            if mw == 402:
                page.screenshot(path=str(SHOT_DIR / "mobile_402.png"))
                page.click("#mobile-nav-toggle")
                assert page.get_attribute("#mobile-nav-toggle", "aria-expanded") == "true"
                for mth in ("glass-light", "dust-slant", "night-sky", "warm-paper", "glass-dark"):
                    page.click(f'#mobile-drawer [data-theme-pick="{mth}"]')
                    assert page.get_attribute("html", "data-theme") == mth
                    assert page.get_attribute(f'#mobile-drawer [data-theme-pick="{mth}"]', "aria-pressed") == "true"
                for mmat in ("mica-alt", "acrylic", "solid", "mica"):
                    page.click(f'#mobile-drawer [data-material-pick="{mmat}"]')
                    assert page.get_attribute("html", "data-material") == mmat
                    assert page.get_attribute(f'#mobile-drawer [data-material-pick="{mmat}"]', "aria-pressed") == "true"
                page.keyboard.press("Escape")
                assert page.get_attribute("#mobile-nav-toggle", "aria-expanded") == "false"
                assert page.evaluate("() => document.activeElement?.id === 'mobile-nav-toggle'") is True
                small_hits = page.evaluate("""() => Array.from(document.querySelectorAll('button, a.slant-btn-bone, a.slant-btn-orange, a.slant-btn-quiet')).filter(el => {
                  const r = el.getBoundingClientRect();
                  const cs = getComputedStyle(el);
                  return r.width > 0 && r.height > 0 && cs.visibility !== 'hidden' && cs.display !== 'none' && r.height < 43;
                }).map(el => ({t: el.innerText.trim().slice(0,18), h: Math.round(el.getBoundingClientRect().height)}))""")
                assert not small_hits, f"Sub-44px mobile controls: {small_hits}"
            page.evaluate("document.documentElement.style.fontSize = '200%'")
            page.wait_for_timeout(80)
            ov200 = page.evaluate("document.documentElement.scrollWidth > document.documentElement.clientWidth")
            page.evaluate("document.documentElement.style.fontSize = ''")
            assert not ov200, f"Horizontal overflow at {mw}x{mh} with 200% font scale"
        checks.append("mobile & zoom: 402x874 & 375x812 zero overflow (100% + 200% font scale), 5 mobile themes, 4 mobile materials, menu Escape/focus restore, >=44px tap targets OK")

        # 13. Old vibe preserved + every-click animate-in verification + zero raw hex
        page.emulate_media(reduced_motion="no-preference")
        page.set_viewport_size({"width": 1280, "height": 820})
        page.evaluate("() => window.scrollTo({top: 0, behavior: 'instant'})")
        assert page.locator("#dual-core .spec-list .spec-row").count() == 5, "Expected restored 5-row .spec-list in #dual-core"
        assert page.locator(".scrub-band").count() == 0, "Extra .scrub-band should be removed"
        assert page.locator(".vel-marquee-band").count() == 0, "Extra .vel-marquee-band should be removed"
        assert page.locator(".floating-vela-dock").count() == 0, "Extra .floating-vela-dock should be removed"
        assert page.locator(".vela-cursor").count() == 0, "Extra .vela-cursor should be removed"

        # Click ripple spawns on real click and cleans up cleanly
        page.click('[data-shot="2"]')
        assert page.locator(".click-ripple").count() >= 1, "Expected .click-ripple on click"
        assert "anim-slide-next" in (page.get_attribute("#wb-img", "class") or ""), "Expected gallery directional anim-slide-next"
        page.wait_for_timeout(460)
        assert page.locator(".click-ripple").count() == 0, "Expected .click-ripple cleaned up after animation"

        page.click('[data-cmp-filter="workflow"]')
        assert page.locator("#compare-tbody tr.anim-row-in").count() == 2, "Expected staggered anim-row-in on filtered comparison rows"
        page.click('[data-cmp-filter="all"]')

        page.click('[data-os="macos"]')
        assert "anim-swap-in" in (page.get_attribute("#install-cmd", "class") or ""), "Expected anim-swap-in on OS tab click"
        page.click('[data-os="windows"]')

        page.click('[data-ram-state="five-tabs"]')
        assert "anim-swap-in" in (page.get_attribute("#ram-state-desc", "class") or ""), "Expected anim-swap-in on RAM tab click"
        page.click('[data-ram-state="startup"]')

        site_css_txt = (DOCS_DIR / "styles" / "site.css").read_text(encoding="utf-8")
        site_js_txt = (DOCS_DIR / "js" / "site.js").read_text(encoding="utf-8")
        hex_re = re.compile(r"#[0-9a-fA-F]{3,8}\b")
        assert not hex_re.findall(site_css_txt), f"Raw hex in site.css: {hex_re.findall(site_css_txt)}"
        assert not hex_re.findall(site_js_txt), f"Raw hex in site.js: {hex_re.findall(site_js_txt)}"
        page.evaluate("() => window.scrollTo({top: 0, behavior: 'instant'})")
        checks.append("old vibe + click animate-in: 5 spec-rows, ripple cleanup, gallery slide, table cascade, OS/RAM swap, 0 raw hex OK")

        # 14. Reduced motion media query check
        page.emulate_media(reduced_motion="reduce")
        rm = page.evaluate("() => ({scroll: getComputedStyle(document.documentElement).scrollBehavior, dur: getComputedStyle(document.querySelector('.slant-chip')).transitionDuration})")
        rm_dur = float(rm["dur"].rstrip("s")) if rm["dur"].endswith("s") else 999.0
        assert rm["scroll"] == "auto" and rm_dur <= 0.001, f"prefers-reduced-motion not applied: {rm}"
        checks.append(f"prefers-reduced-motion: scroll={rm['scroll']}, transitionDuration={rm['dur']} OK")

        browser.close()

    ext = check_external_links()
    checks.append(f"external links: {len(ext)}/{len(ext)} HTTP 200 OK")

    httpd.shutdown()
    print(f"WEBSITE QA PASSED: {len(checks)}/{len(checks)}")
    for c in checks:
        print("  [PASS]", c)
    if errors or failed_reqs:
        print("ERRORS:", errors, "FAILED_REQS:", failed_reqs)
        sys.exit(1)
    print("Console/page errors: 0 | Failed requests: 0")


if __name__ == "__main__":
    main()

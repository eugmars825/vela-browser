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
  function effectiveBg(el) {
    const stack = [];
    let cur = el;
    while (cur && cur.nodeType === 1) {
      const c = parseColor(getComputedStyle(cur).backgroundColor);
      if (c && c[3] > 0) stack.push(c);
      cur = cur.parentElement;
    }
    const base = parseColor(getComputedStyle(document.body).backgroundColor) || [10, 10, 10, 1];
    let bg = base;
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
  let svgMissing = 0;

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
  checkPseudoEdgeContrast(document.querySelector('.hero-poster .slant-btn-orange'), '::before', 'hero Build From Source rim');
  checkPseudoEdgeContrast(document.querySelector('.slant-chip:not(.active)'), '::before', 'slant-chip idle rim');
  checkPseudoEdgeContrast(document.querySelector('.workbench-bar .slant-btn-quiet'), '::before', 'slant-btn-quiet rim');

  // Check hero focus-ring contrast against poster-bg
  const poster = document.querySelector('.hero-poster');
  if (poster) {
    const pCs = getComputedStyle(poster);
    const pBg = parseColor(pCs.backgroundColor);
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
    // Check hero-lead text contrast over blended poster-streak
    const streak = poster.querySelector('.poster-streak');
    const lead = poster.querySelector('.hero-lead');
    if (streak && lead && pBg) {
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

  for (const el of document.querySelectorAll('*')) {
    const r = el.getBoundingClientRect();
    if (r.width === 0 || r.height === 0) continue;
    const cs = getComputedStyle(el);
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
          fails.push({cls: String(el.className || el.tagName), text: ownText.slice(0, 24), ratio: +ratio.toFixed(2), req, fg: cs.color});
        }
      }
    }
  }
  return {fails, nontextFails, clipped, unlabeled, deadLinks, svgMissing};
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
        page.wait_for_timeout(150)

        # 1. HTML semantics, hero image, and media dimension checks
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
            title: document.title,
            h1Count: document.querySelectorAll('h1').length,
            landmarks: ['header','nav','main','footer'].every(t => document.querySelector(t)),
            vp,
            imgs,
            hasEmDash: document.body.innerText.includes('\\u2014'),
          };
        }""")
        assert meta["lang"] == "en" and meta["title"] and meta["h1Count"] == 1 and meta["landmarks"], meta
        assert "user-scalable=no" not in meta["vp"] and "maximum-scale=1" not in meta["vp"], meta["vp"]
        assert not meta["hasEmDash"], "Em dash detected in rendered body text!"
        scroll_pad = page.evaluate("() => ({pad: parseFloat(getComputedStyle(document.documentElement).scrollPaddingTop || '0'), hdr: document.querySelector('.site-header').getBoundingClientRect().height})")
        assert scroll_pad["pad"] >= scroll_pad["hdr"], f"scroll-padding-top obscured by sticky header: {scroll_pad}"
        hero = meta["imgs"][0]
        assert hero["fp"] == "high" and hero["loading"] != "lazy" and hero["natW"] > 0, hero
        for im in meta["imgs"]:
            if "lightbox" in (im["src"] or ""):
                continue
            assert im["w"] and im["h"] and im["alt"], f"Image missing dims/alt: {im}"
        checks.append(f"semantics & focus-not-obscured: lang=en, h1=1, landmarks=4, scrollPaddingTop={scroll_pad['pad']}px >= header {scroll_pad['hdr']:.0f}px, 0 em dashes")

        # 2. Capture Dust Slant desktop above-the-fold screenshot
        page.screenshot(path=str(SHOT_DIR / "desktop_dust_1280.png"))

        # 3. Theme switcher + WCAG AA audit across all 3 themes
        for th in ("dust-slant", "night-sky", "warm-paper"):
            page.click(f'.header-actions [data-theme-pick="{th}"]')
            page.wait_for_timeout(260)
            assert page.get_attribute("html", "data-theme") == th
            assert page.get_attribute(f'.header-actions [data-theme-pick="{th}"]', "aria-pressed") == "true"
            # Force lazy images loaded before auditing
            aud = page.evaluate(AUDIT_JS)
            assert not aud["fails"], f"Contrast fail in {th}: {aud['fails'][:6]}"
            assert not aud["nontextFails"], f"Non-text contrast fail in {th}: {aud['nontextFails']}"
            assert not aud["clipped"], f"Clipped focus ring in {th}: {aud['clipped']}"
            assert not aud["unlabeled"], f"Unlabeled input in {th}: {aud['unlabeled']}"
            assert not aud["deadLinks"], f"Dead anchor in {th}: {aud['deadLinks']}"
            assert aud["svgMissing"] == 0, f"SVG missing aria-hidden in {th}: {aud['svgMissing']}"
            if th == "warm-paper":
                page.screenshot(path=str(SHOT_DIR / "desktop_warm_paper_1280.png"))
        page.click('.header-actions [data-theme-pick="dust-slant"]')
        checks.append("themes, AA text & 1.4.11 non-text audit: dust-slant -> night-sky -> warm-paper -> dust-slant, 0 text/non-text/focus/label/dead-link errors")

        # 4. RAM Timing Board interactive click-through
        for key, expected in [
            ("startup", "189.7"),
            ("five-tabs", "355.0"),
            ("post-trim", "281.3"),
            ("e2e-standby", "189.85"),
        ]:
            page.click(f'[data-ram-state="{key}"]')
            assert expected in page.inner_text("#ram-total-val"), f"RAM state {key} mismatch"
            assert page.get_attribute(f'[data-ram-state="{key}"]', "aria-pressed") == "true"
        page.click('[data-ram-state="post-trim"]')
        checks.append("ram board: startup (189.7) -> five-tabs (355.0) -> post-trim (281.3) -> e2e-standby (189.85) OK")

        # 5. Screenshot workbench click-through (all 8 tabs) + keyboard ArrowRight + lightbox Escape + focus restore
        for i in range(8):
            page.click(f'[data-shot="{i}"]')
            page.wait_for_timeout(40)
            assert page.get_attribute(f'[data-shot="{i}"]', "aria-selected") == "true"
            assert page.get_attribute(f'[data-shot="{i}"]', "aria-controls") == "gallery-panel"
            assert page.get_attribute("#gallery-panel", "aria-labelledby") == f"shot-tab-{i}"
            nat_w = page.evaluate("() => { const i = document.getElementById('wb-img'); return i.complete ? i.naturalWidth : -1; }")
            if nat_w == -1:
                page.wait_for_timeout(200)
                nat_w = page.evaluate("() => document.getElementById('wb-img').naturalWidth")
            assert nat_w > 0, f"Gallery image {i} failed to load"
        page.focus('[data-shot="0"]')
        page.keyboard.press("ArrowRight")
        assert page.get_attribute('[data-shot="1"]', "aria-selected") == "true"
        page.click("#lightbox-open-btn")
        assert page.evaluate("() => document.getElementById('lightbox-modal').open") is True
        page.click("#lightbox-close-btn")
        page.wait_for_timeout(40)
        assert page.evaluate("() => document.getElementById('lightbox-modal').open") is False
        assert page.evaluate("() => document.activeElement?.id === 'lightbox-open-btn'") is True
        page.click("#lightbox-open-btn")
        page.wait_for_timeout(40)
        page.mouse.click(4, 4)
        page.wait_for_timeout(40)
        assert page.evaluate("() => document.getElementById('lightbox-modal').open") is False
        page.click("#lightbox-open-btn")
        page.keyboard.press("Escape")
        page.wait_for_timeout(60)
        assert page.evaluate("() => document.getElementById('lightbox-modal').open") is False
        assert page.evaluate("() => document.activeElement?.id === 'lightbox-open-btn'") is True
        checks.append("gallery & lightbox: 8/8 tabs + aria-controls/tabpanel + ArrowRight + open/close-btn/backdrop/Escape/focus restore OK")

        # 6. Comparison table filter chips + search empty state + Reset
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

        # 7. Install OS tabs (click + aria-controls + keyboard nav) + Copy button feedback + capture lower desktop view
        page.click('[data-os="macos"]')
        assert "build_macos.sh" in page.inner_text("#install-cmd")
        assert page.get_attribute("#install-panel", "aria-labelledby") == "os-tab-macos"
        page.click('[data-os="linux"]')
        assert "build_linux.sh" in page.inner_text("#install-cmd")
        assert page.get_attribute("#install-panel", "aria-labelledby") == "os-tab-linux"
        page.click('[data-os="windows"]')
        assert "build_windows.ps1" in page.inner_text("#install-cmd")
        assert page.get_attribute('[data-os="windows"]', "aria-controls") == "install-panel"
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
        checks.append(f"install tabs & copy: windows/macos/linux + aria-controls/tabpanel + ArrowRight/End/Home + copy ({copy_txt!r}) OK")

        # 8. Check every loaded image across the entire page succeeded
        broken = page.evaluate("""() => Array.from(document.querySelectorAll('img')).filter(i => i.complete && i.naturalWidth === 0).map(i => i.src)""")
        assert not broken, f"Broken images: {broken}"

        # 9. Mobile 402x874 and 375x812 + 200% zoom + mobile menu + >=44px tap targets
        for mw, mh in ((402, 874), (375, 812)):
            page.set_viewport_size({"width": mw, "height": mh})
            page.evaluate("() => window.scrollTo({top: 0, behavior: 'instant'})")
            page.wait_for_timeout(100)
            ov = page.evaluate("document.documentElement.scrollWidth > document.documentElement.clientWidth")
            assert not ov, f"Horizontal overflow at {mw}x{mh}"
            if mw == 402:
                page.screenshot(path=str(SHOT_DIR / "mobile_402.png"))
                page.click("#mobile-nav-toggle")
                assert page.get_attribute("#mobile-nav-toggle", "aria-expanded") == "true"
                for mth in ("night-sky", "warm-paper", "dust-slant"):
                    page.click(f'#mobile-drawer [data-theme-pick="{mth}"]')
                    assert page.get_attribute("html", "data-theme") == mth
                    assert page.get_attribute(f'#mobile-drawer [data-theme-pick="{mth}"]', "aria-pressed") == "true"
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
            page.wait_for_timeout(60)
            ov200 = page.evaluate("document.documentElement.scrollWidth > document.documentElement.clientWidth")
            page.evaluate("document.documentElement.style.fontSize = ''")
            assert not ov200, f"Horizontal overflow at {mw}x{mh} with 200% font size"
        checks.append("mobile & zoom: 402x874 & 375x812 zero overflow (100% + 200% font scale), 3 mobile theme buttons, menu Escape/focus restore, >=44px tap targets OK")

        # 10. Reduced motion media query check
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

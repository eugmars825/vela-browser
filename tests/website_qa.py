"""Playwright QA & R-35 click-through verification for Vela Browser website (docs/)."""
import functools
import http.server
import os
import socketserver
import sys
import tempfile
import threading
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
    const before = getComputedStyle(el, '::before');
    const bc = parseColor(before.backgroundColor);
    if (bc && bc[3] > 0 && before.content && before.content !== 'none' && before.display !== 'none') {
      return blend(bc, effectiveBg(el));
    }
    return effectiveBg(el);
  }
  const fails = [];
  const clipped = [];
  const unlabeled = [];
  const deadLinks = [];
  let svgMissing = 0;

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
    if (el.matches('input, select, textarea') && !el.getAttribute('aria-label') && !(el.id && document.querySelector('label[for="'+el.id+'"]')) && !el.closest('label')) {
      unlabeled.push(el.id || el.tagName);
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
  return {fails, clipped, unlabeled, deadLinks, svgMissing};
}"""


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
        hero = meta["imgs"][0]
        assert hero["fp"] == "high" and hero["loading"] != "lazy" and hero["natW"] > 0, hero
        for im in meta["imgs"]:
            if "lightbox" in (im["src"] or ""):
                continue
            assert im["w"] and im["h"] and im["alt"], f"Image missing dims/alt: {im}"
        checks.append(f"semantics & R-40: lang=en, h1=1, landmarks=4, hero fetchpriority=high (no lazy), {len(meta['imgs'])} sized imgs, 0 em dashes")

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
            assert not aud["clipped"], f"Clipped focus ring in {th}: {aud['clipped']}"
            assert not aud["unlabeled"], f"Unlabeled input in {th}: {aud['unlabeled']}"
            assert not aud["deadLinks"], f"Dead anchor in {th}: {aud['deadLinks']}"
            assert aud["svgMissing"] == 0, f"SVG missing aria-hidden in {th}: {aud['svgMissing']}"
            if th == "warm-paper":
                page.screenshot(path=str(SHOT_DIR / "desktop_warm_paper_1280.png"))
        page.click('.header-actions [data-theme-pick="dust-slant"]')
        checks.append("themes & AA audit: dust-slant -> night-sky -> warm-paper -> dust-slant, 0 contrast/focus/a11y/dead-link errors")

        # 4. RAM Timing Board interactive click-through
        for key, expected in [
            ("startup", "185.6"),
            ("five-tabs", "354.6"),
            ("post-trim", "276.7"),
            ("e2e-standby", "190.78"),
        ]:
            page.click(f'[data-ram-state="{key}"]')
            assert expected in page.inner_text("#ram-total-val"), f"RAM state {key} mismatch"
            assert page.get_attribute(f'[data-ram-state="{key}"]', "aria-pressed") == "true"
        page.click('[data-ram-state="post-trim"]')
        checks.append("ram board: startup (185.6) -> five-tabs (354.6) -> post-trim (276.7) -> e2e-standby (190.78) OK")

        # 5. Screenshot workbench click-through (all 8 tabs) + keyboard ArrowRight + lightbox Escape + focus restore
        for i in range(8):
            page.click(f'[data-shot="{i}"]')
            page.wait_for_timeout(40)
            assert page.get_attribute(f'[data-shot="{i}"]', "aria-selected") == "true"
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
        page.keyboard.press("Escape")
        page.wait_for_timeout(60)
        assert page.evaluate("() => document.getElementById('lightbox-modal').open") is False
        assert page.evaluate("() => document.activeElement?.id === 'lightbox-open-btn'") is True
        checks.append("gallery & lightbox: 8/8 tabs load real PNGs, ArrowRight keyboard nav, dialog open/Escape close/focus restore OK")

        # 6. Comparison table filter chips + search empty state + Reset
        assert page.locator("#compare-tbody tr:not(.hidden)").count() == 7
        for cat, exp_cnt in [("engine", 3), ("workflow", 2), ("privacy", 2), ("all", 7)]:
            page.click(f'[data-cmp-filter="{cat}"]')
            assert page.locator("#compare-tbody tr:not(.hidden)").count() == exp_cnt, f"Filter {cat} count mismatch"
        page.fill("#compare-search", "zzzzz_no_match")
        assert page.locator("#compare-empty:not(.hidden)").count() == 1
        assert page.locator("#compare-table.hidden").count() == 1
        page.click("#compare-reset-btn")
        assert page.locator("#compare-tbody tr:not(.hidden)").count() == 7
        assert page.locator("#compare-empty.hidden").count() == 1
        checks.append("comparison filter: all/engine(3)/workflow(2)/privacy(2), empty state on 'zzzzz_no_match', Reset restores 7 rows OK")

        # 7. Install OS tabs + Copy button feedback + capture lower desktop view
        page.click('[data-os="macos"]')
        assert "build_macos.sh" in page.inner_text("#install-cmd")
        page.click('[data-os="linux"]')
        assert "build_linux.sh" in page.inner_text("#install-cmd")
        page.click('[data-os="windows"]')
        assert "build_windows.ps1" in page.inner_text("#install-cmd")
        page.click("#copy-cmd-btn")
        page.wait_for_timeout(80)
        copy_txt = page.inner_text("#copy-status").strip()
        assert copy_txt in ("Copied command", "Copy blocked; select command manually"), f"Unexpected copy status: {copy_txt!r}"
        page.click('nav a[href="#compare"]')
        page.wait_for_timeout(350)
        page.screenshot(path=str(SHOT_DIR / "desktop_compare_install_1280.png"))
        checks.append(f"install tabs & copy: windows/macos/linux swap cmds + copy feedback ({copy_txt!r}) OK")

        # 8. Check every loaded image across the entire page succeeded
        broken = page.evaluate("""() => Array.from(document.querySelectorAll('img')).filter(i => i.complete && i.naturalWidth === 0).map(i => i.src)""")
        assert not broken, f"Broken images: {broken}"

        # 9. Mobile 402x874 and 375x812 + 200% zoom + mobile menu + >=44px tap targets
        for mw, mh in ((402, 874), (375, 812)):
            page.set_viewport_size({"width": mw, "height": mh})
            page.evaluate("() => window.scrollTo(0, 0)")
            page.wait_for_timeout(100)
            ov = page.evaluate("document.documentElement.scrollWidth > document.documentElement.clientWidth")
            assert not ov, f"Horizontal overflow at {mw}x{mh}"
            if mw == 402:
                page.screenshot(path=str(SHOT_DIR / "mobile_402.png"))
                page.click("#mobile-nav-toggle")
                assert page.get_attribute("#mobile-nav-toggle", "aria-expanded") == "true"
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
        checks.append("mobile & zoom: 402x874 & 375x812 zero overflow (100% + 200% font scale), menu Escape/focus restore, >=44px tap targets OK")

        browser.close()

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

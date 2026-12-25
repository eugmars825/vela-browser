"""Capture crisp T-002 Dust Slant screenshots directly from real wwwroot pages."""
import functools
import http.server
import json
import socketserver
import threading
from pathlib import Path
from playwright.sync_api import sync_playwright

REPO_ROOT = Path(__file__).resolve().parent.parent
ROOT = REPO_ROOT / "crates" / "vela-app" / "wwwroot"
OUT = REPO_ROOT / "screenshots"
OUT.mkdir(parents=True, exist_ok=True)

STATE = {
    "spaces": [
        {"id": "space-personal", "name": "Personal", "icon": "spacePersonal", "accent_key": "indigo", "default_engine": "chrome", "sort_order": 0},
        {"id": "space-work", "name": "Work", "icon": "spaceWork", "accent_key": "teal", "default_engine": "chrome", "sort_order": 1},
        {"id": "space-dev", "name": "Dev", "icon": "spaceDev", "accent_key": "amber", "default_engine": "firefox", "sort_order": 2},
    ],
    "folders": [
        {"id": "fld-1", "space_id": "space-personal", "parent_folder_id": None, "name": "Design Day", "color_key": "butter", "is_collapsed": False, "sort_order": 0}
    ],
    "tabs": [
        {"id": "ess-1", "space_id": "space-personal", "folder_id": None, "group_kind": "essential", "title": "MDN Docs", "url": "https://developer.mozilla.org/", "engine": "chrome", "sleep_state": "active", "is_playing_audio": False, "is_pinned_audio": False, "scroll_y": 0, "last_active_ms": 1, "sort_order": 0},
        {"id": "ess-2", "space_id": "space-personal", "folder_id": None, "group_kind": "essential", "title": "GitHub", "url": "https://github.com/", "engine": "firefox", "sleep_state": "hibernated", "is_playing_audio": False, "is_pinned_audio": False, "scroll_y": 0, "last_active_ms": 1, "sort_order": 1},
        {"id": "t1", "space_id": "space-personal", "folder_id": "fld-1", "group_kind": "pinned", "title": "Rust Book", "url": "https://doc.rust-lang.org/book/", "engine": "chrome", "sleep_state": "active", "is_playing_audio": False, "is_pinned_audio": False, "scroll_y": 0, "last_active_ms": 2, "sort_order": 2},
        {"id": "t2", "space_id": "space-personal", "folder_id": None, "group_kind": "today", "title": "Gecko Spec", "url": "https://www.mozilla.org/", "engine": "firefox", "sleep_state": "hibernated", "is_playing_audio": False, "is_pinned_audio": False, "scroll_y": 0, "last_active_ms": 3, "sort_order": 3},
    ],
    "active_space_id": "space-personal",
    "active_tab_id": "t1",
    "split": {"active": False, "primary_tab_id": None, "secondary_tab_id": None, "split_ratio": 0.5},
    "settings": {
        "preset": "ultra-low",
        "soft_sleep_sec": 30,
        "deep_hibernate_sec": 120,
        "firefox_idle_teardown_sec": 45,
        "max_total_ram_mb": 550,
        "max_awake_tabs": 4,
        "protect_audio_tabs": True,
        "adblock_enabled": True,
        "dock_mode": "embed",
        "theme": "dust-slant",
        "default_engine": "chrome",
        "auto_archive_hours": 12,
    },
    "ram": {
        "host_ram_mb": 6.4,
        "chrome_ram_mb": 148.2,
        "firefox_ram_mb": 0.0,
        "total_ram_mb": 154.6,
        "chrome_process_count": 6,
        "firefox_process_count": 0,
        "awake_tabs": 1,
        "suspended_tabs": 0,
        "hibernated_tabs": 3,
        "firefox_running": False,
        "blocked_requests": 14,
        "timestamp_ms": 0,
    },
    "firefox_available": True,
    "firefox_path": "C:/Program Files/Mozilla Firefox/firefox.exe",
    "chrome_available": True,
    "can_undo_migration": True,
    "os_name": "Windows",
    "mod_key": "Ctrl",
    "adblock_allowlist": [],
    "search_engines": [],
    "archived_count": 3,
    "notes_open": True,
    "peek_open": False,
    "mini_open": False,
    "is_maximized": False,
    "sidebar_mini": False,
    "active_folder_color": "butter",
    "custom_themes": [
        {"id": "pine-ink", "name": "Pine Ink", "canvas": "#0f1714", "panel": "#17241f", "poster": "#4db38a", "primary": "#4db38a", "accent": "#e08c45", "text": "#eff5f1", "secondary": "#9eb2a7", "is_dark": True}
    ],
    "active_custom_theme": None,
}

NOTES = [
    {"id": "n-1", "space_id": "space-personal", "tab_id": "t1", "title": "Dual-Core Plan", "content": "- [x] Keep Firefox standby at 0 MB\n- [x] Ship Dust Slant main theme\n- [ ] Install favorite extensions\n- [ ] Import Arc Spaces & bookmarks", "updated_ms": 1700000000000}
]

EXTS = [
    {"id": "ext-1", "name": "Reader Boost", "version": "1.2.0", "browser_engine": "chrome", "source_browser": "User Installed", "enabled": True, "store_url": None, "install_path": "C:/Vela/extensions/chrome/ext-1", "kind": "chrome_unpacked"},
    {"id": "xpi-1", "name": "Privacy Helper", "version": "local", "browser_engine": "firefox", "source_browser": "User Installed", "enabled": True, "store_url": None, "install_path": "C:/Vela/profiles/firefox-core/extensions/privacy.xpi", "kind": "firefox_xpi"},
]

SCRIPTS = [
    {"id": "us-1", "name": "Wide Docs CSS", "match_pattern": "*.mozilla.org", "js_code": "// active on MDN", "css_code": "article { max-width: 960px; }", "enabled": True, "created_ms": 1700000000000}
]


class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass


def inject_mock(pg, theme_override=None):
    st = json.loads(json.dumps(STATE))
    if theme_override:
        st["settings"]["theme"] = theme_override
    pg.add_init_script(f"""
      const S = {json.dumps(st)};
      const N = {json.dumps(NOTES)};
      const E = {json.dumps(EXTS)};
      const U = {json.dumps(SCRIPTS)};
      window.__velaMockPost = function(m) {{
        if (m.action === 'init') setTimeout(() => window.__velaReceive({{ event: 'state', data: S }}), 10);
        if (m.action === 'get_notes') setTimeout(() => window.__velaReceive({{ event: 'notes_data', data: {{ items: N }} }}), 15);
        if (m.action === 'get_extensions') setTimeout(() => window.__velaReceive({{ event: 'extensions_data', data: {{ items: E }} }}), 15);
        if (m.action === 'get_user_scripts') setTimeout(() => window.__velaReceive({{ event: 'user_scripts_data', data: {{ items: U }} }}), 15);
        if (m.action === 'migration_detect') setTimeout(() => window.__velaReceive({{ event: 'migration_profiles', data: {{ profiles: [] }} }}), 15);
      }};
    """)


def main():
    srv = socketserver.TCPServer(("127.0.0.1", 0), functools.partial(Quiet, directory=str(ROOT)))
    port = srv.server_address[1]
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    base = f"http://127.0.0.1:{port}"

    with sync_playwright() as p:
        b = p.chromium.launch()

        # 1. Dust Slant Welcome Poster (desktop 1280x820)
        pg1 = b.new_page(viewport={"width": 1280, "height": 820})
        inject_mock(pg1, "dust-slant")
        pg1.goto(f"{base}/overlay.html")
        pg1.wait_for_selector("#w-launch")
        pg1.wait_for_timeout(300)
        pg1.screenshot(path=str(OUT / "01_dust_slant_welcome.png"))

        # 2. Dust Slant Mobile (402x874)
        pg2 = b.new_page(viewport={"width": 402, "height": 874})
        inject_mock(pg2, "dust-slant")
        pg2.goto(f"{base}/overlay.html")
        pg2.wait_for_selector("#w-launch")
        pg2.wait_for_timeout(300)
        pg2.screenshot(path=str(OUT / "02_dust_slant_mobile.png"))

        # 3. Themes Studio & Custom Theme Builder (1100x800)
        pg3 = b.new_page(viewport={"width": 1100, "height": 800})
        inject_mock(pg3, "dust-slant")
        pg3.goto(f"{base}/overlay.html")
        pg3.wait_for_selector('[data-ov-tab="themes"]')
        pg3.click('[data-ov-tab="themes"]')
        pg3.wait_for_selector("#ct-save")
        pg3.wait_for_timeout(250)
        pg3.screenshot(path=str(OUT / "03_themes_builder.png"))

        # 4. Extensions Manager (1100x800)
        pg4 = b.new_page(viewport={"width": 1100, "height": 800})
        inject_mock(pg4, "dust-slant")
        pg4.goto(f"{base}/overlay.html")
        pg4.wait_for_selector('[data-ov-tab="extensions"]')
        pg4.click('[data-ov-tab="extensions"]')
        pg4.wait_for_selector("#ext-chrome-btn")
        pg4.wait_for_timeout(250)
        pg4.screenshot(path=str(OUT / "04_extensions_manager.png"))

        # 5. Warm Paper theme: Sidebar + Encrypted Notes + Topbar composed with real iframes
        pg5 = b.new_page(viewport={"width": 1200, "height": 780})
        pg5.set_content(f"""<!doctype html>
        <html lang="en" data-theme="warm-paper">
        <head><meta charset="utf-8" /><style>
          html,body{{margin:0;padding:0;height:100%;overflow:hidden;font-family:system-ui,sans-serif;background:#eaeff5;}}
          .grid{{display:grid;grid-template-columns:256px 1fr 310px;grid-template-rows:42px 1fr;height:100vh;width:100vw;}}
          .sb{{grid-row:1/3;grid-column:1;border:0;width:100%;height:100%;}}
          .tb{{grid-row:1;grid-column:2/4;border:0;width:100%;height:100%;}}
          .vp{{grid-row:2;grid-column:2;background:#f7f4ee;padding:28px;color:#1a202c;display:flex;flex-direction:column;justify-content:center;gap:12px;border-radius:14px 0 0 0;border:1px solid rgba(26,32,44,0.08);}}
          .nt{{grid-row:2;grid-column:3;border:0;width:100%;height:100%;border-left:1px solid rgba(26,32,44,0.09);}}
          .badge{{display:inline-block;padding:4px 10px;border-radius:999px;background:rgba(45,74,212,0.12);color:#2d4ad4;font-size:12px;font-weight:700;width:fit-content;}}
          h2{{margin:0;font-size:28px;letter-spacing:-0.02em;}}
          p{{margin:0;color:#4a5568;max-width:440px;line-height:1.5;}}
        </style></head>
        <body><div class="grid">
          <iframe class="sb" src="{base}/sidebar.html"></iframe>
          <iframe class="tb" src="{base}/topbar.html"></iframe>
          <div class="vp">
            <span class="badge">Warm Paper Theme Active</span>
            <h2>Switchable Themes & Encrypted Notes</h2>
            <p>Dust Slant is the main default theme. Switch to Warm Paper or Night Sky anytime, or create a custom palette stored in SQLite. Side-by-side Notes encrypt at rest with AES-256-GCM.</p>
          </div>
          <iframe class="nt" src="{base}/notes.html"></iframe>
        </div></body></html>""")
        # Inject mock into iframes before reloading them cleanly
        st_wp = json.loads(json.dumps(STATE))
        st_wp["settings"]["theme"] = "warm-paper"
        for frame in pg5.frames:
            if frame == pg5.main_frame:
                continue
            frame.evaluate(f"""() => {{
              const S = {json.dumps(st_wp)};
              const N = {json.dumps(NOTES)};
              window.__velaMockPost = function(m) {{
                if (m.action === 'init') setTimeout(() => window.__velaReceive({{ event: 'state', data: S }}), 10);
                if (m.action === 'get_notes') setTimeout(() => window.__velaReceive({{ event: 'notes_data', data: {{ items: N }} }}), 10);
              }};
              window.__velaReceive && window.__velaReceive({{ event: 'state', data: S }});
              if (location.pathname.endsWith('notes.html')) {{
                window.__velaReceive && window.__velaReceive({{ event: 'notes_data', data: {{ items: N }} }});
              }}
            }}""")
        pg5.wait_for_timeout(400)
        pg5.screenshot(path=str(OUT / "05_warm_paper_notes.png"))

        # 6. Always-pinned Full Sidebar vs 64px Mini Sidebar rail (Dust Slant)
        pg6 = b.new_page(viewport={"width": 440, "height": 820})
        pg6.set_content(f"""<!doctype html>
        <html lang="en" data-theme="dust-slant">
        <head><meta charset="utf-8" /><style>
          html,body{{margin:0;padding:0;height:100%;overflow:hidden;background:#0a0a0a;display:flex;gap:24px;padding:18px;box-sizing:border-box;font-family:system-ui,sans-serif;}}
          .col{{display:flex;flex-direction:column;gap:8px;height:100%;}}
          .lbl{{color:#f6f1e7;font-size:11px;font-weight:700;text-transform:uppercase;letter-spacing:0.06em;opacity:0.75;}}
          iframe{{border:1px solid rgba(246,241,231,0.14);border-radius:14px;background:#0a0a0a;flex:1;}}
        </style></head>
        <body>
          <div class="col" style="width:256px;"><div class="lbl">Full Pinned Sidebar</div><iframe id="f-full" src="{base}/sidebar.html" style="width:256px;"></iframe></div>
          <div class="col" style="width:64px;"><div class="lbl">Mini Rail</div><iframe id="f-mini" src="{base}/sidebar.html" style="width:64px;"></iframe></div>
        </body></html>""")
        pg6.wait_for_timeout(150)
        st_full = json.loads(json.dumps(STATE))
        st_full["sidebar_mini"] = False
        st_mini = json.loads(json.dumps(STATE))
        st_mini["sidebar_mini"] = True
        for frame in pg6.frames:
            if frame == pg6.main_frame:
                continue
            fe = frame.frame_element()
            fid = fe.get_attribute("id")
            st_obj = st_mini if fid == "f-mini" else st_full
            frame.evaluate(f"""() => {{
              const S = {json.dumps(st_obj)};
              window.__velaReceive && window.__velaReceive({{ event: 'state', data: S }});
            }}""")
        pg6.wait_for_timeout(300)
        pg6.screenshot(path=str(OUT / "06_pinned_and_mini_sidebar.png"))

        # 7. Settings View with Browser Core selector
        pg7 = b.new_page(viewport={"width": 1100, "height": 780})
        inject_mock(pg7, "dust-slant")
        pg7.goto(f"{base}/overlay.html")
        pg7.wait_for_selector('[data-ov-tab="settings"]')
        pg7.click('[data-ov-tab="settings"]')
        pg7.wait_for_selector("#set-core-chrome")
        pg7.wait_for_timeout(250)
        pg7.screenshot(path=str(OUT / "07_settings_core_selector.png"))

        # 8. Full realistic Dust Slant browser chrome with direct URL bars (Topbar + Sidebar)
        pg8 = b.new_page(viewport={"width": 1280, "height": 780})
        pg8.set_content(f"""<!doctype html>
        <html lang="en" data-theme="dust-slant">
        <head><meta charset="utf-8" /><style>
          html,body{{margin:0;padding:0;height:100%;overflow:hidden;background:#0a0a0a;font-family:system-ui,sans-serif;}}
          .grid{{display:grid;grid-template-columns:256px 1fr;grid-template-rows:38px 1fr;height:100vh;width:100vw;}}
          .sb{{grid-row:1/3;grid-column:1;border:0;width:100%;height:100%;}}
          .tb{{grid-row:1;grid-column:2;border:0;width:100%;height:100%;}}
          .vp{{grid-row:2;grid-column:2;margin:6px;border-radius:10px;background:#171614;border:1px solid rgba(246,241,231,0.12);padding:42px;color:#f6f1e7;display:flex;flex-direction:column;justify-content:center;gap:12px;}}
          .pill{{display:inline-block;width:fit-content;padding:4px 12px;background:#ff4b0a;color:#0a0a0a;font-size:11px;font-weight:800;text-transform:uppercase;clip-path:polygon(6px 0,100% 0,calc(100% - 6px) 100%,0 100%);}}
          h1{{margin:0;font-size:38px;font-style:italic;text-transform:uppercase;letter-spacing:0.01em;}}
          p{{margin:0;color:rgba(246,241,231,0.72);max-width:520px;line-height:1.5;font-size:14px;}}
        </style></head>
        <body><div class="grid">
          <iframe class="sb" src="{base}/sidebar.html"></iframe>
          <iframe class="tb" src="{base}/topbar.html"></iframe>
          <div class="vp">
            <span class="pill">Ready to Browse</span>
            <h1>Direct URL Bar &amp; Clean Dock</h1>
            <p>Type any URL or search term directly in the top address bar (Ctrl+L / Alt+D) or sidebar bar and press Enter. Back, Forward, Reload, new tab (Ctrl+T), close tab (Ctrl+W), reopen (Ctrl+Shift+T), and target=_blank links all work like a normal browser.</p>
          </div>
        </div></body></html>""")
        pg8.wait_for_timeout(180)
        for frame in pg8.frames:
            if frame == pg8.main_frame:
                continue
            frame.evaluate(f"""() => {{
              const S = {json.dumps(STATE)};
              window.__velaReceive && window.__velaReceive({{ event: 'state', data: S }});
            }}""")
        pg8.wait_for_timeout(300)
        pg8.screenshot(path=str(OUT / "08_browser_chrome_urlbar.png"))

        # 9. 200% zoom DPR crop of bottom .sb-dock at 256px width (zero white scrollbar proof)
        ctx9 = b.new_context(viewport={"width": 256, "height": 820}, device_scale_factor=2)
        pg9 = ctx9.new_page()
        inject_mock(pg9, "dust-slant")
        pg9.goto(f"{base}/sidebar.html")
        pg9.wait_for_selector(".sb-dock")
        pg9.wait_for_timeout(200)
        box = pg9.locator(".sb-dock").bounding_box()
        pg9.screenshot(
            path=str(OUT / "09_dock_200pct_zoom.png"),
            clip={"x": 0, "y": max(0, box["y"] - 24), "width": 256, "height": box["height"] + 24},
        )
        ctx9.close()
        b.close()

    srv.shutdown()
    for name in [
        "01_dust_slant_welcome.png",
        "02_dust_slant_mobile.png",
        "03_themes_builder.png",
        "04_extensions_manager.png",
        "05_warm_paper_notes.png",
        "06_pinned_and_mini_sidebar.png",
        "07_settings_core_selector.png",
        "08_browser_chrome_urlbar.png",
        "09_dock_200pct_zoom.png",
    ]:
        p = OUT / name
        print(f"Saved {name}: {p.stat().st_size:,} bytes")


if __name__ == "__main__":
    main()

"""Capture crisp Playwright screenshots of Migration Wizard, RAM Governor, and Command Bar."""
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
    "folders": [],
    "tabs": [
        {"id": "ess-1", "space_id": "space-personal", "folder_id": None, "group_kind": "essential", "title": "MDN Docs", "url": "https://developer.mozilla.org/", "engine": "chrome", "sleep_state": "active", "is_playing_audio": False, "is_pinned_audio": False, "scroll_y": 0, "last_active_ms": 1, "sort_order": 0},
        {"id": "ess-2", "space_id": "space-personal", "folder_id": None, "group_kind": "essential", "title": "GitHub", "url": "https://github.com/", "engine": "firefox", "sleep_state": "hibernated", "is_playing_audio": False, "is_pinned_audio": False, "scroll_y": 0, "last_active_ms": 1, "sort_order": 1},
        {"id": "t1", "space_id": "space-personal", "folder_id": None, "group_kind": "today", "title": "Chrome Core - Docs Preview", "url": "http://127.0.0.1/chrome", "engine": "chrome", "sleep_state": "active", "is_playing_audio": False, "is_pinned_audio": False, "scroll_y": 0, "last_active_ms": 2, "sort_order": 2},
        {"id": "t2", "space_id": "space-personal", "folder_id": None, "group_kind": "today", "title": "Firefox Core - Gecko Preview", "url": "http://127.0.0.1/firefox", "engine": "firefox", "sleep_state": "hibernated", "is_playing_audio": False, "is_pinned_audio": False, "scroll_y": 0, "last_active_ms": 3, "sort_order": 3},
    ],
    "active_space_id": "space-personal",
    "active_tab_id": "t1",
    "split": {"active": False, "primary_tab_id": None, "secondary_tab_id": None, "split_ratio": 0.5},
    "settings": {"preset": "ultra-low", "soft_sleep_sec": 30, "deep_hibernate_sec": 120, "firefox_idle_teardown_sec": 45, "max_total_ram_mb": 550, "max_awake_tabs": 4, "protect_audio_tabs": True, "adblock_enabled": True, "dock_mode": "embed", "theme": "dark", "default_engine": "chrome"},
    "ram": {"host_ram_mb": 6.2, "chrome_ram_mb": 181.1, "firefox_ram_mb": 0.0, "total_ram_mb": 187.3, "chrome_process_count": 8, "firefox_process_count": 0, "awake_tabs": 1, "suspended_tabs": 0, "hibernated_tabs": 3, "firefox_running": False, "blocked_requests": 14, "timestamp_ms": 0},
    "firefox_available": True,
    "chrome_available": True,
    "can_undo_migration": True,
    "os_name": "Windows",
    "mod_key": "Ctrl",
    "adblock_allowlist": [],
    "search_engines": [],
}


class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass


def main():
    srv = socketserver.TCPServer(("127.0.0.1", 0), functools.partial(Quiet, directory=str(ROOT)))
    port = srv.server_address[1]
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    base = f"http://127.0.0.1:{port}"

    with sync_playwright() as p:
        b = p.chromium.launch()
        pg = b.new_page(viewport={"width": 1024, "height": 780})
        pg.add_init_script(f"""
          const S = {json.dumps(STATE)};
          window.__velaMockPost = function(m) {{
            if (m.action === 'init') setTimeout(() => window.__velaReceive({{ event: 'state', data: S }}), 10);
            if (m.action === 'migration_detect') setTimeout(() => window.__velaReceive({{
              event: 'migration_profiles',
              data: {{
                profiles: [
                  {{ id: 'arc-1', browser_name: 'Arc', engine_family: 'arc', profile_name: 'Default', profile_path: 'C:/Users/.../Arc/User Data/Default', user_data_root: 'C:/Users/.../Arc/User Data', has_arc_sidebar: true }},
                  {{ id: 'ff-1', browser_name: 'Firefox', engine_family: 'firefox', profile_name: 'default-release', profile_path: 'C:/Users/.../Mozilla/Firefox/Profiles/default-release', user_data_root: 'C:/Users/.../Mozilla/Firefox', has_arc_sidebar: false }},
                  {{ id: 'edge-1', browser_name: 'Edge', engine_family: 'chromium', profile_name: 'Default', profile_path: 'C:/Users/.../Edge/User Data/Default', user_data_root: 'C:/Users/.../Edge/User Data', has_arc_sidebar: false }},
                ]
              }}
            }}), 20);
            if (m.action === 'migration_preview') setTimeout(() => window.__velaReceive({{
              event: 'migration_preview',
              data: {{
                preview: {{
                  browser_name: 'Arc',
                  profile_path: m.profile_path,
                  counts: {{ spaces: 2, folders: 3, bookmarks: 48, history: 1240, open_tabs: 7, cookies: 86, passwords: 24 }},
                  warnings: ['Windows v20 App-Bound encrypted cookies are safely skipped. Export cookies.txt if you need them.']
                }}
              }}
            }}), 20);
          }};
        """)

        pg.goto(f"{base}/overlay.html")
        pg.evaluate("window.__velaReceive({ event: 'view', data: { view: 'migrate' } })")
        pg.wait_for_selector(".profile-card")
        pg.click(".profile-card")
        pg.wait_for_selector("#mig-run")
        pg.wait_for_timeout(200)
        pg.screenshot(path=str(OUT / "03_migration_wizard.png"))

        pg.evaluate("window.__velaReceive({ event: 'view', data: { view: 'ram' } })")
        pg.wait_for_selector("#ram-trim-all")
        pg.wait_for_timeout(200)
        pg.screenshot(path=str(OUT / "04_ram_governor.png"))

        pg2 = b.new_page(viewport={"width": 660, "height": 430})
        pg2.add_init_script("window.__velaMockPost = function(){};")
        pg2.goto(f"{base}/commandbar.html")
        pg2.wait_for_selector("#cmd-input")
        pg2.evaluate("""window.__velaReceive({ event: 'open', data: { theme: 'light', default_engine: 'firefox', results: [
          { kind: 'bang', title: 'Search GitHub: rust wry browser', subtitle: '@gh', url: 'https://github.com/search?q=rust+wry+browser', engine: null },
          { kind: 'tab', title: 'Chrome Core - Docs Preview', subtitle: 'chrome · http://127.0.0.1/chrome', url: 'http://127.0.0.1/chrome', engine: 'chrome' },
          { kind: 'tab', title: 'Firefox Core - Gecko Preview', subtitle: 'firefox · http://127.0.0.1/firefox', url: 'http://127.0.0.1/firefox', engine: 'firefox' },
          { kind: 'bookmark', title: 'MDN Web Docs', subtitle: 'Docs · https://developer.mozilla.org/', url: 'https://developer.mozilla.org/', engine: null },
        ] } }); document.getElementById('cmd-input').value = '@gh rust wry';""")
        pg2.wait_for_timeout(220)
        pg2.screenshot(path=str(OUT / "05_command_bar_light.png"))
        b.close()

    srv.shutdown()
    for name in ["03_migration_wizard.png", "04_ram_governor.png", "05_command_bar_light.png"]:
        p = OUT / name
        print(f"Saved {name}: {p.stat().st_size:,} bytes")


if __name__ == "__main__":
    main()

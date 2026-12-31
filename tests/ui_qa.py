"""Playwright UI QA for Vela Browser (Sheer Achromatic Glass + all 5 themes & 4 materials)."""
import functools
import http.server
import json
import re
import socketserver
import sys
import threading
from pathlib import Path
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent / "crates" / "vela-app" / "wwwroot"

MOCK_STATE = {
    "spaces": [
        {"id": "space-personal", "name": "Personal", "icon": "spacePersonal", "accent_key": "indigo", "default_engine": "chrome", "sort_order": 0},
        {"id": "space-work", "name": "Work", "icon": "spaceWork", "accent_key": "teal", "default_engine": "chrome", "sort_order": 1},
        {"id": "space-dev", "name": "Dev", "icon": "spaceDev", "accent_key": "amber", "default_engine": "firefox", "sort_order": 2},
    ],
    "folders": [
        {"id": "fld-1", "space_id": "space-personal", "parent_folder_id": None, "name": "Design Day", "color_key": "butter", "is_collapsed": False, "sort_order": 0}
    ],
    "tabs": [
        {"id": "ess-1", "space_id": "space-personal", "folder_id": None, "group_kind": "essential", "title": "MDN", "url": "https://developer.mozilla.org/", "engine": "chrome", "sleep_state": "active", "is_playing_audio": False, "is_pinned_audio": False, "scroll_y": 0, "last_active_ms": 1, "sort_order": 0},
        {"id": "ess-2", "space_id": "space-personal", "folder_id": None, "group_kind": "essential", "title": "GitHub", "url": "https://github.com/", "engine": "firefox", "sleep_state": "hibernated", "is_playing_audio": False, "is_pinned_audio": False, "scroll_y": 0, "last_active_ms": 1, "sort_order": 1},
        {"id": "tab-1", "space_id": "space-personal", "folder_id": "fld-1", "group_kind": "pinned", "title": "Rust Book", "url": "https://doc.rust-lang.org/book/", "engine": "chrome", "sleep_state": "active", "is_playing_audio": False, "is_pinned_audio": False, "scroll_y": 0, "last_active_ms": 2, "sort_order": 2},
        {"id": "tab-2", "space_id": "space-personal", "folder_id": None, "group_kind": "today", "title": "Example Page", "url": "https://example.com/", "engine": "firefox", "sleep_state": "hibernated", "is_playing_audio": False, "is_pinned_audio": False, "scroll_y": 0, "last_active_ms": 3, "sort_order": 3},
    ],
    "active_space_id": "space-personal",
    "active_tab_id": "ess-1",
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
        "window_material": "mica",
        "ui_zoom_pct": 100,
        "default_engine": "chrome",
        "auto_archive_hours": 12,
        "url_bar_location": "topbar",
        "cookie_reject_enabled": True,
        "mcp_enabled": False,
        "mcp_port": 3847,
    },
    "ram": {
        "host_ram_mb": 6.4,
        "chrome_ram_mb": 142.5,
        "firefox_ram_mb": 0.0,
        "total_ram_mb": 148.9,
        "chrome_process_count": 5,
        "firefox_process_count": 0,
        "awake_tabs": 2,
        "suspended_tabs": 0,
        "hibernated_tabs": 2,
        "firefox_running": False,
        "blocked_requests": 12,
        "timestamp_ms": 0,
    },
    "firefox_available": True,
    "firefox_path": "C:/Program Files/Mozilla Firefox/firefox.exe",
    "chrome_available": True,
    "gecko_setup": {
        "state": "ready",
        "source": "managed",
        "version": "140.0",
        "progress_pct": 100,
        "downloaded_bytes": 168844096,
        "download_bytes": 168844096,
        "installed_bytes": 555721053,
        "installed_bytes_exact": False,
        "update_pending_version": None,
        "error_message": None,
        "user_removed": False,
        "separate_window_platform": False,
        "window_notice_shown": False,
    },
    "can_undo_migration": True,
    "os_name": "Windows",
    "mod_key": "Ctrl",
    "adblock_allowlist": [],
    "search_engines": [{"id": "g", "name": "Google", "keyword": "@g", "url_template": "https://www.google.com/search?q={q}", "is_default": True}],
    "archived_count": 1,
    "notes_open": False,
    "peek_open": False,
    "mini_open": False,
    "is_maximized": False,
    "sidebar_mini": False,
    "active_overlay": "welcome",
    "onboarding_completed": False,
    "active_folder_color": "butter",
    "custom_themes": [
        {"id": "forest", "name": "Pine Ink", "canvas": "#0f1714", "panel": "#17241f", "poster": "#e3ebe6", "primary": "#4db38a", "accent": "#e08c45", "text": "#eff5f1", "secondary": "#9eb2a7", "is_dark": True}
    ],
    "active_custom_theme": None,
    "domain_routes": [
        {"id": "r1", "pattern": "reddit.com", "engine": "firefox", "space_id": "space-personal", "enabled": True}
    ],
    "site_prefs": [],
    "filter_rule_count": 195,
    "mcp_running": False,
    "muted_tab_ids": [],
    "downloads": [
        {"id": "dl-1", "url": "https://example.org/spec.pdf", "filename": "spec.pdf", "path": "C:/Downloads/spec.pdf", "status": "completed", "started_ms": 1700000000000}
    ],
    "active_bookmarked": True,
    "ram_peak_mb": 212.4,
    "extensions": [
        {"id": "ext-1", "name": "Reader Boost", "version": "1.2.0", "browser_engine": "chrome", "source_browser": "User Installed", "enabled": True, "store_url": None, "install_path": "C:/Mock/ext-1", "kind": "chrome_unpacked"}
    ],
    "is_private_space": False,
    "focus_mode": False,
    "app_version": "0.3.6",
    "supports_native_glass": True,
    "vault_key_backend": "Windows DPAPI",
    "pending_auto_heal": None,
    "blocked_by_site": {"developer.mozilla.org": ["ads.example.net", "metrics.example.com"]},
}

MOCK_NOTES = [
    {"id": "n-1", "space_id": "space-personal", "tab_id": "ess-1", "title": "Launch Notes", "content": "- [ ] Verify Dust Slant tokens\n- [x] Confirm 0 MB standby Firefox", "updated_ms": 1700000000000}
]

MOCK_EXTENSIONS = [
    {"id": "ext-1", "name": "Reader Boost", "version": "1.2.0", "browser_engine": "chrome", "source_browser": "User Installed", "enabled": True, "store_url": None, "install_path": "C:/Mock/ext-1", "kind": "chrome_unpacked"},
    {"id": "xpi-1", "name": "Dark Helper", "version": "local", "browser_engine": "firefox", "source_browser": "User Installed", "enabled": True, "store_url": None, "install_path": "C:/Mock/dark.xpi", "kind": "firefox_xpi"},
]

MOCK_SCRIPTS = [
    {"id": "us-1", "name": "Clean Docs", "match_pattern": "*.example.com", "js_code": "console.log('vela');", "css_code": "body { max-width: 960px; }", "enabled": True, "created_ms": 1700000000000}
]

MOCK_ARCHIVED = [
    {"id": "a-1", "space_id": "space-personal", "title": "Older Spec", "url": "https://example.org/spec", "engine": "chrome", "archived_ms": 1700000000000, "reason": "12h"}
]


class QuietHandler(http.server.SimpleHTTPRequestHandler):
    def log_message(self, format, *args):
        pass


def main():
    handler = functools.partial(QuietHandler, directory=str(ROOT))
    httpd = socketserver.TCPServer(("127.0.0.1", 0), handler)
    port = httpd.server_address[1]
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    base = f"http://127.0.0.1:{port}"

    errors = []
    checks = []

    with sync_playwright() as p:
        browser = p.chromium.launch()
        ctx = browser.new_context(viewport={"width": 256, "height": 820})
        page = ctx.new_page()
        page.on("console", lambda m: errors.append(f"console.{m.type}: {m.text}") if m.type == "error" else None)
        page.on("pageerror", lambda e: errors.append(f"pageerror: {e}"))

        page.add_init_script(f"""
          window.__posted = [];
          const mockState = {json.dumps(MOCK_STATE)};
          window.__mockStateCopy = mockState;
          window.__lastMock = mockState;
          const mockNotes = {json.dumps(MOCK_NOTES)};
          const mockExts = {json.dumps(MOCK_EXTENSIONS)};
          const mockScripts = {json.dumps(MOCK_SCRIPTS)};
          const mockArch = {json.dumps(MOCK_ARCHIVED)};
          window.__velaMockPost = function(msg) {{
            window.__posted.push(msg);
            if (msg.action === 'init') {{
              setTimeout(() => window.__velaReceive({{ event: 'state', data: mockState }}), 10);
            }} else if (msg.action === 'toggle_theme') {{
              const order = ['dust-slant', 'glass-dark', 'glass-light', 'night-sky', 'warm-paper'];
              const idx = order.indexOf(mockState.settings.theme);
              mockState.settings.theme = order[(idx + 1) % order.length];
              mockState.active_custom_theme = null;
              window.__velaReceive({{ event: 'state', data: mockState }});
            }} else if (msg.action === 'set_window_material') {{
              mockState.settings.window_material = msg.material || 'mica';
              window.__velaReceive({{ event: 'state', data: mockState }});
            }} else if (msg.action === 'set_theme') {{
              mockState.settings.theme = msg.theme;
              if (msg.theme.startsWith('custom:')) {{
                const id = msg.theme.slice(7);
                mockState.active_custom_theme = mockState.custom_themes.find(c => c.id === id) || null;
              }} else {{
                mockState.active_custom_theme = null;
              }}
              window.__velaReceive({{ event: 'state', data: mockState }});
            }} else if (msg.action === 'toggle_sidebar') {{
              mockState.sidebar_mini = !mockState.sidebar_mini;
              window.__velaReceive({{ event: 'state', data: mockState }});
            }} else if (msg.action === 'complete_onboarding') {{
              mockState.onboarding_completed = true;
              mockState.active_overlay = 'home';
              window.__velaReceive({{ event: 'view', data: {{ view: 'home', snapshot: mockState }} }});
              window.__velaReceive({{ event: 'state', data: mockState }});
            }} else if (msg.action === 'reset_onboarding') {{
              mockState.onboarding_completed = false;
              window.__velaReceive({{ event: 'state', data: mockState }});
            }} else if (msg.action === 'update_settings') {{
              if (msg.default_engine) mockState.settings.default_engine = msg.default_engine;
              if (msg.preset) mockState.settings.preset = msg.preset;
              if (msg.url_bar_location) mockState.settings.url_bar_location = msg.url_bar_location;
              if (typeof msg.cookie_reject_enabled === 'boolean') mockState.settings.cookie_reject_enabled = msg.cookie_reject_enabled;
              window.__velaReceive({{ event: 'state', data: mockState }});
            }} else if (msg.action === 'toggle_mcp') {{
              mockState.mcp_running = Boolean(msg.enabled);
              mockState.settings.mcp_enabled = Boolean(msg.enabled);
              window.__velaReceive({{ event: 'state', data: mockState }});
            }} else if (msg.action === 'clear_today') {{
              window.__velaReceive({{ event: 'toast', data: {{ message: 'Cleared 1 tab(s)', undo_action: 'undo_clear_today' }} }});
            }} else if (msg.action === 'switch_engine') {{
              mockState.tabs[0].engine = msg.engine || (mockState.tabs[0].engine === 'chrome' ? 'firefox' : 'chrome');
              window.__velaReceive({{ event: 'state', data: mockState }});
            }} else if (msg.action === 'get_notes') {{
              window.__velaReceive({{ event: 'notes_data', data: {{ items: mockNotes }} }});
            }} else if (msg.action === 'get_extensions') {{
              window.__velaReceive({{ event: 'extensions_data', data: {{ items: mockExts }} }});
            }} else if (msg.action === 'get_user_scripts') {{
              window.__velaReceive({{ event: 'user_scripts_data', data: {{ items: mockScripts }} }});
            }} else if (msg.action === 'get_archived') {{
              window.__velaReceive({{ event: 'archived_data', data: {{ items: mockArch }} }});
            }} else if (msg.action === 'migration_detect') {{
              window.__velaReceive({{ event: 'migration_profiles', data: {{ profiles: [{{ id: 'arc-default', browser_name: 'Arc', engine_family: 'arc', profile_name: 'Default', profile_path: 'C:/Mock/Arc', user_data_root: 'C:/Mock/Arc', has_arc_sidebar: true }}] }} }});
            }} else if (msg.action === 'migration_preview') {{
              window.__velaReceive({{ event: 'migration_preview', data: {{ preview: {{ browser_name: 'Arc', profile_path: 'C:/Mock/Arc', counts: {{ spaces: 2, folders: 1, bookmarks: 14, history: 42, open_tabs: 5, cookies: 18, passwords: 3 }}, warnings: ['Sample v20 App-Bound warning shown transparently.'] }} }} }});
            }} else if (msg.action === 'cmd_query') {{
              window.__velaReceive({{ event: 'results', data: {{ results: [{{ kind: 'bang', title: 'Search GitHub: ' + msg.query, subtitle: '@gh', url: 'https://github.com/search?q=rust', score: 1000 }}] }} }});
            }} else if (msg.action === 'check_for_updates') {{
              window.__velaReceive({{ event: 'update_status', data: {{ status: 'update_available', current_version: '0.1.0', latest_version: 'v0.2.0', release_url: 'https://github.com/eugmars825/vela-browser/releases/tag/v0.2.0', message: 'Update available: v0.2.0 (current v0.1.0)' }} }});
            }}
          }};
        """)

        # 1. Sidebar QA (default dust-slant + mica + native glass + resize)
        page.goto(f"{base}/sidebar.html")
        page.wait_for_function("() => { const el = document.getElementById('ram-total'); return el && (el.innerText.includes('149') || el.innerText.includes('148')); }")
        assert page.get_attribute("html", "data-theme") == "dust-slant"
        assert page.get_attribute("html", "data-material") == "mica"
        assert page.get_attribute("html", "data-native-glass") == "true"
        ram_txt = page.inner_text("#ram-total")
        assert ("149" in ram_txt or "148" in ram_txt) and "MB" in ram_txt, f"unexpected ram text: {ram_txt!r}"
        assert "0 idle" in page.content() or "0 MB" in page.content()
        checks.append("sidebar: Dust Slant default + mica + native glass + RAM HUD + 0 MB badge")

        # Verify NO Chrome/Firefox switcher exists on top of sidebar
        assert page.locator("#engine-toggle").count() == 0, "Sidebar top must not show Chrome/Firefox switcher"
        assert page.locator(".engine-opt").count() == 0, "Sidebar top must not show engine buttons"
        checks.append("sidebar: no Chrome/Firefox core switcher on top")

        # Toggle button switches to always-pinned 64px mini sidebar and back
        page.click("#btn-collapse")
        page.wait_for_timeout(80)
        assert "mini" in (page.get_attribute("#app", "class") or "")
        page.set_viewport_size({"width": 64, "height": 820})
        page.wait_for_timeout(60)
        ov_mini = page.evaluate("document.documentElement.scrollWidth > document.documentElement.clientWidth")
        assert not ov_mini, "Horizontal overflow in 64px mini sidebar"
        page.click("#btn-collapse")
        page.wait_for_timeout(80)
        assert "mini" not in (page.get_attribute("#app", "class") or "")
        page.set_viewport_size({"width": 256, "height": 820})
        checks.append("sidebar: toggle switches full <-> 64px mini rail with zero overflow")

        page.click("#btn-clear-today")
        page.wait_for_selector("#toast-undo-btn")
        checks.append("sidebar: Clear Today shows Undo toast")

        # Dock Themes button opens the Themes studio overlay
        page.click("#btn-themes")
        page.wait_for_timeout(60)
        assert any(m.get("action") == "open_overlay" and m.get("view") == "themes" for m in page.evaluate("window.__posted"))
        checks.append("sidebar: Themes dock button opens Themes overlay")

        # Brand home button + middle-click close tab
        page.click("#btn-brand-home")
        page.wait_for_timeout(50)
        assert any(m.get("action") == "open_overlay" and m.get("view") == "home" for m in page.evaluate("window.__posted"))
        page.dispatch_event('[data-tab-id="tab-2"]', "auxclick", {"button": 1})
        page.wait_for_timeout(50)
        assert any(m.get("action") == "close_tab" and m.get("tab_id") == "tab-2" for m in page.evaluate("window.__posted"))
        checks.append("sidebar: brand-home opens Home & middle-click closes tab")

        # Single address bar mode (default topbar: sidebar shows command trigger, NOT duplicate #sb-url)
        assert page.locator("#sb-url").count() == 0, "Sidebar must not duplicate #sb-url when url_bar_location=topbar"
        assert page.locator("#btn-cmd-trigger").count() == 1
        assert page.locator(".tab-fav-wrap").count() >= 2
        assert page.get_attribute('.tab-row[data-tab-id="tab-2"]', "tabindex") == "0"
        checks.append("sidebar: single-address mode, real favicon markup & keyboard-accessible tab rows OK")

        # Switching url_bar_location to sidebar enables #sb-url, nav strip, Site Controls, Bookmark Star & anti-wipe check
        page.evaluate("window.__mockStateCopy.settings.url_bar_location = 'sidebar'; window.__mockStateCopy.active_overlay = null; window.__velaReceive({ event: 'state', data: window.__mockStateCopy })")
        page.wait_for_selector("#sb-url")
        assert page.locator("#sb-site-btn").count() == 1, "Sidebar URL mode missing #sb-site-btn"
        assert page.locator("#sb-bm-btn").count() == 1, "Sidebar URL mode missing #sb-bm-btn"
        assert page.locator("#btn-home").count() == 1, "Sidebar URL mode missing #btn-home"
        assert page.locator("#btn-all-tabs").count() == 1, "Sidebar URL mode missing #btn-all-tabs"
        assert "https://" not in page.input_value("#sb-url"), f"Expected scheme stripped in unfocused #sb-url, got {page.input_value('#sb-url')!r}"
        page.focus("#sb-url")
        page.fill("#sb-url", "https://rust-lang.org/learn")
        page.evaluate("window.__velaReceive({ event: 'state', data: window.__lastMock || null })")
        assert page.input_value("#sb-url") == "https://rust-lang.org/learn", "Sidebar URL draft wiped on state tick!"
        page.keyboard.press("Enter")
        page.wait_for_timeout(60)
        assert any(m.get("action") == "navigate" and m.get("url") == "https://rust-lang.org/learn" for m in page.evaluate("window.__posted"))
        page.set_viewport_size({"width": 220, "height": 820})
        page.wait_for_timeout(40)
        sb_m = page.evaluate("""() => ({
          overflow: document.documentElement.scrollWidth > document.documentElement.clientWidth,
          urlW: document.getElementById('sb-url')?.getBoundingClientRect().width || 0,
          badgeH: document.querySelector('.container-badge')?.getBoundingClientRect().height || 0
        })""")
        assert not sb_m["overflow"] and sb_m["urlW"] >= 105 and sb_m["badgeH"] <= 22, f"Sidebar 220px URL check failed: {sb_m}"
        page.set_viewport_size({"width": 256, "height": 820})
        page.evaluate("window.__mockStateCopy.settings.url_bar_location = 'topbar'; window.__velaReceive({ event: 'state', data: window.__mockStateCopy })")
        checks.append("sidebar: url_bar_location=sidebar full parity + scheme strip + >=105px URL + single-line badge at 220px OK")

        # Space container badge check on Work Space
        page.evaluate("window.__mockStateCopy.active_space_id = 'space-work'; window.__velaReceive({ event: 'state', data: window.__mockStateCopy })")
        page.wait_for_timeout(30)
        assert "Isolated" in page.inner_text(".container-badge"), "Expected Isolated badge on Work Space"
        page.evaluate("window.__mockStateCopy.active_space_id = 'space-personal'; window.__velaReceive({ event: 'state', data: window.__mockStateCopy })")

        for w in (220, 256, 340):
            page.set_viewport_size({"width": w, "height": 820})
            page.wait_for_timeout(60)
            ov = page.evaluate("document.documentElement.scrollWidth > document.documentElement.clientWidth")
            assert not ov, f"Horizontal overflow at sidebar width {w}px"
            dock_check = page.evaluate("""() => {
              const sd = document.querySelector('.space-dots');
              if (!sd) return { ok: false, reason: 'missing .space-dots' };
              const cs = getComputedStyle(sd);
              return {
                ok: sd.scrollWidth <= sd.clientWidth + 1 && cs.scrollbarWidth === 'none',
                sw: sd.scrollWidth, cw: sd.clientWidth, sb: cs.scrollbarWidth
              };
            }""")
            assert dock_check["ok"], f"Dock clip/scrollbar at {w}px: {dock_check}"
        checks.append("sidebar: zero horizontal overflow & zero dock scrollbar at 220px/256px/340px")

        # Private Space hides Personal essentials & History Pocket
        page.evaluate("window.__mockStateCopy.is_private_space = true; window.__mockStateCopy.active_space_id = 'space-private'; window.__velaReceive({ event: 'state', data: window.__mockStateCopy })")
        page.wait_for_timeout(40)
        assert page.locator(".ess-tile").count() == 0, "Private Space must not show Personal essentials!"
        assert page.locator("#btn-pocket").count() == 0, "Private Space must not show History Pocket!"
        page.evaluate("window.__mockStateCopy.is_private_space = false; window.__mockStateCopy.active_space_id = 'space-personal'; window.__velaReceive({ event: 'state', data: window.__mockStateCopy })")
        checks.append("sidebar: Private Space hides Personal essentials & History Pocket")

        # Auto-Heal banner renders in full sidebar and mini indicator appears in Mini Mode
        page.evaluate("window.__mockStateCopy.pending_auto_heal = { tab_id: 'ess-1', host: 'broken.example', current_engine: 'chrome', target_engine: 'firefox', errors: 3 }; window.__velaReceive({ event: 'state', data: window.__mockStateCopy })")
        page.wait_for_selector("#auto-heal-banner")
        assert "broken.example hit 3 errors" in page.inner_text("#auto-heal-banner")
        page.click("#btn-collapse")
        page.wait_for_selector("#mini-heal-prompt")
        page.click("#btn-collapse")
        page.evaluate("window.__mockStateCopy.pending_auto_heal = null; window.__velaReceive({ event: 'state', data: window.__mockStateCopy })")
        checks.append("sidebar: Auto-Heal banner + Mini Rail indicator OK")

        # Full sidebar button sweep (full, mini, URL mode, context menus, pocket, banners, folders, now playing)
        sb_clicked = set()
        def sb_hit(sel, expect_action=None, reset_posted=False):
            if reset_posted:
                page.evaluate("window.__posted = []")
            page.locator(sel).first.click()
            page.wait_for_timeout(20)
            sb_clicked.add(sel)
            if expect_action:
                assert any(m.get("action") == expect_action for m in page.evaluate("window.__posted")), f"Expected {expect_action} from {sel}"

        page.set_viewport_size({"width": 256, "height": 820})
        page.evaluate("""() => {
          const s = window.__mockStateCopy;
          s.sidebar_mini = false;
          s.is_private_space = false;
          s.active_space_id = 'space-personal';
          s.active_tab_id = 'ess-1';
          s.settings.url_bar_location = 'topbar';
          s.tabs[0].is_playing_audio = true;
          s.pending_autofill = { tab_id: 'ess-1', host: 'developer.mozilla.org', logins: [{ id: 'vl-1', username: 'user@example.com' }] };
          s.pending_auto_heal = { tab_id: 'ess-1', host: 'broken.example', current_engine: 'chrome', target_engine: 'firefox', errors: 3 };
          s.pending_save_login = { host: 'developer.mozilla.org', username: 'new@example.com' };
          window.__velaReceive({ event: 'state', data: s });
        }""")
        page.wait_for_selector("#btn-heal-switch")
        for sel, act in [
            ("#btn-all-tabs", "open_overlay"),
            ("#btn-private", "toggle_private_space"),
            ("#btn-cmd-trigger", "open_command_bar"),
            ("#btn-shield", None),
            ("#sp-global-toggle", "toggle_adblock"),
            ("#btn-add-folder", "create_folder"),
            ("[data-color-toggle]", None),
            ("[data-set-fcolor]", "set_folder_color"),
            ("[data-folder-id]", "toggle_folder"),
            ("[data-folder-del]", "delete_folder"),
            ("#btn-new-tab", "new_tab_focus"),
            ("#btn-pocket", "get_archived"),
            ("[data-restore]", "restore_archived"),
            ("[data-np-jump]", "activate_tab"),
            ("[data-np-mute]", "toggle_mute_tab"),
            ("[data-fill-login]", "autofill_vault_login"),
            ("#btn-heal-switch", "heal_tab_core"),
            ("#btn-heal-always", "heal_tab_core"),
            ("#btn-heal-dismiss", "dismiss_auto_heal"),
            ("#btn-save-login-yes", "confirm_save_login"),
            ("#btn-save-login-no", "dismiss_save_login"),
            ("#btn-trim", "trim_ram"),
            ("#btn-ram-view", "open_overlay"),
            ("[data-space-id]", "switch_space"),
            ("#btn-add-space", "create_space"),
            ("#btn-migrate", "open_overlay"),
            ("#btn-exts", "open_overlay"),
            ("#btn-settings", "open_overlay"),
        ]:
            sb_hit(sel, act, reset_posted=True)

        # Hover tab row to expose sleep/close/mute buttons (set tab-1 playing audio temporarily)
        page.evaluate("window.__mockStateCopy.tabs[2].is_playing_audio = true; window.__velaReceive({ event: 'state', data: window.__mockStateCopy })")
        page.hover('.tab-row[data-tab-id="tab-1"]')
        page.wait_for_timeout(20)
        sb_hit('.tab-row[data-tab-id="tab-1"] [data-mute-tab]', "toggle_mute_tab", reset_posted=True)
        sb_hit('.tab-row[data-tab-id="tab-1"] [data-sleep]', "sleep_tab", reset_posted=True)
        sb_hit('.tab-row[data-tab-id="tab-1"] [data-close]', "close_tab", reset_posted=True)

        # Toast undo button
        page.click("#btn-clear-today")
        page.wait_for_selector("#toast-undo-btn")
        sb_hit("#toast-undo-btn", "undo_clear_today", reset_posted=True)

        # Tab context menu items
        for act in ("peek", "split", "mini", "switch", "mute", "pin", "move:space-work", "copy", "dup", "sleep", "close_others", "close"):
            page.locator('.tab-row[data-tab-id="tab-1"]').click(button="right")
            page.wait_for_selector(f'.ctx-item[data-act="{act}"]')
            page.click(f'.ctx-item[data-act="{act}"]')
            page.wait_for_timeout(10)
            sb_clicked.add(f'ctx-tab:{act}')
        page.evaluate("window.__mockStateCopy.tabs[2].is_playing_audio = false; window.__velaReceive({ event: 'state', data: window.__mockStateCopy })")

        # Space context menu items
        for act in ("rename", "eng:firefox", "ico:spacePersonal", "ico:spaceWork", "ico:spaceDev", "delete"):
            page.locator('.space-btn[data-space-id="space-personal"]').click(button="right")
            page.wait_for_selector(f'.ctx-item[data-sp-act="{act}"]')
            page.click(f'.ctx-item[data-sp-act="{act}"]')
            page.wait_for_timeout(10)
            if act == "rename":
                page.keyboard.press("Escape")
                page.wait_for_timeout(10)
            sb_clicked.add(f'ctx-space:{act}')

        # Private space End button
        page.evaluate("window.__mockStateCopy.is_private_space = true; window.__velaReceive({ event: 'state', data: window.__mockStateCopy })")
        page.wait_for_selector("#btn-end-private")
        sb_hit("#btn-end-private", "close_private_space", reset_posted=True)

        # Sidebar URL mode buttons + omnibox dropdown + deferred-blur click regression
        page.evaluate("window.__mockStateCopy.is_private_space = false; window.__mockStateCopy.settings.url_bar_location = 'sidebar'; window.__velaReceive({ event: 'state', data: window.__mockStateCopy })")
        page.wait_for_selector("#sb-url")
        for sel, act in [
            ("#btn-back", "nav_back"),
            ("#btn-fwd", "nav_forward"),
            ("#btn-reload", "nav_reload"),
            ("#btn-home", "open_overlay"),
            ("#btn-copy-url", "copy_active_url"),
            ("#sb-site-btn", "open_overlay"),
            ("#sb-bm-btn", "toggle_bookmark"),
        ]:
            sb_hit(sel, act, reset_posted=True)
        # Verify deferred render on blur does NOT swallow a click on #btn-home
        page.evaluate("window.__posted = []")
        page.focus("#sb-url")
        page.fill("#sb-url", "https://draft.example")
        page.evaluate("window.__velaReceive({ event: 'state', data: window.__mockStateCopy })")
        page.click("#btn-home")
        page.wait_for_timeout(40)
        assert any(m.get("action") == "open_overlay" and m.get("view") == "home" for m in page.evaluate("window.__posted")), "Blur render swallowed click on #btn-home!"
        # Omnibox dropdown item click
        page.focus("#sb-url")
        page.evaluate("window.__velaReceive({ event: 'omnibox_results', data: { results: [{ title: 'Docs', subtitle: 'example.com', url: 'https://example.com', tab_id: '' }] } })")
        page.wait_for_selector(".omni-item")
        sb_hit(".omni-item", "navigate", reset_posted=True)

        # Mini rail buttons (including audio mute, heal prompt, vault prompt)
        page.evaluate("window.__mockStateCopy.settings.url_bar_location = 'topbar'; window.__mockStateCopy.sidebar_mini = true; window.__velaReceive({ event: 'state', data: window.__mockStateCopy })")
        page.set_viewport_size({"width": 64, "height": 820})
        page.wait_for_selector("#mini-vault-prompt")
        for sel, act in [
            ("#btn-omnibox", "focus_url_bar"),
            ("#btn-new-tab", "new_tab_focus"),
            ("#btn-shield", None),
            ("#sp-global-toggle", "toggle_adblock"),
            ("#mini-audio-mute", "toggle_mute_tab"),
            ("#mini-heal-prompt", "toggle_sidebar"),
            ("#mini-vault-prompt", "toggle_sidebar"),
            ("#btn-ram-view", "open_overlay"),
            ("#btn-trim", "trim_ram"),
        ]:
            page.evaluate("window.__mockStateCopy.sidebar_mini = true; window.__velaReceive({ event: 'state', data: window.__mockStateCopy })")
            page.wait_for_selector(sel)
            sb_hit(sel, act, reset_posted=True)
        # Restore sidebar defaults
        page.evaluate("""() => {
          const s = window.__mockStateCopy;
          s.sidebar_mini = false;
          s.tabs[0].is_playing_audio = false;
          s.pending_autofill = null;
          s.pending_auto_heal = null;
          s.pending_save_login = null;
          window.__velaReceive({ event: 'state', data: s });
        }""")
        page.set_viewport_size({"width": 256, "height": 820})
        checks.append(f"sidebar: full button sweep ({len(sb_clicked)} controls/actions) + deferred-blur click OK")

        # 2. Topbar QA (direct editable URL bar + adaptive widths + zero clipped window controls)
        page.set_viewport_size({"width": 1024, "height": 38})
        page.goto(f"{base}/topbar.html")
        page.wait_for_selector("#tb-url")
        page.wait_for_selector("#win-close")
        for tw in (1024, 860, 704, 544, 400):
            page.set_viewport_size({"width": tw, "height": 38})
            page.wait_for_timeout(30)
            m = page.evaluate("""() => {
              const r = document.getElementById('topbar');
              const u = document.getElementById('tb-url-form');
              const c = document.getElementById('win-close');
              return {
                sw: r.scrollWidth, vw: window.innerWidth,
                urlW: u ? Math.round(u.getBoundingClientRect().width) : 0,
                closeClipped: c ? c.getBoundingClientRect().right > window.innerWidth + 1 : true
              };
            }""")
            assert m["sw"] <= m["vw"] + 1 and not m["closeClipped"], f"Topbar overflow/clip at {tw}px: {m}"
            if tw == 1024:
                assert m["urlW"] >= 320, f"Expected roomy URL bar (>=320px) at 1024px topbar, got {m}"
        page.set_viewport_size({"width": 1024, "height": 42})
        page.focus("#tb-url")
        page.fill("#tb-url", "example.com/docs")
        page.evaluate("window.__velaReceive({ event: 'state', data: window.__mockStateCopy })")
        assert page.input_value("#tb-url") == "example.com/docs", "Topbar URL draft wiped on state tick!"
        page.keyboard.press("Enter")
        page.wait_for_timeout(60)
        assert any(m.get("action") == "navigate" and m.get("url") == "example.com/docs" for m in page.evaluate("window.__posted"))
        # Verify ArrowDown -> Enter sends omnibox_nav accept:true instead of raw navigate
        page.evaluate("window.__posted = []")
        page.focus("#tb-url")
        page.fill("#tb-url", "rust")
        page.keyboard.press("ArrowDown")
        page.keyboard.press("Enter")
        page.wait_for_timeout(60)
        assert any(m.get("action") == "omnibox_nav" and m.get("accept") is True for m in page.evaluate("window.__posted")), "Expected omnibox_nav accept:true!"
        # Verify fast type + Enter (<65ms) cancels omniTimer and NEVER fires stale omnibox_query after navigate
        page.evaluate("window.__posted = []")
        page.focus("#tb-url")
        page.fill("#tb-url", "yahoo")
        page.keyboard.press("Enter")
        page.wait_for_timeout(180)
        posted_omni = page.evaluate("window.__posted")
        nav_idx = next((i for i, m in enumerate(posted_omni) if m.get("action") == "navigate" and m.get("url") == "yahoo"), -1)
        assert nav_idx >= 0, f"Expected navigate for yahoo, got {posted_omni}"
        assert any(m.get("action") == "omnibox_close" for m in posted_omni), f"Expected omnibox_close, got {posted_omni}"
        stale_after_nav = [m for m in posted_omni[nav_idx + 1:] if m.get("action") == "omnibox_query"]
        assert not stale_after_nav, f"Stale omnibox_query fired after navigate: {stale_after_nav}"
        # Verify live zoom pill, split swap, link-to-right, focus button, and capture button
        assert page.locator("#tb-focus").count() == 1
        page.evaluate("window.__mockStateCopy.active_zoom_pct = 120; window.__mockStateCopy.split.active = true; window.__mockStateCopy.split.link_to_right = true; window.__mockStateCopy.active_overlay = null; window.__velaReceive({ event: 'state', data: window.__mockStateCopy })")
        assert "120%" in page.inner_text("#tb-zoom-pill")
        assert page.locator("#tb-split-swap:not(.hidden)").count() == 1
        assert page.locator("#tb-split-links:not(.hidden)").count() == 1
        assert "active" in (page.get_attribute("#tb-split-links", "class") or "")
        assert page.locator("#tb-capture").count() == 1
        page.click("#tb-zoom-pill")
        page.wait_for_timeout(40)
        assert any(m.get("action") == "update_site_prefs" and m.get("zoom_pct") == 100 for m in page.evaluate("window.__posted"))
        page.evaluate("window.__mockStateCopy.active_zoom_pct = 100; window.__mockStateCopy.split.active = false; window.__mockStateCopy.split.link_to_right = false; window.__velaReceive({ event: 'state', data: window.__mockStateCopy })")
        # HTTPS lock indicator + copy URL + bookmark star + extension pins + compare cores + vela:// overlay URL in topbar
        page.evaluate("window.__mockStateCopy.active_overlay = 'home'; window.__velaReceive({ event: 'state', data: window.__mockStateCopy })")
        assert page.input_value("#tb-url") == "vela://home", f"Expected vela://home on overlay, got {page.input_value('#tb-url')!r}"
        page.evaluate("window.__mockStateCopy.active_overlay = null; window.__velaReceive({ event: 'state', data: window.__mockStateCopy })")
        assert page.locator("#tb-copy").count() == 1
        assert page.locator("#tb-bm-btn").count() == 1
        assert page.locator("#tb-compare").count() == 1
        assert page.locator("#tb-downloads").count() == 1
        assert page.locator(".tb-ext-pin").count() >= 1
        assert "tb-https-ok" in (page.get_attribute("#tb-site-btn", "class") or "")
        page.click("#tb-copy")
        page.wait_for_timeout(50)
        assert any(m.get("action") == "copy_active_url" for m in page.evaluate("window.__posted"))
        assert page.locator("#tb-home").count() == 1
        page.click("#tb-home")
        page.wait_for_timeout(50)
        assert any(m.get("action") == "open_overlay" and m.get("view") == "home" for m in page.evaluate("window.__posted"))
        page.evaluate("window.__velaReceive({ event: 'open_find', data: {} })")
        assert page.locator("#tb-find-bar:not(.hidden)").count() == 1
        # Complete topbar button sweep (nav, site, bm, store install, ext pin, split controls, find, window buttons)
        tb_clicked = set()
        page.evaluate("""() => {
          const s = window.__mockStateCopy;
          s.active_overlay = null;
          s.tabs[0].url = 'https://chromewebstore.google.com/detail/sample/abcdefghijklmnopqrstuvwxyzabcdef';
          s.split.active = true;
          s.active_zoom_pct = 120;
          window.__velaReceive({ event: 'state', data: s });
        }""")
        page.set_viewport_size({"width": 1240, "height": 42})
        page.wait_for_selector("#tb-install-ext:not(.hidden)")
        page.fill("#tb-find-input", "vela")
        for sel, act in [
            ("#tb-find-prev", "find_in_page"),
            ("#tb-find-next", "find_in_page"),
            ("#tb-find-close", "close_find"),
            ("#tb-back", "nav_back"),
            ("#tb-fwd", "nav_forward"),
            ("#tb-reload", "nav_reload"),
            ("#tb-site-btn", "open_overlay"),
            ("#tb-bm-btn", "toggle_bookmark"),
            ("#tb-install-ext", "install_store_extension"),
            (".tb-ext-pin", "activate_extension"),
            ("#tb-downloads", "open_overlay"),
            ("#tb-compare", "compare_cores"),
            ("#tb-parity", "run_parity_check"),
            ("#tb-reader", "toggle_reader_mode"),
            ("#tb-capture", "capture_page"),
            ("#tb-peek", "open_peek"),
            ("#tb-split", "toggle_split"),
            ("#tb-split-links", "toggle_link_to_right"),
            ("#tb-split-swap", "swap_split"),
            ("#tb-split-sync", "toggle_sync_scroll"),
            ("#tb-split-ratio", "resize_split"),
            ("#tb-focus", "toggle_focus_mode"),
            ("#tb-notes", "toggle_notes"),
            ("#tb-mini", "open_mini_window"),
            ("#win-min", "window_minimize"),
            ("#win-max", "window_toggle_maximize"),
            ("#win-close", "window_close"),
        ]:
            page.evaluate("window.__posted = []")
            page.locator(sel).first.click()
            page.wait_for_timeout(15)
            tb_clicked.add(sel)
            assert any(m.get("action") == act for m in page.evaluate("window.__posted")), f"Topbar {sel} did not post {act}"
        page.evaluate("window.__mockStateCopy.tabs[0].url = 'https://developer.mozilla.org/'; window.__mockStateCopy.split.active = false; window.__mockStateCopy.active_zoom_pct = 100; window.__velaReceive({ event: 'state', data: window.__mockStateCopy })")
        checks.append(f"topbar: direct #tb-url + omnibox accept + full sweep ({len(tb_clicked)} buttons) OK")

        # 3. Notes QA (checklist toggle + anti-wipe + all buttons + empty state)
        page.set_viewport_size({"width": 320, "height": 760})
        page.goto(f"{base}/notes.html")
        page.wait_for_selector("#note-content")
        page.wait_for_selector("#note-snap-page")
        page.click('[data-chk-idx="0"]')
        page.fill("#note-content", "Typing draft must survive state tick")
        page.evaluate("window.__velaReceive({ event: 'state', data: window.__mockStateCopy })")
        assert page.input_value("#note-content") == "Typing draft must survive state tick", "Notes text wiped on state tick!"
        notes_clicked = 0
        for sel, act in [
            ("#note-add-chk", None),
            ("#note-attach", None),
            ("#note-clip-page", "clip_page_to_note"),
            ("#note-distill-page", "distill_page_to_note"),
            ("#note-snap-page", "capture_page"),
            ("#note-new", "save_note"),
            ("[data-nid]", None),
            ("#note-close", "toggle_notes"),
        ]:
            page.evaluate("window.__posted = []")
            page.locator(sel).first.click()
            page.wait_for_timeout(15)
            notes_clicked += 1
            if act:
                assert any(m.get("action") == act for m in page.evaluate("window.__posted")), f"Notes {sel} did not post {act}"
        # Delete both notes to verify empty state + #note-empty-new
        while page.locator("#note-del").count() > 0:
            page.click("#note-del")
            page.wait_for_timeout(15)
            notes_clicked += 1
        page.wait_for_selector("#note-empty-new")
        page.evaluate("window.__posted = []")
        page.click("#note-empty-new")
        page.wait_for_selector("#note-content")
        assert any(m.get("action") == "save_note" for m in page.evaluate("window.__posted"))
        notes_clicked += 1
        checks.append(f"notes: checklist + anti-wipe + full sweep ({notes_clicked} clicks incl. empty state) OK")

        # 4. Peek & Mini window bars (click every button + Dust Slant unification check)
        page.set_viewport_size({"width": 860, "height": 42})
        page.goto(f"{base}/peek.html")
        page.wait_for_selector("#pk-split")
        assert page.locator(".float-cta-round, .float-cta-primary").count() == 0, "Stray float-cta class in peek"
        assert "btn-secondary" in (page.get_attribute("#pk-split", "class") or "")
        assert "slant-chip" in (page.get_attribute("#pk-keep", "class") or "")
        for sel, act in [("#pk-split", "peek_to_split"), ("#pk-keep", "peek_keep_in_space"), ("#pk-close", "close_peek")]:
            page.evaluate("window.__posted = []")
            page.click(sel)
            page.wait_for_timeout(15)
            assert any(m.get("action") == act for m in page.evaluate("window.__posted")), f"Peek {sel} did not post {act}"
        page.set_viewport_size({"width": 520, "height": 42})
        page.goto(f"{base}/mini.html")
        page.wait_for_selector("#mini-promote")
        assert page.locator(".float-cta-round, .float-cta-primary").count() == 0, "Stray float-cta class in mini"
        assert "slant-chip" in (page.get_attribute("#mini-promote", "class") or "")
        for sel, act in [("#mini-promote", "mini_to_space"), ("#mini-close", "close_mini_window")]:
            page.evaluate("window.__posted = []")
            page.click(sel)
            page.wait_for_timeout(15)
            assert any(m.get("action") == act for m in page.evaluate("window.__posted")), f"Mini {sel} did not post {act}"
        checks.append("peek & mini: all 5 floating bar buttons clicked & Dust Slant unified")

        # 5. Command Bar QA (including > quick actions + > updates + clicking [data-idx])
        page.set_viewport_size({"width": 640, "height": 420})
        page.goto(f"{base}/commandbar.html")
        page.wait_for_selector("#cmd-input")
        page.fill("#cmd-input", ">theme")
        page.wait_for_selector(".cmd-item[data-idx='0']")
        page.evaluate("window.__posted = []")
        page.click(".cmd-item[data-idx='0']")
        page.wait_for_timeout(20)
        assert any(m.get("action") == "close_command_bar" for m in page.evaluate("window.__posted"))
        assert any(m.get("action") == "open_overlay" and m.get("view") == "themes" for m in page.evaluate("window.__posted"))
        page.fill("#cmd-input", ">updates")
        page.wait_for_selector(".cmd-item[data-idx='0']")
        assert "Scan for Updates" in page.inner_text(".cmd-item[data-idx='0'] .cmd-item-title")
        page.evaluate("window.__posted = []")
        page.click(".cmd-item[data-idx='0']")
        page.wait_for_timeout(20)
        assert any(m.get("action") == "close_command_bar" for m in page.evaluate("window.__posted"))
        assert any(m.get("action") == "check_for_updates" for m in page.evaluate("window.__posted"))
        page.fill("#cmd-input", ">install update")
        page.wait_for_selector(".cmd-item[data-idx='0']")
        assert "Download & Install Update" in page.inner_text(".cmd-item[data-idx='0'] .cmd-item-title")
        page.evaluate("window.__posted = []")
        page.click(".cmd-item[data-idx='0']")
        page.wait_for_timeout(20)
        assert any(m.get("action") == "close_command_bar" for m in page.evaluate("window.__posted"))
        assert any(m.get("action") == "download_and_install_update" for m in page.evaluate("window.__posted"))
        page.fill("#cmd-input", "@gh rust")
        page.wait_for_selector(".cmd-item[data-idx='0']")
        # Verify NO Chrome/Firefox toggle exists in command bar top
        assert page.locator("#core-chrome").count() == 0 and page.locator("#core-firefox").count() == 0
        checks.append("commandbar: > quick actions, > updates click & @gh search (no top core toggle)")

        # 6. Overlay QA (First-Start Welcome -> Home Page, All Tabs, Site Controls, Themes, Extensions, Import, RAM, Vault, History, Settings)
        page.set_viewport_size({"width": 1024, "height": 820})
        page.goto(f"{base}/overlay.html")
        page.wait_for_selector("#w-tour-next")
        assert page.get_attribute("html", "data-theme") == "dust-slant"
        assert page.get_attribute("html", "data-material") == "mica"
        assert "First-Time Setup" not in page.content(), "Welcome eyebrow pill should be removed (R-09)"
        assert page.locator("nav.ov-nav").count() == 0, "Welcome poster should hide the top bar"
        assert page.locator("#ov-close").count() == 1 and page.locator("main.ov-body").count() == 1
        assert page.locator("h1.poster-slogan").count() == 1
        assert page.locator("#w-launch").count() == 0, "Step 0 Banner must NOT show #w-launch Start button"
        page.click("#w-tour-next")
        page.wait_for_selector("#w-core-firefox")
        assert page.locator("#w-launch").count() == 0, "Step 1 must NOT show #w-launch Start button"
        page.click("#w-core-firefox")
        page.wait_for_timeout(60)
        assert page.get_attribute("#w-core-firefox", "aria-pressed") == "true"
        page.click("#w-core-chrome")
        page.wait_for_timeout(60)
        assert page.get_attribute("#w-core-chrome", "aria-pressed") == "true"
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'welcome', step: 7 } })")
        page.wait_for_selector("#w-launch")
        page.click("#w-launch")
        page.wait_for_selector("#home-search")
        assert page.locator(".ov-tab").count() == 0, "Start Page must not show the 8-tab bar"
        assert "home" not in (page.inner_text(".ov-home-bar") or "").lower(), "Start Page bar must not show the word 'Home'"
        assert any(m.get("action") == "complete_onboarding" for m in page.evaluate("window.__posted"))
        assert page.locator(".home-dial-tile").count() >= 3
        assert page.locator(".home-bang-btn").count() == 5
        page.click('[data-home-bang="@gh"]')
        assert page.input_value("#home-search") == "@gh "
        page.fill("#home-search", "https://example.org/home-test")
        page.keyboard.press("Enter")
        page.wait_for_timeout(60)
        assert any(m.get("action") == "navigate" and m.get("url") == "https://example.org/home-test" for m in page.evaluate("window.__posted"))
        checks.append("overlay: Welcome first-start -> complete_onboarding -> Dust Slant Home Page OK")

        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'themes' } })")
        page.wait_for_selector("#ct-save")
        page.click('[data-pick-theme="glass-dark"]')
        page.wait_for_timeout(50)
        for mat in ("mica", "mica-alt", "acrylic", "solid"):
            page.click(f'[data-pick-material="{mat}"]')
            page.wait_for_timeout(40)
            assert page.get_attribute("html", "data-material") == mat, f"Expected data-material={mat}"
            pill_txt = page.inner_text("#material-status-pill")
            expected_pill = "Solid / Fallback" if mat == "solid" else "Win11 DWM Active"
            assert expected_pill in pill_txt, f"Unexpected status pill for {mat}: {pill_txt!r}"
        page.click('[data-pick-material="mica"]')
        page.wait_for_timeout(40)
        for tid in ("glass-light", "dust-slant", "night-sky", "warm-paper"):
            page.click(f'[data-pick-theme="{tid}"]')
            page.wait_for_timeout(50)
            assert page.get_attribute("html", "data-theme") == tid, f"Expected data-theme={tid}"
        page.click('[data-pick-theme="custom:forest"]')
        page.wait_for_timeout(60)
        assert page.get_attribute("html", "data-theme") == "custom"
        page.click('[data-pick-theme="dust-slant"]')
        page.wait_for_timeout(50)
        assert page.get_attribute("html", "data-theme") == "dust-slant"
        checks.append("overlay: Themes switcher (all 4 materials + all 5 built-in themes + custom) OK")

        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'tabs' } })")
        page.wait_for_selector("#tabs-filter")
        page.wait_for_selector("#snap-save-btn")
        page.wait_for_selector("#pack-export-btn")
        page.wait_for_selector("#pack-import-btn")
        assert page.locator(".all-tab-card").count() >= 3
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'downloads' } })")
        page.wait_for_selector("#dl-clear")
        assert "spec.pdf" in page.content()
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'site' } })")
        page.wait_for_selector("#site-compat-toggle")
        page.wait_for_selector("#site-compare-cores")
        page.wait_for_selector("#site-boost-css")
        page.wait_for_selector("#site-boost-apply")
        page.wait_for_selector("#site-clear-data")
        assert page.locator("[data-ram-policy]").count() == 3
        assert "ads.example.net" in page.content()
        assert page.locator("[data-boost-font]").count() == 5
        assert page.locator("[data-boost-tint]").count() == 4
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'extensions' } })")
        page.wait_for_selector("#ext-store-chrome-btn")
        assert "uBlock Origin" in page.content() and "Reader Boost" in page.content() and "Clean Docs" in page.content()
        checks.append("overlay: All Tabs, Downloads, Site Controls (Compare), and 1-Click Store Extensions render cleanly")

        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'migrate' } })")
        page.wait_for_selector("button.profile-card")
        page.click("button.profile-card")
        page.wait_for_selector("#mig-run")
        assert "App-Bound" in page.content()
        checks.append("overlay: Migration Wizard (<button> profile cards) preview & v20 warning OK")

        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'ram' } })")
        page.wait_for_selector("#ram-trim-all")
        assert "Reclaimed" in page.content()
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'vault' } })")
        page.wait_for_selector("#v-save")
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'history' } })")
        page.wait_for_selector("#hist-search")
        page.wait_for_selector("#hist-clear-arch")
        page.evaluate("window.__velaReceive({ event: 'bookmarks_data', data: { items: [{ id: 'bm-qa-1', title: 'QA Bookmark', url: 'https://example.org', folder_path: 'Saved' }] } })")
        page.wait_for_selector("[data-bm-del='bm-qa-1']")
        assert page.evaluate("() => !document.querySelector('button button')"), "Nested button detected in overlay!"
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'settings' } })")
        page.wait_for_selector(".settings-rail")
        page.wait_for_selector("#set-always-on-top")
        assert page.locator(".settings-cat-btn").count() >= 8, "Expected unified Settings category rail"
        page.wait_for_selector("#set-window-material")
        page.wait_for_selector("#set-url-loc")
        assert page.locator("select").count() == 0, "Found native <select> in Settings!"
        # Custom glass-select dropdown keyboard, Escape & Glass-theme blur tests
        page.evaluate("window.__mockStateCopy.settings.theme = 'glass-dark'; window.__mockStateCopy.settings.window_material = 'mica'; window.__velaReceive({ event: 'state', data: window.__mockStateCopy }); window.__posted = []")
        page.click("#set-window-material")
        page.wait_for_selector(".glass-menu.open")
        menu_blur = page.evaluate("getComputedStyle(document.querySelector('.glass-menu')).backdropFilter")
        assert "blur(" in (menu_blur or ""), f"Expected blur on .glass-menu in mica mode, got {menu_blur!r}"
        page.keyboard.press("ArrowDown")
        page.keyboard.press("Enter")
        page.wait_for_timeout(80)
        assert any(m.get("action") == "set_window_material" for m in page.evaluate("window.__posted")), "glass-select Enter did not post set_window_material"
        assert page.get_attribute("html", "data-material") == "mica-alt"
        page.click("#set-url-loc")
        page.wait_for_selector(".glass-menu.open")
        page.keyboard.press("Escape")
        page.wait_for_timeout(190)
        assert page.locator(".glass-menu.open").count() == 0, "glass-select Escape did not close menu"
        assert page.evaluate("document.activeElement?.id") == "set-url-loc", "glass-select Escape did not restore focus to trigger"
        page.evaluate("window.__mockStateCopy.settings.window_material = 'solid'; window.__velaReceive({ event: 'state', data: window.__mockStateCopy })")
        page.click("#set-url-loc")
        page.wait_for_selector(".glass-menu.open")
        solid_blur = page.evaluate("getComputedStyle(document.querySelector('.glass-menu')).backdropFilter")
        assert (solid_blur or "none") == "none", f"Expected backdrop-filter:none on .glass-menu in solid mode, got {solid_blur!r}"
        page.keyboard.press("Escape")
        page.wait_for_timeout(190)
        page.evaluate("window.__mockStateCopy.settings.theme = 'dust-slant'; window.__mockStateCopy.settings.window_material = 'mica'; window.__velaReceive({ event: 'state', data: window.__mockStateCopy })")
        checks.append("overlay: custom glass-select dropdowns (open, ArrowDown, Enter, Escape, focus restore, solid blur cleared) OK")
        page.wait_for_selector("#set-default-browser")
        page.wait_for_selector("#vb-export-btn")
        page.wait_for_selector("#vb-import-btn")
        page.wait_for_selector("#set-auto-heal")
        page.wait_for_selector("#set-focus-domains")
        page.wait_for_selector("#set-distiller-enabled")
        page.wait_for_selector("#sc-save-btn")
        assert page.is_disabled("#set-distiller-endpoint"), "Distiller endpoint should be disabled when Offline/OFF"
        assert page.locator(".toggle-switch").count() >= 5, "Expected real toggle switches in Settings including MCP"
        page.wait_for_selector("#se-add")
        page.wait_for_selector("#clr-data-btn")
        assert page.locator("#set-default-eng").count() == 0, "Duplicate Browser Core select should be removed"
        page.wait_for_selector("#tc-add")
        page.wait_for_selector("#set-mcp-toggle")
        page.click("#set-mcp-toggle")
        page.wait_for_timeout(60)
        assert "Running" in page.inner_text("#set-mcp-toggle")
        page.click("#set-core-firefox")
        page.wait_for_timeout(60)
        assert page.get_attribute("#set-core-firefox", "aria-pressed") == "true"
        page.click("#set-core-chrome")
        page.wait_for_timeout(60)
        assert page.get_attribute("#set-core-chrome", "aria-pressed") == "true"
        assert "Windows DPAPI" in page.content(), "Expected vault_key_backend in Settings"
        assert page.locator(".ov-tab").count() == 0, f"Expected standalone pages without shared 8-tab bar, got {page.locator('.ov-tab').count()}"
        assert page.locator(".ov-page-crumb").count() == 1, "Expected standalone page crumb header on Settings"
        checks.append("overlay: standalone pages, unified Settings rail, RAM Peak/Reclaimed, Vault, History, Settings (no duplicate Core select, Traffic Control, MCP) OK")

        # Full overlay button sweep across all 13 views + regression checks
        ov_swept = set()
        def ov_click(sel, act=None):
            page.evaluate("window.__posted = []")
            page.locator(sel).first.click()
            page.wait_for_timeout(15)
            ov_swept.add(sel)
            if act:
                assert any(m.get("action") == act for m in page.evaluate("window.__posted")), f"Overlay {sel} did not post {act}"

        # Regression: #home-bm-import partial re-render binding while #home-search is focused
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'home' } })")
        page.focus("#home-search")
        page.evaluate("window.__velaReceive({ event: 'bookmarks_data', data: { items: [] } })")
        page.wait_for_selector("#home-bm-import")
        ov_click("#home-bm-import")
        page.wait_for_selector("#mig-scan")  # must have navigated to migrate view!

        # Home remaining buttons
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'home' } })")
        page.evaluate("window.__velaReceive({ event: 'history_data', data: { items: [{ title: 'Hist', url: 'https://example.org/h', visit_count: 2 }] } })")
        page.evaluate("window.__velaReceive({ event: 'bookmarks_data', data: { items: [{ id: 'b1', title: 'BM', url: 'https://example.org/b', folder_path: 'Root' }] } })")
        page.wait_for_selector("[data-open-url]")
        ov_click("[data-open-url]", "new_tab")
        ov_click("[data-home-tab]", "activate_tab")
        page.fill("#home-search", "rust")
        ov_click("#home-split-search", "split_search")
        page.fill("#home-search", "https://example.org/go")
        ov_click("#home-search-go", "navigate")
        ov_click("#home-dial-add-btn", "new_tab_focus")
        ov_click("#home-core-chip")
        page.wait_for_selector("#set-url-loc")
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'home' } })")
        ov_click("#home-go-import")
        page.wait_for_selector("#mig-scan")
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'home' } })")
        ov_click("#home-go-backup")
        page.wait_for_selector("#vb-export-btn")
        # Home omnibox item click (wait for blurFadeIn so click check sees a stable dropdown)
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'home' } })")
        page.wait_for_timeout(250)
        page.focus("#home-search")
        page.evaluate("window.__velaReceive({ event: 'omnibox_results', data: { results: [{ title: 'Omni', subtitle: 'example.com', url: 'https://example.com', kind: 'tab', tab_id: '' }] } })")
        page.wait_for_selector("#home-omni-drop [data-omni-url]")
        ov_click("#home-omni-drop [data-omni-url]", "navigate")

        # Welcome buttons
        for sel, wait_sel, w_step in [
            ("#w-themes-well", "#ct-save", 0),
            ("#w-ext-well", "#ext-store-chrome-btn", 0),
            ("#w-settings-well", "#set-url-loc", 0),
            ("#w-mig-well", "#mig-scan", 0),
            ("#w-tour-import", "#mig-scan", 6),
            ("#w-launch", "#home-search", 7),
        ]:
            page.evaluate(f"window.__velaReceive({{ event: 'view', data: {{ view: 'welcome', step: {w_step} }} }})")
            page.wait_for_selector(sel)
            ov_click(sel)
            page.wait_for_selector(wait_sel)

        # Tabs view buttons
        page.evaluate("window.__mockStateCopy.snapshots = [{ id: 'sn-1', name: 'Work', tabs: [{ title: 'T', url: 'https://example.com' }] }]; window.__velaReceive({ event: 'state', data: window.__mockStateCopy }); window.__velaReceive({ event: 'view', data: { view: 'tabs' } })")
        page.wait_for_selector("#snap-save-btn")
        page.fill("#pack-path", "C:/Mock/work.vela-pack")
        for sel, act in [
            ("#snap-save-btn", "save_snapshot"),
            ("[data-snap-restore]", "restore_snapshot"),
            ("[data-snap-del]", "delete_snapshot"),
            ("#pack-export-btn", "export_workspace_pack"),
            ("#pack-import-btn", "import_workspace_pack"),
            ("[data-all-tab]", "activate_tab"),
        ]:
            ov_click(sel, act)

        # Downloads view buttons + size_bytes regression check
        page.evaluate("""() => {
          const orig = window.__mockStateCopy.downloads;
          window.__origDownloads = orig;
          window.__mockStateCopy.downloads = [
            { id: 'dl-sized', url: 'https://example.org/v0.3.3.zip', filename: 'v0.3.3.zip', path: 'C:/Downloads/v0.3.3.zip', status: 'completed', size_bytes: 2188707, started_ms: 1700000000000 },
            { id: 'dl-absent', url: 'https://example.org/absent.pdf', filename: 'absent.pdf', path: 'C:/Downloads/absent.pdf', status: 'completed', started_ms: 1700000000001 },
            { id: 'dl-null', url: 'https://example.org/null.pdf', filename: 'null.pdf', path: 'C:/Downloads/null.pdf', status: 'completed', size_bytes: null, started_ms: 1700000000002 },
            { id: 'dl-zero', url: 'https://example.org/zero.pdf', filename: 'zero.pdf', path: 'C:/Downloads/zero.pdf', status: 'completed', size_bytes: 0, started_ms: 1700000000003 },
            { id: 'dl-inflight', url: 'https://example.org/part.zip', filename: 'part.zip', path: 'C:/Downloads/part.zip.download', status: 'downloading', size_bytes: 1024, started_ms: 1700000000004 }
          ];
          window.__velaReceive({ event: 'state', data: window.__mockStateCopy });
          window.__velaReceive({ event: 'view', data: { view: 'downloads' } });
        }""")
        page.wait_for_selector("[data-dl-size]")
        dl_sizes = page.evaluate("[...document.querySelectorAll('[data-dl-size]')].map(el => el.textContent.trim())")
        assert dl_sizes == ["2.09 MB"], f"Expected only ['2.09 MB'] for size_bytes regression check, got {dl_sizes}"
        page.evaluate("() => { window.__mockStateCopy.downloads = window.__origDownloads; window.__velaReceive({ event: 'state', data: window.__mockStateCopy }); window.__velaReceive({ event: 'view', data: { view: 'downloads' } }); }")
        for sel, act in [("[data-dl-open]", "open_download"), ("[data-dl-reveal]", "open_download"), ("#dl-clear", "clear_downloads")]:
            ov_click(sel, act)
        checks.append("downloads: size_bytes displays 2.09 MB when completed and omits absent/null/0/downloading OK")

        # Site Controls view (empty state + populated state)
        page.evaluate("window.__mockStateCopy.active_tab_id = null; window.__velaReceive({ event: 'state', data: window.__mockStateCopy }); window.__velaReceive({ event: 'view', data: { view: 'site' } })")
        ov_click("#site-go-home")
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'site' } })")
        ov_click("#site-open-settings")
        page.evaluate("window.__mockStateCopy.active_tab_id = 'ess-1'; window.__mockStateCopy.site_prefs = [{ host: 'developer.mozilla.org', zoom_pct: 110, dark_page: false, compat_mode: false, cookie_reject: true, zapped_selectors: ['.ad'] }]; window.__velaReceive({ event: 'state', data: window.__mockStateCopy }); window.__velaReceive({ event: 'view', data: { view: 'site' } })")
        page.fill("#site-zap-sel", ".banner")
        for sel, act in [
            ("#site-switch-core", "switch_engine"),
            ("#site-compare-cores", "compare_cores"),
            ("#site-always-ff", "save_domain_route"),
            ("#site-always-chrome", "save_domain_route"),
            ("#site-shield-toggle", "toggle_site_shield"),
            ("#site-cookie-toggle", "update_site_prefs"),
            ("#site-dark-toggle", "update_site_prefs"),
            ("#site-zoom-out", "update_site_prefs"),
            ("#site-zoom-in", "update_site_prefs"),
            ("#site-zoom-reset", "update_site_prefs"),
            ("#site-zap-live", "start_zap_element"),
            ("#site-zap-clear", "update_site_prefs"),
            ("#site-zap-add", "update_site_prefs"),
            ("#site-compat-toggle", "update_site_prefs"),
            ("[data-boost-font='serif']", "update_site_prefs"),
            ("[data-boost-tint='warm']", "update_site_prefs"),
            ("#site-boost-apply", "update_site_prefs"),
            ("#site-boost-reset", "update_site_prefs"),
            ("[data-ram-policy='never_sleep']", "update_site_prefs"),
            ("#site-clear-data", "clear_site_data"),
        ]:
            if sel == "#site-zap-add":
                page.fill("#site-zap-sel", ".banner")
            ov_click(sel, act)

        # Themes view buttons
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'themes' } })")
        ov_click("[data-del-theme]", "delete_custom_theme")
        page.fill("#ct-name", "Audit Theme")
        ov_click("#ct-save", "save_custom_theme")

        # Extensions view buttons
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'extensions' } })")
        page.fill("#ext-store-url", "ublock-origin")
        page.fill("#ext-chrome-path", "C:/Mock/ext")
        page.fill("#ext-ff-path", "C:/Mock/addon.xpi")
        for sel, act in [
            ("#ext-store-chrome-btn", "install_store_extension"),
            ("#ext-store-ff-btn", "install_store_extension"),
            ("[data-curated-store]", "install_store_extension"),
            ("#ext-chrome-btn", "install_chrome_extension"),
            ("#ext-ff-btn", "install_firefox_xpi"),
            ("#us-save-btn", "save_user_script"),
            ("[data-ext-toggle]", "toggle_extension"),
            ("[data-ext-del]", "remove_extension"),
            ("[data-us-toggle]", "toggle_user_script"),
            ("[data-us-del]", "delete_user_script"),
        ]:
            page.evaluate("window.__velaReceive({ event: 'extensions_data', data: { items: [{ id: 'ext-1', name: 'Reader', version: '1.0', browser_engine: 'chrome', source_browser: 'User', enabled: true }] } }); window.__velaReceive({ event: 'user_scripts_data', data: { items: [{ id: 'us-1', name: 'Clean', match_pattern: '*', enabled: true }] } })")
            if sel in ("#ext-store-chrome-btn", "#ext-store-ff-btn"):
                page.fill("#ext-store-url", "ublock-origin")
            elif sel == "#ext-chrome-btn":
                page.fill("#ext-chrome-path", "C:/Mock/ext")
            elif sel == "#ext-ff-btn":
                page.fill("#ext-ff-path", "C:/Mock/addon.xpi")
            ov_click(sel, act)

        # Migrate view buttons
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'migrate' } })")
        page.fill("#mig-custom-path", "C:/Mock/Profile")
        page.fill("#mig-file-path", "C:/Mock/bookmarks.html")
        for sel, act in [
            ("#mig-scan", "migration_detect"),
            ("#mig-undo", "migration_undo"),
            ("#mig-preview-custom", "migration_preview"),
            ("[data-prof]", "migration_preview"),
            ("#mig-run", "migration_run"),
            ("#mig-file-btn", "migration_import_file"),
        ]:
            if sel == "#mig-preview-custom":
                page.fill("#mig-custom-path", "C:/Mock/Profile")
            elif sel == "#mig-file-btn":
                page.fill("#mig-file-path", "C:/Mock/bookmarks.html")
            ov_click(sel, act)

        # RAM view buttons
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'ram' } })")
        for sel, act in [
            ("[data-preset='balanced']", "update_settings"),
            ("#ram-trim-all", "trim_ram"),
            ("#ram-sleep-stale", "sleep_stale_tabs"),
            ("#ram-unload-ff", "unload_firefox"),
            ("[data-ram-switch]", "switch_engine"),
            ("[data-ram-sleep]", "sleep_tab"),
            ("[data-ram-wake]", "activate_tab"),
        ]:
            ov_click(sel, act)

        # Vault view buttons + toast anti-wipe regression
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'vault' } })")
        page.evaluate("window.__velaReceive({ event: 'vault_data', data: { items: [{ id: 'vl-1', origin_url: 'https://example.com', username: 'me@example.com', source_browser: 'Vela' }] } })")
        page.fill("#v-origin", "https://example.org")
        page.fill("#v-user", "u@example.org")
        page.fill("#v-pass", "supersecret")
        page.evaluate("window.__velaReceive({ event: 'toast', data: { message: 'Background toast' } })")
        assert page.input_value("#v-pass") == "supersecret", "Toast wiped active vault password input!"
        for sel, act in [("#v-save", "save_vault_login"), ("[data-vault-copy]", "copy_vault_password"), ("[data-vault-del]", "delete_vault_login")]:
            ov_click(sel, act)

        # History view buttons
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'history' } })")
        page.evaluate("window.__velaReceive({ event: 'archived_data', data: { items: [{ id: 'a-1', title: 'Old', url: 'https://example.org/old', reason: '12h' }] } })")
        page.evaluate("window.__velaReceive({ event: 'bookmarks_data', data: { items: [{ id: 'bm-qa-1', title: 'QA BM', url: 'https://example.org', folder_path: 'Saved' }] } })")
        for sel, act in [("#hist-clear-arch", "clear_archived"), ("[data-arch-restore]", "restore_archived"), ("[data-bm-del]", "delete_bookmark")]:
            ov_click(sel, act)

        # Settings view buttons
        page.evaluate("window.__mockStateCopy.distiller_has_key = true; window.__mockStateCopy.search_engines = [{ id: 'g', name: 'Google', keyword: '@g', url_template: 'https://www.google.com/search?q={q}', is_default: true }, { id: 'ddg', name: 'DDG', keyword: '@ddg', url_template: 'https://duckduckgo.com/?q={q}', is_default: false }]; window.__velaReceive({ event: 'state', data: window.__mockStateCopy }); window.__velaReceive({ event: 'view', data: { view: 'settings' } })")
        page.fill("#tc-pattern", "example.net")
        page.fill("#se-name", "Crates")
        page.fill("#se-kw", "@cr")
        page.fill("#se-tpl", "https://crates.io/search?q={q}")
        for sel, act in [
            ("#set-switch-active-core", "switch_engine"),
            ("#set-default-browser", "register_default_browser"),
            ("#set-update-filters", "update_filter_lists"),
            ("#set-adblock", "toggle_adblock"),
            ("#set-cookie-reject", "update_settings"),
            ("#set-audio", "update_settings"),
            ("#set-auto-heal", "update_settings"),
            ("#set-focus-domains-save", "update_settings"),
            ("#set-focus-enter", "toggle_focus_mode"),
            ("#tc-add", "save_domain_route"),
            ("[data-tc-del]", "delete_domain_route"),
            ("[data-se-default]", "set_default_search_engine"),
            ("[data-se-del]", "delete_search_engine"),
            ("#se-add", "save_search_engine"),
            ("#clr-data-btn", "clear_browsing_data"),
            ("#vb-export-btn", "export_profile_bundle"),
            ("#vb-import-btn", "import_profile_bundle"),
            ("#set-distiller-enabled", "update_settings"),
            ("#set-distiller-save", "update_settings"),
            ("#set-distiller-clear-key", "save_distiller_key"),
            ("#sc-save-btn", "update_settings"),
            ("#sc-reset-btn", "update_settings"),
            ("#set-mcp-copy", "copy_active_url"),
            ("#set-check-updates", "check_for_updates"),
            ("#set-reset-welcome", "reset_onboarding"),
        ]:
            if sel == "#tc-add":
                page.fill("#tc-pattern", "example.net")
            elif sel == "#se-add":
                page.fill("#se-name", "Crates")
                page.fill("#se-kw", "@cr")
                page.fill("#se-tpl", "https://crates.io/search?q={q}")
            ov_click(sel, act)
        ov_click("#set-open-vault")
        page.wait_for_selector("#v-save")
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'settings' } })")
        page.wait_for_selector("#set-open-release")
        ov_click("#set-open-release", "navigate")
        ov_click("#set-open-import")
        page.wait_for_selector("#mig-scan")
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'settings' } })")
        ov_click("#set-open-welcome")
        page.wait_for_selector("#w-tour-next")

        # Parity view buttons
        page.evaluate("window.__mockStateCopy.parity_report = { chrome: { engine: 'chrome', title: 'C', viewport_w: 600, viewport_h: 700, scroll_h: 900, dom_nodes: 42, images_broken: 0, images_total: 1, console_errors: 0 }, firefox: null }; window.__velaReceive({ event: 'state', data: window.__mockStateCopy }); window.__velaReceive({ event: 'view', data: { view: 'parity' } })")
        for sel, act in [("#parity-rerun", "run_parity_check"), ("#parity-save-note", "save_parity_to_note")]:
            ov_click(sel, act)

        # Clean up mock flags & restore dust-slant theme before AntiSlop audit
        page.evaluate("window.__mockStateCopy.active_tab_id = 'ess-1'; window.__mockStateCopy.distiller_has_key = false; window.__mockStateCopy.settings.theme = 'dust-slant'; window.__mockStateCopy.settings.window_material = 'mica'; window.__velaReceive({ event: 'state', data: window.__mockStateCopy })")
        checks.append(f"overlay: full 13-view button sweep ({len(ov_swept)} controls) + #home-bm-import & toast anti-wipe OK")

        # 7. AntiSlop zero-fail gate across all 3 themes (contrast, clipped focus rings, aria-hidden SVGs, labeled controls)
        audit_js = r"""() => {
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
            let stack = [];
            let cur = el;
            while (cur && cur.nodeType === 1) {
              const cs = getComputedStyle(cur);
              const c = parseColor(cs.backgroundColor);
              if (c && c[3] > 0) stack.push(c);
              if (cur.matches('.slant-chip, .slant-btn-primary, .slant-btn-secondary, .ram-trim-btn, .note-chip')) {
                const pcs = getComputedStyle(cur, '::before');
                if (pcs.display !== 'none' && pcs.content !== 'none') {
                  const pb = parseColor(pcs.backgroundColor);
                  if (pb && pb[3] > 0) stack.push(pb);
                }
              }
              cur = cur.parentElement;
            }
            const theme = document.documentElement.getAttribute('data-theme') || '';
            const mat = document.documentElement.getAttribute('data-material') || 'mica';
            const bodyBg = parseColor(getComputedStyle(document.body).backgroundColor);
            let base = (bodyBg && bodyBg[3] > 0.9) ? bodyBg : null;
            if (!base) {
              if (theme === 'glass-light') base = mat === 'solid' ? [243, 244, 246, 1] : [232, 236, 242, 1];
              else if (theme === 'glass-dark') base = mat === 'solid' ? [18, 18, 21, 1] : [28, 28, 34, 1];
              else base = [10, 10, 10, 1];
            }
            let bg = base;
            for (let i = stack.length - 1; i >= 0; i--) bg = blend(stack[i], bg);
            return bg;
          }
          const fails = [];
          const clipped = [];
          const unlabeled = [];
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
            const ownText = Array.from(el.childNodes).filter(n => n.nodeType === 3 && n.textContent.trim()).map(n => n.textContent.trim()).join(' ');
            if (ownText) {
              const fg = parseColor(cs.color);
              if (fg) {
                const bg = effectiveBg(el);
                const effFg = blend([fg[0], fg[1], fg[2], fg[3] * parseFloat(cs.opacity || 1)], bg);
                const ratio = contrast(effFg, bg);
                const size = parseFloat(cs.fontSize);
                const bold = parseInt(cs.fontWeight, 10) >= 700;
                const req = (size >= 24 || (size >= 18.66 && bold)) ? 3.0 : 4.5;
                if (ratio < req) {
                  fails.push({cls: el.className, text: ownText.slice(0, 20), ratio: +ratio.toFixed(2), req});
                }
              }
            }
          }
          return {fails, clipped, unlabeled, svgMissing};
        }"""
        total_selects = 0
        for theme in ("glass-dark", "glass-light", "dust-slant", "night-sky", "warm-paper"):
            page.evaluate("(t) => { window.__mockStateCopy.settings.theme = t; window.__velaReceive({ event: 'state', data: window.__mockStateCopy }); }", theme)
            page.wait_for_timeout(260)
            for view_name in ("home", "welcome", "tabs", "downloads", "site", "migrate", "themes", "extensions", "ram", "vault", "history", "settings", "parity"):
                page.set_viewport_size({"width": 1024, "height": 820})
                page.evaluate("(v) => window.__velaReceive({ event: 'view', data: { view: v } })", view_name)
                page.wait_for_timeout(40)
                sel_count = page.locator("select").count()
                total_selects += sel_count
                assert sel_count == 0, f"Native <select> found ({theme}/{view_name}): {sel_count}"
                if theme.startswith("glass-"):
                    card_blurs = page.evaluate("""() => Array.from(document.querySelectorAll('.card, .stat-card, .home-dial-tile, .all-tab-card')).filter(e => {
                      const bf = getComputedStyle(e).backdropFilter || 'none';
                      return bf !== 'none';
                    }).length""")
                    assert card_blurs == 0, f"Blur dose cap violated on cards ({theme}/{view_name}): {card_blurs}"
                aud = page.evaluate(audit_js)
                bad_ph = page.evaluate("""() => Array.from(document.querySelectorAll('input,textarea')).map(e => e.getAttribute('placeholder') || '').filter(p => /[\t\x08]/.test(p))""")
                assert not bad_ph, f"Corrupted control char in placeholder ({theme}/{view_name}): {bad_ph}"
                assert not aud["fails"], f"Contrast fail ({theme}/{view_name}): {aud['fails'][:4]}"
                assert not aud["clipped"], f"Clipped focus ring ({theme}/{view_name}): {aud['clipped']}"
                assert not aud["unlabeled"], f"Unlabeled control ({theme}/{view_name}): {aud['unlabeled']}"
                assert aud["svgMissing"] == 0, f"SVG missing aria-hidden ({theme}/{view_name}): {aud['svgMissing']}"
        # Verify Site Controls toggle switches never stretch vertically at narrow <=768px width
        page.set_viewport_size({"width": 740, "height": 820})
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'site' } })")
        page.wait_for_timeout(40)
        sw_heights = page.evaluate("Array.from(document.querySelectorAll('.toggle-switch')).map(el => el.getBoundingClientRect().height)")
        assert sw_heights and max(sw_heights) <= 28, f"Stretched toggle-switch at 740px: {sw_heights}"
        page.set_viewport_size({"width": 1024, "height": 820})
        assert page.locator('[data-perm-kind="camera"]').count() == 1
        page.evaluate("() => { window.__mockStateCopy.settings.theme = 'dust-slant'; window.__velaReceive({ event: 'state', data: window.__mockStateCopy }); }")
        checks.append(f"antislop: 0 contrast/focus/a11y/placeholder/blur-cap errors across 5 themes x 13 views, {total_selects} native <select> elements")

        # 8. Apple HIG Mobile (402x874) minimal standalone header, >=44px targets, and 200% zoom reflow on BOTH Home & Welcome
        page.set_viewport_size({"width": 402, "height": 874})
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'home' } })")
        page.wait_for_selector("#home-search")
        page.wait_for_timeout(80)
        ov_mob_home = page.evaluate("document.documentElement.scrollWidth > document.documentElement.clientWidth")
        assert not ov_mob_home, "Horizontal overflow on 402x874 mobile Home viewport"
        page.evaluate("document.documentElement.style.fontSize = '200%'")
        page.wait_for_timeout(60)
        ov_200_home = page.evaluate("document.documentElement.scrollWidth > document.documentElement.clientWidth")
        assert not ov_200_home, "Horizontal overflow at 200% font scale on 402x874 Home"
        page.evaluate("document.documentElement.style.fontSize = ''")

        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'welcome' } })")
        page.wait_for_selector("#w-tour-next")
        page.wait_for_timeout(80)
        ov_mob = page.evaluate("document.documentElement.scrollWidth > document.documentElement.clientWidth")
        assert not ov_mob, "Horizontal overflow on 402x874 mobile viewport"
        hig = page.evaluate("""() => {
          const nav = document.querySelector('.ov-nav');
          const close = document.getElementById('ov-close');
          const tab = document.querySelector('.ov-tab');
          return {
            navH: nav ? nav.getBoundingClientRect().height : 999,
            closeH: close ? close.getBoundingClientRect().height : 0,
            closeW: close ? close.getBoundingClientRect().width : 0,
            tabH: tab ? tab.getBoundingClientRect().height : 0,
          };
        }""")
        assert hig["closeH"] >= 44 and hig["closeW"] >= 44, f"Expected >=44px close target, got {hig}"
        page.click("#ov-close")
        page.wait_for_timeout(40)
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'home' } })")
        page.wait_for_selector(".ov-nav")
        hig_nav = page.evaluate("""() => {
          const nav = document.querySelector('.ov-nav');
          const close = document.getElementById('ov-close');
          const tab = document.querySelector('.ov-tab');
          return {
            navH: nav ? nav.getBoundingClientRect().height : 999,
            closeW: close ? close.getBoundingClientRect().width : 999,
            closeH: close ? close.getBoundingClientRect().height : 0,
            tabH: tab ? tab.getBoundingClientRect().height : 0,
          };
        }""")
        assert hig_nav["navH"] <= 68, f"Expected compact mobile .ov-nav (<=68px), got {hig_nav}"
        assert hig_nav["closeW"] <= 52 and hig_nav["closeH"] >= 44 and page.locator(".ov-tab").count() == 0, f"Expected compact 44px icon close & zero .ov-tab clutter, got {hig_nav}"
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'welcome' } })")
        page.wait_for_selector("#w-tour-next")
        page.evaluate("document.documentElement.style.fontSize = '200%'")
        page.wait_for_timeout(60)
        ov_200 = page.evaluate("document.documentElement.scrollWidth > document.documentElement.clientWidth")
        assert not ov_200, "Horizontal overflow at 200% font scale on 402x874"
        page.evaluate("document.documentElement.style.fontSize = ''")
        page.keyboard.press("Escape")
        page.wait_for_timeout(50)
        assert any(m.get("action") == "close_overlay" for m in page.evaluate("window.__posted"))
        checks.append(f"apple-hig: 402x874 Home+Welcome single-row nav ({hig_nav['navH']:.0f}px), icon close ({hig_nav['closeW']:.0f}px), >=44px targets, 200% zoom reflow & Esc OK")

        # macOS native traffic-light window chrome checks
        mac_state_json = json.dumps({**MOCK_STATE, "os_name": "macOS"})
        page.set_viewport_size({"width": 1024, "height": 38})
        page.goto(f"{base}/topbar.html")
        page.wait_for_selector("#win-close")
        page.wait_for_timeout(30)
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {mac_state_json} }})")
        page.wait_for_timeout(25)
        mac_tb = page.evaluate("""() => {
          const ids = ['#win-min', '#win-max', '#win-close', '.tb-sep.tb-win-ctrl'];
          return {
            os: document.documentElement.dataset.os,
            widths: ids.map((s) => document.querySelector(s)?.getBoundingClientRect().width ?? -1),
          };
        }""")
        assert mac_tb["os"] == "macos", f"Expected data-os=macos on topbar, got {mac_tb}"
        assert all(w == 0 for w in mac_tb["widths"]), f"Expected Windows controls hidden on macOS, got {mac_tb}"

        for sb_w in (256, 200):
            page.set_viewport_size({"width": sb_w, "height": 820})
            page.goto(f"{base}/sidebar.html")
            page.wait_for_selector("#btn-brand-home")
            page.wait_for_timeout(30)
            page.evaluate(f"window.__velaReceive({{ event: 'state', data: {mac_state_json} }})")
            page.wait_for_timeout(25)
            mac_sb = page.evaluate("""() => {
              const strip = document.querySelector('.sb-poster-strip').getBoundingClientRect();
              const brand = document.getElementById('btn-brand-home');
              const brandStyle = getComputedStyle(brand);
              const nav = document.querySelector('.nav-controls').getBoundingClientRect();
              return {
                os: document.documentElement.dataset.os,
                stripH: Math.round(strip.height),
                brandDisplay: brandStyle.display,
                brandW: brand.getBoundingClientRect().width,
                navLeft: nav.left,
                overflow: document.documentElement.scrollWidth > document.documentElement.clientWidth,
              };
            }""")
            assert mac_sb["os"] == "macos", f"Expected data-os=macos on sidebar ({sb_w}px), got {mac_sb}"
            assert mac_sb["stripH"] == 38, f"Expected 38px header strip on macOS sidebar ({sb_w}px), got {mac_sb}"
            assert mac_sb["brandDisplay"] == "none" and mac_sb["brandW"] == 0, f"Expected Vela logo hidden on macOS sidebar ({sb_w}px), got {mac_sb}"
            assert mac_sb["navLeft"] >= 72, f"Expected sidebar controls clear of traffic lights (>=72px) at {sb_w}px, got {mac_sb}"
            assert not mac_sb["overflow"], f"Horizontal overflow on macOS sidebar at {sb_w}px: {mac_sb}"
            page.evaluate("""() => {
              window.__posted = [];
              const el = document.querySelector('.sb-poster-strip');
              el.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0 }));
            }""")
            page.wait_for_timeout(15)
            assert any(m.get("action") == "window_drag" for m in page.evaluate("window.__posted")), f"macOS sidebar strip ({sb_w}px) mousedown did not post window_drag"

        mac_mini_sb_json = json.dumps({**MOCK_STATE, "os_name": "macOS", "sidebar_mini": True})
        page.set_viewport_size({"width": 48, "height": 820})
        page.goto(f"{base}/sidebar.html")
        page.wait_for_selector("#btn-collapse", state="attached")
        page.wait_for_timeout(30)
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {mac_mini_sb_json} }})")
        page.wait_for_timeout(25)
        mac_msb = page.evaluate("""() => {
          const sp = getComputedStyle(document.getElementById('mac-traffic-spacer')).display;
          const strip = getComputedStyle(document.querySelector('.sb-poster-strip')).display;
          return {
            spacerDisplay: sp,
            stripDisplay: strip,
            overflow: document.documentElement.scrollWidth > document.documentElement.clientWidth,
          };
        }""")
        assert mac_msb["spacerDisplay"] == "none" and mac_msb["stripDisplay"] == "none", f"Expected hidden spacer/strip in unified macOS mini rail, got {mac_msb}"
        assert not mac_msb["overflow"], f"Horizontal overflow on macOS mini sidebar (48px): {mac_msb}"

        page.set_viewport_size({"width": 1024, "height": 38})
        page.goto(f"{base}/topbar.html")
        page.wait_for_selector("#tb-sidebar-toggle", state="attached")
        page.wait_for_timeout(25)
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {mac_mini_sb_json} }})")
        page.wait_for_timeout(25)
        mac_tb_mini = page.evaluate("""() => {
          const tb = document.querySelector('.tb-main-row');
          const tog = document.getElementById('tb-sidebar-toggle');
          return {
            collapsed: document.documentElement.getAttribute('data-sb-collapsed'),
            togDisplay: getComputedStyle(tog).display,
            padLeft: parseFloat(getComputedStyle(tb).paddingLeft),
          };
        }""")
        assert mac_tb_mini["collapsed"] == "true" and mac_tb_mini["togDisplay"] != "none" and mac_tb_mini["padLeft"] >= 74, f"macOS unified mini topbar failed: {mac_tb_mini}"
        # Verify Find on Page sits in its own row below .tb-main-row with zero overlap
        page.set_viewport_size({"width": 1024, "height": 74})
        page.evaluate("window.__velaReceive({ event: 'open_find', data: {} })")
        page.wait_for_selector("#tb-find-bar:not(.hidden)")
        find_geom = page.evaluate("""() => {
          const mr = document.querySelector('.tb-main-row').getBoundingClientRect();
          const fb = document.getElementById('tb-find-bar').getBoundingClientRect();
          return { mrBottom: mr.bottom, fbTop: fb.top, fbHeight: fb.height };
        }""")
        assert find_geom["fbHeight"] >= 30 and find_geom["fbTop"] >= find_geom["mrBottom"] - 1, f"Find bar overlaps toolbar row: {find_geom}"
        page.click("#tb-find-close")
        page.set_viewport_size({"width": 1024, "height": 38})
        page.evaluate("window.__posted = []")
        page.click("#tb-sidebar-toggle")
        page.wait_for_timeout(15)
        assert any(m.get("action") == "toggle_sidebar" for m in page.evaluate("window.__posted")), "macOS #tb-sidebar-toggle did not post toggle_sidebar"

        for page_name, ev_name, close_sel, target_name, bar_h in (
            ("peek.html", "peek_info", "#pk-close", "peek", 44),
            ("mini.html", "mini_info", "#mini-close", "mini", 46),
        ):
            page.set_viewport_size({"width": 520, "height": bar_h})
            page.goto(f"{base}/{page_name}")
            page.wait_for_selector(".float-bar")
            page.wait_for_timeout(20)
            info_json = json.dumps({"url": "https://example.com/", "engine": "chrome", "os_name": "macOS", "theme": "dust-slant", "window_material": "solid", "supports_native_glass": False})
            page.evaluate(f"window.__velaReceive({{ event: '{ev_name}', data: {info_json} }})")
            page.wait_for_timeout(20)
            mac_fl = page.evaluate(f"""() => {{
              const bar = document.querySelector('.float-bar');
              const cs = getComputedStyle(bar);
              const closeEl = document.querySelector('{close_sel}');
              return {{
                os: document.documentElement.dataset.os,
                padLeft: parseFloat(cs.paddingLeft),
                closeDisplay: closeEl ? getComputedStyle(closeEl).display : 'missing',
              }};
            }}""")
            assert mac_fl["os"] == "macos" and mac_fl["padLeft"] >= 72 and mac_fl["closeDisplay"] == "none", f"macOS {page_name} chrome check failed: {mac_fl}"
            page.evaluate("""() => {
              window.__posted = [];
              const el = document.querySelector('.float-bar');
              el.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0 }));
            }""")
            page.wait_for_timeout(15)
            assert any(m.get("action") == "window_drag" and m.get("target") == target_name for m in page.evaluate("window.__posted")), f"macOS {page_name} mousedown did not post window_drag target={target_name}"
        checks.append("macos chrome: native traffic-light insets (topbar/256px/200px/48px unified mini/peek/mini), hidden Win controls & drag OK")

        # Interface zoom QA (Settings, Themes, Topbar pill, Command Bar, keyboard shortcuts & macOS 75% compensation)
        page.set_viewport_size({"width": 1024, "height": 820})
        page.goto(f"{base}/overlay.html")
        page.wait_for_selector("#ov-close")
        zoom_state_100 = json.dumps({**MOCK_STATE, "settings": {**MOCK_STATE["settings"], "ui_zoom_pct": 100}})
        zoom_state_75 = json.dumps({**MOCK_STATE, "settings": {**MOCK_STATE["settings"], "ui_zoom_pct": 75}})
        zoom_state_150 = json.dumps({**MOCK_STATE, "settings": {**MOCK_STATE["settings"], "ui_zoom_pct": 150}})
        zoom_state_120 = json.dumps({**MOCK_STATE, "settings": {**MOCK_STATE["settings"], "ui_zoom_pct": 120}})
        page.wait_for_timeout(30)
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {zoom_state_100} }})")
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'settings' } })")
        page.wait_for_selector("#set-ui-zoom-in")
        for sel, key, val in [
            ("#set-ui-zoom-in", "delta", 1),
            ("#set-ui-zoom-out", "delta", -1),
            ("#set-ui-zoom-reset", "reset", True),
        ]:
            page.evaluate("window.__posted = []")
            page.click(sel)
            page.wait_for_timeout(15)
            assert any(m.get("action") == "set_ui_zoom" and m.get(key) == val for m in page.evaluate("window.__posted")), f"Settings {sel} failed"
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {zoom_state_75} }})")
        assert page.is_disabled("#set-ui-zoom-out"), "Expected #set-ui-zoom-out disabled at 75%"
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {zoom_state_150} }})")
        assert page.is_disabled("#set-ui-zoom-in"), "Expected #set-ui-zoom-in disabled at 150%"

        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {zoom_state_100} }})")
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'themes' } })")
        page.wait_for_selector("#th-ui-zoom-in")
        for sel, key, val in [
            ("#th-ui-zoom-in", "delta", 1),
            ("#th-ui-zoom-out", "delta", -1),
            ("#th-ui-zoom-reset", "reset", True),
        ]:
            page.evaluate("window.__posted = []")
            page.click(sel)
            page.wait_for_timeout(15)
            assert any(m.get("action") == "set_ui_zoom" and m.get(key) == val for m in page.evaluate("window.__posted")), f"Themes {sel} failed"

        page.evaluate("window.__posted = []")
        page.keyboard.press("Control+Alt+Equal")
        page.keyboard.press("Control+Alt+Minus")
        page.keyboard.press("Control+Alt+0")
        page.wait_for_timeout(20)
        z_msgs = [m for m in page.evaluate("window.__posted") if m.get("action") == "set_ui_zoom"]
        assert any(m.get("delta") == 1 for m in z_msgs) and any(m.get("delta") == -1 for m in z_msgs) and any(m.get("reset") is True for m in z_msgs), f"Keyboard zoom failed: {z_msgs}"

        page.evaluate("""() => {
            window.__posted = [];
            for (const [key, code] of [["\\u2260", "Equal"], ["\\u2013", "Minus"], ["\\u00ba", "Digit0"]]) {
                window.dispatchEvent(new KeyboardEvent("keydown", { metaKey: true, altKey: true, key, code, bubbles: true, cancelable: true }));
            }
        }""")
        page.wait_for_timeout(20)
        mac_z_msgs = [m for m in page.evaluate("window.__posted") if m.get("action") == "set_ui_zoom"]
        assert any(m.get("delta") == 1 for m in mac_z_msgs) and any(m.get("delta") == -1 for m in mac_z_msgs) and any(m.get("reset") is True for m in mac_z_msgs), f"macOS Option dead-key zoom failed: {mac_z_msgs}"

        page.set_viewport_size({"width": 1024, "height": 38})
        page.goto(f"{base}/topbar.html")
        page.wait_for_selector("#tb-ui-zoom-pill", state="attached")
        page.wait_for_timeout(30)
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {zoom_state_100} }})")
        assert page.evaluate("() => document.getElementById('tb-ui-zoom-pill').classList.contains('hidden')"), "Expected #tb-ui-zoom-pill hidden at 100%"
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {zoom_state_120} }})")
        assert not page.evaluate("() => document.getElementById('tb-ui-zoom-pill').classList.contains('hidden')"), "Expected #tb-ui-zoom-pill visible at 120%"
        assert page.inner_text("#tb-ui-zoom-pill").strip() == "UI 120%"
        page.evaluate("window.__posted = []")
        page.click("#tb-ui-zoom-pill")
        page.wait_for_timeout(15)
        assert any(m.get("action") == "set_ui_zoom" and m.get("reset") is True for m in page.evaluate("window.__posted")), "#tb-ui-zoom-pill did not reset zoom"

        page.set_viewport_size({"width": 900, "height": 38})
        page.wait_for_timeout(20)
        pill_w = page.evaluate("() => document.getElementById('tb-ui-zoom-pill').offsetWidth")
        assert pill_w >= 44, f"Expected #tb-ui-zoom-pill width >= 44px at 900px, got {pill_w}px"

        mac_ov_json = json.dumps({**MOCK_STATE, "os_name": "macOS", "mod_key": "⌘", "supports_native_glass": False, "firefox_available": False})
        page.set_viewport_size({"width": 1024, "height": 820})
        page.goto(f"{base}/overlay.html")
        page.wait_for_selector("#ov-close")
        page.wait_for_timeout(25)
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {mac_ov_json} }})")
        for view_name, check_bad in [
            ("settings", ["Ctrl+Alt", "Windows 11 DWM", "Mica Alt", "Chrome Core"]),
            ("themes", ["Ctrl+Alt", "Win11 DWM", "Mica Alt"]),
            ("extensions", ["WebView2 Chrome Core", "C:\\path", "Install Chrome"]),
        ]:
            page.evaluate(f"window.__velaReceive({{ event: 'view', data: {{ view: '{view_name}' }} }})")
            page.wait_for_timeout(20)
            txt = page.inner_text("#ov")
            if view_name in ("settings", "themes"):
                assert "⌘+⌥+- / + / 0" in txt, f"Expected ⌘+⌥ hint on macOS {view_name}"
            for bad in check_bad:
                assert bad not in txt, f"Found Windows/stale copy leak '{bad}' on macOS {view_name}"
        # Verify v0.3.6 macOS controls: 4 native glass materials, Gecko always enabled (zero Not installed/Rescan), searchable shortcuts + live count, Touch ID vs Passkeys, What's New
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'settings' } })")
        page.wait_for_selector("#set-startup")
        assert not page.is_disabled("#set-core-firefox"), "Expected #set-core-firefox ALWAYS enabled even when firefox_available is False"
        assert page.locator("#set-rescan-ff").count() == 0, "Forbidden #set-rescan-ff must be removed"
        assert page.locator("#set-dock-mode").count() == 0, "Windows-only #set-dock-mode must be hidden on macOS"
        assert page.locator("#set-gecko-window-note").count() == 1, "Expected separate-window note on macOS"
        ov_txt_mac = page.inner_text("#ov")
        for forbidden in ("Firefox Core", "Not installed", "powered by"):
            assert forbidden.lower() not in ov_txt_mac.lower(), f"Forbidden copy {forbidden!r} found on macOS Settings"
        assert "Gecko" in ov_txt_mac and "Uses the Mozilla Firefox browser." in ov_txt_mac
        assert page.locator("#sc-search").count() == 1, "Expected searchable #sc-search in Settings"
        assert page.locator("[data-sc-action]").count() >= 30, "Expected 30+ rebindable shortcuts"
        assert "Passkeys (WebAuthn Platform Authenticator)" in page.inner_text("#ov"), "Expected separate Passkeys row"
        assert "Touch ID / macOS Auth for Vault" in page.inner_text("#ov"), "Expected separate Touch ID / macOS Auth row"
        assert "Scan for New Versions on Launch" in page.inner_text("#ov"), "Expected updated scan toggle label"
        badge_all = page.inner_text("#sc-shown-badge").strip()
        page.fill("#sc-search", "pdf")
        page.wait_for_timeout(20)
        badge_filtered = page.inner_text("#sc-shown-badge").strip()
        assert badge_all != badge_filtered and int(badge_filtered.split()[0]) < int(badge_all.split()[0]), f"Expected dynamic #sc-shown-badge update, got {badge_all!r} -> {badge_filtered!r}"
        page.click("#set-whats-new")
        page.wait_for_selector("#wn-settings")
        assert "what's new in v0.3.6" in page.inner_text("#ov").lower()
        # Windows Settings hides iCloud Sync & Handoff; Welcome shows opt-in Update Notifications
        win_ov_json = json.dumps({**MOCK_STATE, "os_name": "Windows", "mod_key": "Ctrl"})
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {win_ov_json} }})")
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'settings' } })")
        page.wait_for_selector("#set-startup")
        assert "iCloud Sync" not in page.inner_text("#ov"), "iCloud Sync & Handoff must be hidden on Windows"
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'welcome', step: 7 } })")
        page.wait_for_selector("#w-auto-updates")
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'settings' } })")
        page.wait_for_selector("#set-open-vault")
        page.evaluate("window.__posted = []")
        page.click("#set-open-vault")
        page.wait_for_timeout(15)
        assert any(m.get("action") == "sync_overlay_view" and m.get("view") == "vault" for m in page.evaluate("window.__posted")), "Settings Vault link did not post sync_overlay_view"

        page.set_viewport_size({"width": 560, "height": 350})
        page.goto(f"{base}/commandbar.html")
        page.wait_for_selector("#cmd-input")
        page.wait_for_timeout(25)
        assert page.locator(".cmd-item").count() >= 4, f"Expected pre-populated Command Bar items on cold open, got {page.locator('.cmd-item').count()}"
        assert any(m.get("action") == "cmd_ready" for m in page.evaluate("window.__posted")), "Command Bar did not post cmd_ready on startup"
        page.fill("#cmd-input", "> zoom interface")
        page.wait_for_timeout(20)
        assert page.locator(".cmd-item").count() == 3, f"Expected 3 zoom interface actions, got {page.locator('.cmd-item').count()}"
        page.evaluate("window.__posted = []")
        page.locator(".cmd-item").first.click()
        page.wait_for_timeout(15)
        assert any(m.get("action") == "set_ui_zoom" and m.get("delta") == 1 for m in page.evaluate("window.__posted")), "Command bar Zoom Interface In failed"

        mac_75_json = json.dumps({**MOCK_STATE, "os_name": "macOS", "settings": {**MOCK_STATE["settings"], "ui_zoom_pct": 75}})
        page.set_viewport_size({"width": 256, "height": 820})
        page.goto(f"{base}/sidebar.html")
        page.wait_for_selector("#btn-collapse")
        page.wait_for_timeout(30)
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {mac_75_json} }})")
        page.wait_for_timeout(25)
        mac_pad = page.evaluate("() => ({ scale: getComputedStyle(document.documentElement).getPropertyValue('--ui-zoom-scale').trim(), padL: parseFloat(getComputedStyle(document.querySelector('.sb-poster-strip')).paddingLeft) })")
        assert mac_pad["scale"] == "0.75" and mac_pad["padL"] >= 96, f"Expected macOS 75% traffic-light compensation (>=96px CSS), got {mac_pad}"
        # Narrow 200px sidebar must never overlap space label/badge with + Folder button
        page.set_viewport_size({"width": 200, "height": 820})
        page.wait_for_timeout(30)
        ovlp = page.evaluate("""() => {
          const hdr = document.querySelector('.section-header[data-group-drop="pinned"]');
          const lbl = hdr?.querySelector('.inline-icon-label')?.getBoundingClientRect();
          const btn = document.getElementById('btn-add-folder')?.getBoundingClientRect();
          if (!lbl || !btn) return { ok: false, reason: 'missing elements' };
          return { ok: lbl.right <= btn.left + 1, lblRight: lbl.right, btnLeft: btn.left };
        }""")
        assert ovlp["ok"], f"Narrow 200px sidebar label overlaps + Folder: {ovlp}"
        checks.append(f"interface zoom: Settings/Themes steppers + 75%/150% disable + Topbar pill + CmdBar (3) + Ctrl+Alt shortcuts + macOS 75% inset ({mac_pad['padL']:.1f}px) OK")

        # Interactive Welcome Tutorial + Settings search + native Browse pickers QA
        page.set_viewport_size({"width": 1024, "height": 820})
        page.goto(f"{base}/overlay.html")
        page.wait_for_selector("#ov-close")
        page.wait_for_timeout(25)
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {mac_ov_json} }})")
        # 8-step single-screen Welcome flow: Banner > 1 > 2 > 3 > 4 > 5 > 6 > Start (zero-shake pinned Next/Start)
        def assert_welcome_fits(step_lbl):
            dims = page.evaluate("""() => {
              const body = document.querySelector('.ov-body');
              const vp = document.getElementById('welcome-viewport');
              return {
                sh: body ? body.scrollHeight : document.documentElement.scrollHeight,
                vpOverflow: vp ? vp.scrollHeight > vp.clientHeight + 2 : false,
                ov: document.documentElement.scrollWidth > document.documentElement.clientWidth,
                animIn: document.querySelectorAll('.welcome-stage .animate-in').length,
              };
            }""")
            assert dims["sh"] <= 860 and not dims["ov"] and not dims["vpOverflow"] and dims["animIn"] == 0, f"Welcome {step_lbl} layout/anim check failed at 1024x820: {dims}"

        def assert_cta_locked(btn_id, label):
            chk = page.evaluate(f"""() => {{
              const s = document.querySelector('.welcome-stage');
              const b = document.getElementById({json.dumps(btn_id)});
              if (!s || !b) return {{ ok: false, reason: 'missing element' }};
              const r = b.getBoundingClientRect();
              const base = window.__wBaseRect;
              const dx = Math.abs(r.x - base.x);
              const dy = Math.abs(r.y - base.y);
              const dw = Math.abs(r.width - base.width);
              const dh = Math.abs(r.height - base.height);
              return {{ ok: s === window.__wShellRef && dx <= 0.5 && dy <= 0.5 && dw <= 0.5 && dh <= 0.5, sameShell: s === window.__wShellRef, dx, dy, dw, dh, r: r.toJSON(), base }};
            }}""")
            assert chk["ok"], f"Welcome CTA shifted at {label}: {chk}"

        welcome_gecko_mac = {
            **json.loads(mac_ov_json),
            "gecko_setup": {**MOCK_STATE["gecko_setup"], "source": "managed", "download_bytes": 168844096, "installed_bytes": 555721053, "user_removed": False},
        }
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {json.dumps(welcome_gecko_mac)} }})")
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'welcome', step: 0 } })")
        page.wait_for_selector("#w-tour-next")
        page.evaluate("window.__wShellRef = document.querySelector('.welcome-stage'); window.__wBaseRect = document.getElementById('w-tour-next').getBoundingClientRect().toJSON();")
        assert page.inner_text("#w-gecko-size").strip() == "Vela also sets up Gecko (169 MB download, about 556 MB on disk). Uses the Mozilla Firefox browser."
        assert page.locator("#w-launch").count() == 0, "Step 0 must not show #w-launch"
        assert page.locator("[data-tour-dot]").count() == 8, "Expected 8 welcome dots"
        assert_welcome_fits("Banner")
        # Skip guard works on Step 0 without shifting #w-tour-next
        page.click("#w-tour-skip")
        page.wait_for_selector("#w-tour-keep")
        assert "End the quick tour?" in page.inner_text(".tour-confirm")
        assert_cta_locked("w-tour-next", "Step 0 Skip Confirm Open")
        page.click("#w-tour-keep")
        assert page.locator("#w-tour-keep").count() == 0
        assert_cta_locked("w-tour-next", "Step 0 Skip Confirm Closed")
        # Step 1: Two Engines, Zero Bloat
        page.click("#w-tour-next")
        page.wait_for_selector("#w-core-firefox")
        assert "1 of 6" in page.inner_text(".welcome-step-top")
        assert page.locator("#w-launch").count() == 0
        assert not page.is_disabled("#w-core-firefox")
        assert "13.2 4.2" not in page.inner_html("#w-core-firefox")
        assert "169 MB download, about 556 MB on disk" in page.inner_text("#w-gecko-size")
        assert page.evaluate("() => Boolean(document.querySelector('#w-core-chrome svg polygon'))"), "Expected WebKit compass on macOS Step 1"
        assert_welcome_fits("Step 1")
        assert_cta_locked("w-tour-next", "Step 1")
        # Step 2: Find Anything Fast
        page.click("#w-tour-next")
        page.wait_for_selector("#w-try-cmd")
        assert page.locator("#w-try-mini").count() == 1
        assert page.locator("#w-launch").count() == 0
        assert_welcome_fits("Step 2")
        assert_cta_locked("w-tour-next", "Step 2")
        # Step 3: Spaces, Split View & Notes
        page.click("#w-tour-next")
        page.wait_for_selector(".welcome-pillars")
        assert page.locator(".welcome-pillar").count() == 3
        assert page.locator("#w-launch").count() == 0
        assert_welcome_fits("Step 3")
        assert_cta_locked("w-tour-next", "Step 3")
        # Step 4: Privacy Shield & Local Vault
        page.click("#w-tour-next")
        page.wait_for_selector("#w-tour-settings")
        assert page.locator("#w-launch").count() == 0
        assert_welcome_fits("Step 4")
        assert_cta_locked("w-tour-next", "Step 4")
        # Step 5: Pick Your Look & Size (5 themes + zoom stepper + zero-shake slanted buttons across all 5 themes)
        page.click("#w-tour-next")
        page.wait_for_selector("#w-tour-zoom-in")
        assert page.locator("[data-tour-theme]").count() == 5, "Expected 5 theme chips on Step 5"
        assert page.locator("#w-launch").count() == 0
        assert_welcome_fits("Step 5")
        assert_cta_locked("w-tour-next", "Step 5")
        page.wait_for_function("() => document.documentElement.dataset.motionReady === 'true'")
        def measure_step5():
            return page.evaluate("""() => {
              const out = { chips: {}, title: null, cta: null };
              for (const b of document.querySelectorAll('[data-tour-theme]')) {
                const r = b.getBoundingClientRect();
                const ps = getComputedStyle(b, '::before');
                const cs = getComputedStyle(b);
                out.chips[b.dataset.tourTheme] = {
                  x: r.x, y: r.y, w: r.width, h: r.height,
                  clip: ps.clipPath || ps.webkitClipPath || '',
                  bg: ps.backgroundColor,
                  fg: cs.color,
                  active: b.classList.contains('active'),
                };
              }
              const tr = document.querySelector('.welcome-step-title')?.getBoundingClientRect();
              if (tr) out.title = { x: tr.x, y: tr.y, w: tr.width, h: tr.height };
              const cr = document.querySelector('.welcome-nav-cta')?.getBoundingClientRect();
              if (cr) out.cta = { x: cr.x, y: cr.y, w: cr.width, h: cr.height };
              return out;
            }""")
        theme_cycle = ["dust-slant", "glass-dark", "glass-light", "night-sky", "warm-paper", "dust-slant"]
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {json.dumps({**MOCK_STATE, 'settings': {**MOCK_STATE['settings'], 'theme': 'dust-slant'}})} }})")
        page.wait_for_timeout(560)
        base_s5 = measure_step5()
        for th in theme_cycle[1:]:
            page.evaluate(f"window.__velaReceive({{ event: 'state', data: {json.dumps({**MOCK_STATE, 'settings': {**MOCK_STATE['settings'], 'theme': th, 'window_material': 'mica'}})} }})")
            page.wait_for_timeout(560)
            cur_s5 = measure_step5()
            for key, b_rect in base_s5["chips"].items():
                c_rect = cur_s5["chips"][key]
                delta = max(abs(c_rect["x"] - b_rect["x"]), abs(c_rect["y"] - b_rect["y"]), abs(c_rect["w"] - b_rect["w"]), abs(c_rect["h"] - b_rect["h"]))
                assert delta <= 0.5, f"Step 5 chip {key} drifted {delta:.2f}px under {th}: {b_rect} vs {c_rect}"
                assert "polygon(" in c_rect["clip"], f"Step 5 chip {key} lost slant clip-path under {th}: {c_rect['clip']}"
            for nm in ("title", "cta"):
                b_r, c_r = base_s5[nm], cur_s5[nm]
                assert b_r and c_r, f"Missing {nm} on Step 5 under {th}"
                delta = max(abs(c_r["x"] - b_r["x"]), abs(c_r["y"] - b_r["y"]), abs(c_r["w"] - b_r["w"]), abs(c_r["h"] - b_r["h"]))
                assert delta <= 0.5, f"Step 5 {nm} drifted {delta:.2f}px under {th}: {b_r} vs {c_r}"
            if th in ("glass-dark", "glass-light"):
                act_chip = next((v for v in cur_s5["chips"].values() if v["active"]), None)
                assert act_chip, f"No active theme chip on Step 5 under {th}"
                assert act_chip["bg"] == "rgb(255, 75, 10)", f"Expected #ff4b0a active chip under {th}, got {act_chip['bg']}"
                assert act_chip["fg"] == "rgb(10, 10, 10)", f"Expected #0a0a0a active chip text under {th}, got {act_chip['fg']}"
        checks.append("zero-shake Step 5 (#242): all 5 theme chips, title & CTA <=0.5px drift, polygon() slant preserved, #ff4b0a/#0a0a0a active on glass")
        # Step 6: Bring Your Old Browser & Shortcuts
        page.click("#w-tour-next")
        page.wait_for_selector("#w-tour-import")
        assert page.locator(".tour-kbd-grid .tour-kbd-item").count() == 6
        assert page.locator("#w-launch").count() == 0
        assert_welcome_fits("Step 6")
        assert_cta_locked("w-tour-next", "Step 6")
        # Step 7: Start (final page ONLY, exact same pixel rect as Next!)
        page.click("#w-tour-next")
        page.wait_for_selector("#w-launch")
        assert page.locator("#w-launch").count() == 1
        assert page.locator("#w-auto-updates").count() == 1
        assert page.locator("#w-tour-skip").count() == 0, "Expected Skip hidden on Step 7"
        assert_welcome_fits("Start")
        assert_cta_locked("w-launch", "Step 7 Start")
        page.evaluate("window.__posted = []")
        page.click("#w-launch")
        page.wait_for_timeout(15)
        assert any(m.get("action") == "complete_onboarding" for m in page.evaluate("window.__posted"))

        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'settings' } })")
        page.wait_for_selector("#set-search")
        page.fill("#set-search", "zoom")
        page.wait_for_timeout(20)
        vis_rows = page.evaluate("() => [...document.querySelectorAll('.ov-body .data-row')].filter(r => !r.classList.contains('hidden')).map(r => r.innerText)")
        assert any("Interface Zoom" in t for t in vis_rows) and len(vis_rows) <= 5, f"Settings search 'zoom' did not filter cleanly: {len(vis_rows)}"
        page.fill("#set-search", "")
        page.wait_for_timeout(15)
        page.evaluate("window.__posted = []")
        page.click("[data-pick-target='vb-path']")
        page.wait_for_timeout(15)
        assert any(m.get("action") == "pick_file" and m.get("target_id") == "vb-path" for m in page.evaluate("window.__posted")), "Browse button did not post pick_file"

        # Unified Settings Rail QA: General > Themes > Extensions > Memory > Privacy > Back > X
        page.set_viewport_size({"width": 1120, "height": 820})
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'home' } })")
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'settings' } })")
        page.wait_for_selector(".settings-rail")
        assert page.locator("[data-settings-open]").count() == 0, "Found forbidden data-settings-open in Settings rail"
        assert page.locator(".settings-rail-title").count() == 0, "Duplicate .settings-rail-title should be removed"
        assert page.locator(".settings-main h1.ov-title").count() == 0, "Duplicate h1.ov-title Settings heading should be removed"
        assert page.inner_text(".ov-page-crumb").strip() == "Settings", "Expected single Settings crumb"
        assert page.locator(".settings-layout .animate-in").count() == 0, "No full-page animate-in allowed inside Settings layout"
        assert page.locator(".settings-cat-btn").count() == 11, f"Expected 11 rail buttons (8 core + 3 embedded), got {page.locator('.settings-cat-btn').count()}"
        page.evaluate("window.__railRef = document.querySelector('.settings-rail'); window.__railRect = window.__railRef.getBoundingClientRect().toJSON();")
        initial_rail_rect = page.evaluate("window.__railRect")

        def assert_rail_unchanged(step_name):
            chk = page.evaluate("""() => {
              const r = document.querySelector('.settings-rail');
              if (!r) return { ok: false, reason: 'missing rail' };
              const sameNode = r === window.__railRef;
              const rect = r.getBoundingClientRect();
              const prev = window.__railRect;
              const moved = Math.abs(rect.x - prev.x) > 1 || Math.abs(rect.y - prev.y) > 1 || Math.abs(rect.width - prev.width) > 1 || Math.abs(rect.height - prev.height) > 1;
              const act = [...r.querySelectorAll('.settings-cat-btn.active')].map(b => b.dataset.setCat);
              const anim = document.querySelectorAll('.settings-layout .animate-in').length;
              return { ok: sameNode && !moved && act.length === 1 && anim === 0, sameNode, moved, act, anim, rect: rect.toJSON() };
            }""")
            assert chk["ok"], f"Rail changed at {step_name}: {chk} (initial={initial_rail_rect})"
            return chk["act"][0]

        assert assert_rail_unchanged("General") == "set-sec-general"
        # General -> Themes (scroll Themes and verify scroll memory later)
        page.click("[data-set-cat='themes']")
        page.wait_for_selector("#ct-save")
        assert assert_rail_unchanged("Themes") == "themes"
        page.evaluate("document.getElementById('settings-main').scrollTop = 180;")
        # Themes -> Extensions (shows heading immediately even before extensions_data)
        page.click("[data-set-cat='extensions']")
        page.wait_for_selector("#us-save-btn")
        assert assert_rail_unchanged("Extensions") == "extensions"
        # Extensions -> Memory
        page.click("[data-set-cat='ram']")
        page.wait_for_selector("#ram-trim-all")
        assert assert_rail_unchanged("Memory") == "ram"
        # Memory -> Privacy
        page.click("[data-set-cat='set-sec-privacy']")
        page.wait_for_selector("#set-adblock")
        assert assert_rail_unchanged("Privacy") == "set-sec-privacy"
        # Back via #ov-back -> Memory, then host settings_back -> Extensions -> Themes (scroll restored!)
        page.click("#ov-back")
        page.wait_for_selector("#ram-trim-all")
        assert assert_rail_unchanged("Back->Memory") == "ram"
        page.evaluate("window.__velaReceive({ event: 'settings_back', data: {} })")
        page.wait_for_selector("#us-save-btn")
        assert assert_rail_unchanged("Back->Extensions") == "extensions"
        page.click("#ov-back")
        page.wait_for_selector("#ct-save")
        assert assert_rail_unchanged("Back->Themes") == "themes"
        th_scroll = page.evaluate("document.getElementById('settings-main').scrollTop")
        assert th_scroll >= 100, f"Expected Themes scrollTop remembered (>=100), got {th_scroll}"
        # X closes Settings once
        page.evaluate("window.__posted = []")
        page.click("#ov-close")
        page.wait_for_timeout(20)
        close_posts = [m for m in page.evaluate("window.__posted") if m.get("action") == "close_overlay"]
        assert len(close_posts) == 1, f"Expected close_overlay posted once, got {len(close_posts)}"

        # Direct entry points (themes / extensions / ram) all mount unified Settings rail with matching active pill
        for entry_view in ("themes", "extensions", "ram"):
            page.evaluate(f"window.__velaReceive({{ event: 'view', data: {{ view: 'home' }} }})")
            page.evaluate(f"window.__velaReceive({{ event: 'view', data: {{ view: '{entry_view}' }} }})")
            page.wait_for_selector(".settings-rail")
            act = page.evaluate("[...document.querySelectorAll('.settings-cat-btn.active')].map(b => b.dataset.setCat)")
            assert act == [entry_view], f"Direct entry view={entry_view} active pill mismatch: {act}"

        # Unified Settings search finds Themes, Extensions, Memory, Privacy, and macOS Vault Touch ID / Passkeys (and resets scrollTop to 0)
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'settings' } })")
        for term, must_match in [
            ("warm paper", "Warm Paper"),
            ("dark reader", "Dark Reader Boost"),
            ("ultra-low", "Ultra-Low"),
            ("privacy", "HTTPS-First"),
        ]:
            page.fill("#set-search", term)
            page.wait_for_timeout(20)
            vis_text = page.evaluate("() => document.getElementById('settings-pane')?.innerText || ''")
            assert must_match.lower() in vis_text.lower(), f"Settings search {term!r} missed {must_match!r}"
        page.fill("#set-search", "")
        mac_vault_json = json.dumps({**MOCK_STATE, "os_name": "macOS", "mod_key": "⌘", "vault_os_auth_available": True, "vault_os_auth_biometry": "touch_id"})
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {mac_vault_json} }})")
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'settings' } })")
        page.wait_for_selector("#set-sec-vault")
        page.evaluate("document.getElementById('settings-main').scrollTop = 600;")
        for q_term, needle in [("touch id", "Touch ID"), ("passkeys", "Passkeys")]:
            page.evaluate("document.getElementById('settings-main').scrollTop = 500;")
            page.fill("#set-search", q_term)
            page.wait_for_timeout(30)
            sr = page.evaluate("""() => ({
              scrollTop: document.getElementById('settings-main')?.scrollTop ?? -1,
              vaultVisible: !document.getElementById('set-sec-vault')?.classList.contains('hidden'),
              paneText: (document.getElementById('settings-pane')?.textContent || '').toLowerCase()
            })""")
            assert sr["scrollTop"] == 0, f"Settings search {q_term!r} did not reset scrollTop to 0: {sr}"
            assert sr["vaultVisible"] and needle.lower() in sr["paneText"], f"Settings search {q_term!r} failed to show Vault {needle}: {sr}"
        page.fill("#set-search", "")
        checks.append("settings search: Touch ID & Passkeys show Vault card and reset #settings-main.scrollTop to 0")

        # macOS WebKit compass icon & Command Bar formatting / firefox_available=false checks
        def has_chrome_spoke_js(sel):
            return f"() => {{ const el = document.querySelector({json.dumps(sel)}); return el ? Boolean(el.querySelector('svg circle[r=\"2.6\"]')) : true; }}"

        def has_webkit_compass_js(sel):
            return f"() => {{ const el = document.querySelector({json.dumps(sel)}); return el ? Boolean(el.querySelector('svg polygon')) : false; }}"

        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {mac_vault_json} }})")
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'settings' } })")
        page.wait_for_selector("#set-core-chrome")
        assert not page.evaluate(has_chrome_spoke_js("#set-core-chrome")), "Settings #set-core-chrome showed Chrome spoke icon on macOS"
        assert page.evaluate(has_webkit_compass_js("#set-core-chrome")), "Settings #set-core-chrome missing WebKit compass SVG on macOS"

        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'welcome', step: 1 } })")
        page.wait_for_selector("#w-core-chrome")
        assert not page.evaluate(has_chrome_spoke_js("#w-core-chrome")), "Welcome #w-core-chrome showed Chrome spoke icon on macOS"
        assert page.evaluate(has_webkit_compass_js("#w-core-chrome")), "Welcome #w-core-chrome missing WebKit compass SVG on macOS"

        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'home' } })")
        page.wait_for_selector("#home-core-chip")
        assert not page.evaluate(has_chrome_spoke_js("#home-core-chip")), "Home #home-core-chip showed Chrome spoke icon on macOS"
        assert page.evaluate(has_webkit_compass_js("#home-core-chip")), "Home #home-core-chip missing WebKit compass SVG on macOS"

        page.set_viewport_size({"width": 640, "height": 420})
        page.goto(f"{base}/commandbar.html")
        page.wait_for_selector("#cmd-input")
        page.evaluate("""() => {
          document.documentElement.dataset.os = 'macos';
          window.__velaReceive({
            event: 'open',
            data: {
              os_name: 'macOS',
              mod_key: '⌘',
              firefox_available: false,
              theme: 'dust-slant',
              window_material: 'solid',
              results: [
                { kind: 'tab', engine: 'chrome', title: 'MDN Docs', subtitle: 'chrome · https://developer.mozilla.org/', url: 'https://developer.mozilla.org/' },
                { kind: 'tab', engine: 'firefox', title: 'Example Gecko', subtitle: 'firefox · https://example.com/', url: 'https://example.com/' }
              ]
            }
          });
        }""")
        page.wait_for_selector(".cmd-item[data-idx='0']")
        assert not page.evaluate(has_chrome_spoke_js(".cmd-item[data-idx='0']")), "Command Bar showed Chrome spoke icon on macOS"
        assert page.evaluate(has_webkit_compass_js(".cmd-item[data-idx='0']")), "Command Bar missing WebKit compass SVG on macOS"
        first_sub = page.inner_text(".cmd-item[data-idx='0'] .cmd-item-sub")
        assert first_sub.startswith("webkit · "), f"Expected 'webkit · ' subtitle, got {first_sub!r}"
        second_sub = page.inner_text(".cmd-item[data-idx='1'] .cmd-item-sub")
        assert second_sub.startswith("gecko · "), f"Expected 'gecko · ' subtitle, got {second_sub!r}"
        assert "13.2 4.2" not in page.inner_html(".cmd-item[data-idx='1']"), "Old fox-swirl SVG path found in Command Bar Gecko icon"
        page.fill("#cmd-input", ">")
        page.wait_for_timeout(30)
        cmd_titles = page.evaluate("[...document.querySelectorAll('.cmd-item-title')].map(el => el.textContent)")
        assert any("^⌘F" in t for t in cmd_titles), f"Expected F11 mapped to ^⌘F on macOS: {cmd_titles}"
        assert any("⌥⌘I" in t for t in cmd_titles), f"Expected F12 mapped to ⌥⌘I on macOS: {cmd_titles}"
        assert any("⌘+" in t for t in cmd_titles), f"Expected Ctrl+ mapped to ⌘+ on macOS: {cmd_titles}"
        assert any("⌥+" in t for t in cmd_titles), f"Expected Alt+ mapped to ⌥+ on macOS: {cmd_titles}"
        assert any("Compare WebKit vs Gecko Split" in t for t in cmd_titles), f"Expected compare_cores kept visible: {cmd_titles}"
        assert any("Switch Active Tab Core" in t for t in cmd_titles), f"Expected switch_engine kept visible: {cmd_titles}"
        assert any("Split View (WebKit + Gecko)" in t for t in cmd_titles), f"Expected dual-core Split View kept visible: {cmd_titles}"
        checks.append("macos webkit icon & commandbar: compass SVG + webkit/gecko subtitles + ^⌘F/⌥⌘I/⌘+/⌥+ + dual-core actions always visible OK")

        # macOS native-glass (NSVisualEffectView) 4 materials, copy, status pill & contrast check (#251/#264)
        page.set_viewport_size({"width": 1024, "height": 820})
        page.goto(f"{base}/overlay.html")
        page.wait_for_selector("#ov-close")
        mac_ng_json = json.dumps({
            **MOCK_STATE,
            "os_name": "macOS",
            "mod_key": "⌘",
            "supports_native_glass": True,
            "settings": {**MOCK_STATE["settings"], "theme": "glass-dark", "window_material": "acrylic"},
        })
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {mac_ng_json} }})")
        page.wait_for_timeout(560)
        assert page.get_attribute("html", "data-native-glass") == "true", "Expected data-native-glass='true' on macOS native glass"
        expected_mac_mats = ["mica", "mica-alt", "acrylic", "solid"]
        expected_mac_labels = ["Under Window", "Sidebar", "Frosted", "Solid"]
        for view_name in ("themes", "settings"):
            page.evaluate(f"window.__velaReceive({{ event: 'view', data: {{ view: '{view_name}' }} }})")
            page.wait_for_timeout(40)
            ng_txt = page.inner_text("#ov")
            for bad in ("Win11 DWM", "Windows 11 DWM", "Mica Alt", "Mica"):
                assert bad not in ng_txt, f"Windows copy {bad!r} leaked on macOS native glass {view_name}"
            if view_name == "themes":
                assert page.inner_text("#material-status-pill").strip() == "macOS Glass Active", f"Expected 'macOS Glass Active' pill, got {page.inner_text('#material-status-pill')!r}"
                mat_ids = page.evaluate("[...document.querySelectorAll('[data-pick-material]')].map(b => b.dataset.pickMaterial)")
                assert mat_ids == expected_mac_mats, f"Expected 4 native macOS materials on Themes, got {mat_ids}"
                mat_names = page.evaluate("[...document.querySelectorAll('[data-pick-material] strong')].map(el => el.textContent.trim())")
                assert mat_names == expected_mac_labels, f"Expected {expected_mac_labels} on macOS Themes, got {mat_names}"
                assert "native macOS vibrancy" in ng_txt, "Expected macOS vibrancy copy on Themes"
                for mid in expected_mac_mats:
                    page.evaluate("window.__posted = []")
                    page.click(f'[data-pick-material="{mid}"]')
                    page.wait_for_timeout(20)
                    posted = page.evaluate("window.__posted")
                    assert any(m.get("action") == "set_window_material" and m.get("material") == mid for m in posted), f"Clicking macOS material {mid} did not post set_window_material"
                    page.evaluate(f"window.__velaReceive({{ event: 'state', data: {json.dumps({**MOCK_STATE, 'os_name': 'macOS', 'mod_key': '⌘', 'supports_native_glass': True, 'settings': {**MOCK_STATE['settings'], 'theme': 'glass-dark', 'window_material': mid}})} }})")
                    page.wait_for_timeout(30)
                    assert page.get_attribute("html", "data-material") == mid, f"Expected data-material={mid!r} on macOS"
                page.evaluate(f"window.__velaReceive({{ event: 'state', data: {mac_ng_json} }})")
                page.wait_for_timeout(560)
                ng_aud = page.evaluate(audit_js)
                assert not ng_aud["fails"], f"Contrast fail on macOS native glass Themes: {ng_aud['fails'][:5]}"
            else:
                page.click("#set-window-material")
                page.wait_for_timeout(30)
                mat_opts = page.evaluate("[...document.querySelectorAll('.glass-menu [role=\"option\"]')].map(b => b.textContent.trim())")
                assert mat_opts == expected_mac_labels, f"Expected {expected_mac_labels} in macOS Settings, got {mat_opts}"
                page.keyboard.press("Escape")
                assert "native macOS vibrancy" in ng_txt, "Expected macOS vibrancy copy on Settings"
                ng_aud = page.evaluate(audit_js)
                assert not ng_aud["fails"], f"Contrast fail on macOS native glass Settings: {ng_aud['fails'][:5]}"
        checks.append("macos native glass (#251/#264): 4 materials (Under Window/Sidebar/Frosted/Solid), data-material sync, 0 Mica/DWM copy, contrast PASS")

        # macOS-only night-sky native frosted glass check (#256) vs Windows opaque night-sky
        mac_ns_json = json.dumps({
            **MOCK_STATE,
            "os_name": "macOS",
            "mod_key": "⌘",
            "supports_native_glass": True,
            "settings": {**MOCK_STATE["settings"], "theme": "night-sky", "window_material": "acrylic"},
        })
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {mac_ns_json} }})")
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'themes' } })")
        page.wait_for_timeout(560)
        ns_mac = page.evaluate("""() => {
          const pill = document.getElementById('material-status-pill')?.innerText.trim();
          const bodyBg = getComputedStyle(document.body).backgroundColor;
          const shellBg = getComputedStyle(document.querySelector('.ov-shell')).backgroundColor;
          const chips = [...document.querySelectorAll('.slant-chip')].map(el => {
            const r = el.getBoundingClientRect();
            const ps = getComputedStyle(el, '::before');
            return { x: r.x, y: r.y, w: r.width, h: r.height, clip: ps.clipPath || ps.webkitClipPath || '' };
          });
          return { pill, bodyBg, shellBg, chips, txt: document.getElementById('ov').innerText };
        }""")
        assert ns_mac["pill"] == "macOS Glass Active", f"Expected 'macOS Glass Active' on macOS night-sky, got {ns_mac['pill']!r}"
        assert ns_mac["bodyBg"] == "rgba(0, 0, 0, 0)", f"Expected transparent body bg on macOS night-sky, got {ns_mac['bodyBg']}"
        assert ns_mac["shellBg"] == "rgba(0, 0, 0, 0)", f"Expected transparent .ov-shell bg on macOS night-sky, got {ns_mac['shellBg']}"
        assert "Midnight navy frosted glass with native macOS vibrancy" in ns_mac["txt"]
        assert ns_mac["chips"] and all("polygon(" in c["clip"] for c in ns_mac["chips"]), f"Expected polygon() chips on macOS night-sky: {ns_mac['chips']}"
        ns_mac_aud = page.evaluate(audit_js)
        assert not ns_mac_aud["fails"], f"Contrast fail on macOS night-sky native glass Themes: {ns_mac_aud['fails'][:5]}"
        # Switch macOS night-sky to solid and verify zero-shake on slanted chips
        mac_ns_solid = json.dumps({
            **MOCK_STATE,
            "os_name": "macOS",
            "mod_key": "⌘",
            "supports_native_glass": True,
            "settings": {**MOCK_STATE["settings"], "theme": "night-sky", "window_material": "solid"},
        })
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {mac_ns_solid} }})")
        page.wait_for_timeout(560)
        ns_mac_sol = page.evaluate("""() => [...document.querySelectorAll('.slant-chip')].map(el => {
          const r = el.getBoundingClientRect();
          return { x: r.x, y: r.y, w: r.width, h: r.height };
        })""")
        assert len(ns_mac_sol) == len(ns_mac["chips"])
        for a, b in zip(ns_mac["chips"], ns_mac_sol):
            d = max(abs(a["x"] - b["x"]), abs(a["y"] - b["y"]), abs(a["w"] - b["w"]), abs(a["h"] - b["h"]))
            assert d <= 0.5, f"macOS night-sky chip drifted {d:.2f}px on acrylic->solid: {a} vs {b}"
        # Confirm Windows night-sky stays opaque with Solid / Fallback pill (100% untouched)
        win_ns_json = json.dumps({
            **MOCK_STATE,
            "os_name": "Windows",
            "mod_key": "Ctrl",
            "supports_native_glass": True,
            "settings": {**MOCK_STATE["settings"], "theme": "night-sky", "window_material": "mica"},
        })
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {win_ns_json} }})")
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'themes' } })")
        page.wait_for_timeout(560)
        ns_win = page.evaluate("""() => ({
          pill: document.getElementById('material-status-pill')?.innerText.trim(),
          bodyBg: getComputedStyle(document.body).backgroundColor,
          shellBg: getComputedStyle(document.querySelector('.ov-shell')).backgroundColor,
          txt: document.getElementById('ov').innerText,
        })""")
        assert ns_win["pill"] == "Solid / Fallback", f"Expected 'Solid / Fallback' on Windows night-sky, got {ns_win['pill']!r}"
        assert ns_win["bodyBg"] == "rgb(16, 19, 28)", f"Expected opaque #10131c body bg on Windows night-sky, got {ns_win['bodyBg']}"
        assert ns_win["shellBg"] == "rgb(16, 19, 28)", f"Expected opaque #10131c .ov-shell bg on Windows night-sky, got {ns_win['shellBg']}"
        assert "Deep charcoal navy cardstock" in ns_win["txt"]
        checks.append("macos night-sky glass (#256): macOS transparent + 'macOS Glass Active' + polygon() <=0.5px + AA; Windows opaque 'Solid / Fallback'")

        # Task 2 Gecko Pre-Set UI QA: dynamic Welcome line, gecko_preparing states, Settings Remove visibility, Linux hide Docking Mode
        page.set_viewport_size({"width": 1024, "height": 820})
        page.goto(f"{base}/overlay.html")
        page.wait_for_selector("#ov-close")
        # 1) Welcome dynamic two-size line (macOS managed bytes -> 169 MB / 556 MB)
        gecko_mac_managed = {
            **MOCK_STATE, "os_name": "macOS", "mod_key": "⌘", "firefox_available": False,
            "gecko_setup": {**MOCK_STATE["gecko_setup"], "source": "managed", "download_bytes": 168844096, "installed_bytes": 555721053, "user_removed": False, "separate_window_platform": True},
        }
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {json.dumps(gecko_mac_managed)} }})")
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'welcome', step: 1 } })")
        page.wait_for_selector("#w-gecko-size")
        assert page.inner_text("#w-gecko-size").strip() == "Vela also sets up Gecko (169 MB download, about 556 MB on disk). Uses the Mozilla Firefox browser."
        assert not page.is_disabled("#w-core-firefox"), "Welcome Gecko button must always be enabled"
        assert "13.2 4.2" not in page.inner_html("#w-core-firefox"), "Old fox-swirl path found in Welcome Gecko icon"
        # 2) Welcome system source -> 0 MB extra disk space
        gecko_system = {
            **MOCK_STATE, "gecko_setup": {**MOCK_STATE["gecko_setup"], "source": "system", "state": "ready", "version": "139.0"},
        }
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {json.dumps(gecko_system)} }})")
        assert "0 MB extra disk space" in page.inner_text("#w-gecko-size")
        # 3) Welcome user_removed -> no auto-setup claim
        gecko_removed = {
            **MOCK_STATE, "gecko_setup": {**MOCK_STATE["gecko_setup"], "source": "none", "state": "removed", "user_removed": True},
        }
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {json.dumps(gecko_removed)} }})")
        rem_line = page.inner_text("#w-gecko-size")
        assert "on demand" in rem_line and "also sets up" not in rem_line.lower()
        # 4) gecko_preparing: downloading 45% + progressbar
        gp_dl = {
            **MOCK_STATE, "os_name": "macOS", "mod_key": "⌘",
            "gecko_setup": {**MOCK_STATE["gecko_setup"], "state": "downloading", "progress_pct": 45, "downloaded_bytes": 76000000, "download_bytes": 168844096},
        }
        page.evaluate(f"window.__velaReceive({{ event: 'view', data: {{ view: 'gecko_preparing', snapshot: {json.dumps(gp_dl)} }} }})")
        page.wait_for_selector("#gecko-preparing-card")
        assert "Preparing Gecko... 45%" in page.inner_text("#gp-status")
        assert page.get_attribute("[role='progressbar']", "aria-valuenow") == "45"
        # 5) gecko_preparing: paused_metered -> Download anyway posts override_metered: true
        gp_met = {
            **MOCK_STATE, "os_name": "macOS", "mod_key": "⌘",
            "gecko_setup": {**MOCK_STATE["gecko_setup"], "state": "paused_metered", "progress_pct": 12, "download_bytes": 168844096},
        }
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {json.dumps(gp_met)} }})")
        assert "Download anyway" in page.inner_text("#gp-retry")
        page.evaluate("window.__posted = []")
        page.click("#gp-retry")
        page.wait_for_timeout(15)
        assert any(m.get("action") == "gecko_retry_setup" and m.get("override_metered") is True for m in page.evaluate("window.__posted"))
        # 6) gecko_preparing: error -> real error + Retry + Open in WebKit instead
        gp_err = {
            **MOCK_STATE, "os_name": "macOS", "mod_key": "⌘",
            "gecko_setup": {**MOCK_STATE["gecko_setup"], "state": "error", "error_message": "Disk read failed during unpack"},
        }
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {json.dumps(gp_err)} }})")
        assert "Disk read failed during unpack" in page.inner_text("#gp-status")
        page.evaluate("window.__posted = []")
        page.click("#gp-retry")
        page.click("#gp-open-primary")
        page.wait_for_timeout(15)
        gp_msgs = page.evaluate("window.__posted")
        assert any(m.get("action") == "gecko_retry_setup" and m.get("override_metered") is False for m in gp_msgs)
        assert any(m.get("action") == "gecko_open_in_primary" for m in gp_msgs)
        # 6b) gecko_preparing: removed + user_removed -> explicit "Set up Gecko", NO progressbar (#273 P1-1)
        gp_rem = {
            **MOCK_STATE, "os_name": "macOS", "mod_key": "⌘",
            "gecko_setup": {**MOCK_STATE["gecko_setup"], "source": "none", "state": "removed", "user_removed": True, "download_bytes": 168844096},
        }
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {json.dumps(gp_rem)} }})")
        assert page.locator("[role='progressbar']").count() == 0, "Expected no progressbar when Gecko copy removed"
        assert "Set up Gecko" in page.inner_text("#gp-retry"), f"Expected 'Set up Gecko' button, got {page.inner_text('#gp-retry')!r}"
        assert "gecko copy removed" in page.inner_text("#gecko-preparing-card").lower()
        # 7) Settings Remove button: visible for managed, HIDDEN for system and source=none/offline; Set up Gecko shown when removed
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {json.dumps(gecko_mac_managed)} }})")
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'settings' } })")
        page.wait_for_selector("#set-gecko-remove")
        page.evaluate("window.__posted = []")
        page.click("#set-gecko-remove")
        page.wait_for_timeout(15)
        assert any(m.get("action") == "gecko_remove_managed" for m in page.evaluate("window.__posted"))
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {json.dumps(gecko_system)} }})")
        page.wait_for_timeout(20)
        assert page.locator("#set-gecko-remove").count() == 0, "Remove button must be hidden for system Firefox!"
        gecko_none_offline = {
            **MOCK_STATE, "gecko_setup": {**MOCK_STATE["gecko_setup"], "source": "none", "state": "offline", "user_removed": False},
        }
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {json.dumps(gecko_none_offline)} }})")
        page.wait_for_timeout(20)
        assert page.locator("#set-gecko-remove").count() == 0, "Remove button must be hidden when source=none, state=offline!"
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {json.dumps(gp_rem)} }})")
        page.wait_for_timeout(20)
        assert page.locator("#set-gecko-remove").count() == 0, "Remove button must be hidden when state=removed!"
        assert "Set up Gecko" in page.inner_text("#set-gecko-retry"), f"Expected #set-gecko-retry 'Set up Gecko' when removed, got {page.inner_text('#set-gecko-retry')!r}"
        # 7b) peek.js & mini.js render 'gecko' with .pill-tag.firefox when engine='gecko' (#273 P1-2)
        for pg_name, ev_name, bar_sel in [("peek.html", "peek_info", "#peek-bar"), ("mini.html", "mini_info", "#mini-bar")]:
            page.goto(f"{base}/{pg_name}")
            page.wait_for_selector(bar_sel)
            page.evaluate(f"window.__velaReceive({{ event: '{ev_name}', data: {{ url: 'https://example.com/', engine: 'gecko', os_name: 'macOS', theme: 'dust-slant', window_material: 'solid' }} }})")
            page.wait_for_timeout(25)
            pill_el = page.locator(f"{bar_sel} .pill-tag.firefox")
            assert pill_el.count() == 1, f"Expected .pill-tag.firefox on {pg_name} for engine='gecko'"
            assert pill_el.inner_text().strip().lower() == "gecko", f"Expected 'gecko' label on {pg_name}, got {pill_el.inner_text()!r}"
        page.goto(f"{base}/overlay.html")
        page.wait_for_selector("#ov-close")
        # 8) Linux Settings hides Docking Mode (Embed) and shows separate-window note
        gecko_linux = {
            **MOCK_STATE, "os_name": "Linux", "mod_key": "Ctrl",
            "gecko_setup": {**MOCK_STATE["gecko_setup"], "separate_window_platform": True},
        }
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {json.dumps(gecko_linux)} }})")
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'settings' } })")
        page.wait_for_selector("#set-gecko-window-note")
        assert page.locator("#set-dock-mode").count() == 0, "Windows-only #set-dock-mode must be hidden on Linux"
        assert "separate window on Linux" in page.inner_text("#set-gecko-window-note")
        # 9) Settings search 'gecko' matches Browser Core, Routing, Extensions, Memory
        page.fill("#set-search", "gecko")
        page.wait_for_timeout(25)
        g_txt = page.inner_text("#settings-pane").lower()
        for sect in ("browser core", "core traffic control", "extensions", "memory"):
            assert sect in g_txt, f"Settings search 'gecko' missed {sect!r}"
        page.fill("#set-search", "")
        checks.append("gecko pre-set ui: dynamic Welcome sizes (169/556, 0 MB system, removed) + gecko_preparing (downloading/metered/error) + Remove visibility + Linux window note + search OK")

        page.set_viewport_size({"width": 1024, "height": 820})
        page.goto(f"{base}/overlay.html")
        page.wait_for_selector("#ov-close")
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {mac_ov_json} }})")
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'settings' } })")
        page.wait_for_selector(".settings-rail")

        # Desktop: verify #set-search lives inside .settings-sidebar (NOT #settings-main), above General
        page.set_viewport_size({"width": 1120, "height": 820})
        rail_search_chk = page.evaluate("""() => {
          const inp = document.getElementById('set-search');
          const sidebar = document.querySelector('.settings-sidebar');
          const mainEl = document.getElementById('settings-main');
          const generalBtn = document.querySelector("[data-set-cat='set-sec-general']");
          const sr = inp.closest('.settings-rail-search').getBoundingClientRect();
          const gr = generalBtn.getBoundingClientRect();
          const mr = mainEl.getBoundingClientRect();
          return {
            inSidebar: Boolean(sidebar && sidebar.contains(inp)),
            notInMain: Boolean(mainEl && !mainEl.contains(inp)),
            aboveGeneral: sr.bottom <= gr.top + 2,
            leftOfMain: sr.right <= mr.left + 2,
            sr: sr.toJSON(), gr: gr.toJSON(), mr: mr.toJSON()
          };
        }""")
        assert rail_search_chk["inSidebar"] and rail_search_chk["notInMain"] and rail_search_chk["aboveGeneral"] and rail_search_chk["leftOfMain"], f"Settings rail search placement failed: {rail_search_chk}"

        # Scroll-spy: click Shortcuts, wait >200ms guard, scroll back to top, confirm General reactivates
        page.click("[data-set-cat='set-sec-shortcuts']")
        page.wait_for_timeout(250)
        assert "active" in (page.get_attribute("[data-set-cat='set-sec-shortcuts']", "class") or "")
        page.evaluate("() => { const m = document.getElementById('settings-main'); m.scrollTop = 0; m.dispatchEvent(new Event('scroll')); }")
        page.wait_for_timeout(20)
        spy_active = page.evaluate("[...document.querySelectorAll('.settings-cat-btn.active')].map(b => b.dataset.setCat)")
        assert spy_active == ["set-sec-general"], f"Scroll-spy failed to reactivate General at top: {spy_active}"

        # Narrow window (640x820): select Memory at desktop width FIRST, then resize down
        page.click("[data-set-cat='ram']")
        page.wait_for_selector("#ram-trim-all")
        page.set_viewport_size({"width": 640, "height": 820})
        page.wait_for_timeout(80)
        narrow_chk = page.evaluate("""() => {
          const r = document.querySelector('.settings-rail');
          const b = r.querySelector("[data-set-cat='ram']");
          const inp = document.getElementById('set-search');
          const sWrap = inp.closest('.settings-rail-search').getBoundingClientRect();
          const rr = r.getBoundingClientRect();
          const br = b.getBoundingClientRect();
          return {
            dir: getComputedStyle(r).flexDirection,
            visible: br.left >= rr.left - 2 && br.right <= rr.right + 2,
            searchAboveRail: sWrap.height >= 28 && sWrap.bottom <= rr.top + 2,
            noOv: document.documentElement.scrollWidth <= document.documentElement.clientWidth + 1,
            rr, br, sWrap
          };
        }""")
        assert narrow_chk["dir"] == "row" and narrow_chk["visible"] and narrow_chk["searchAboveRail"] and narrow_chk["noOv"], f"Narrow Settings rail check failed: {narrow_chk}"
        page.set_viewport_size({"width": 1024, "height": 820})
        checks.append("settings unified rail: search in left rail + scroll-spy + General>Themes>Extensions>Memory>Privacy>Back>X + rail stability + scroll memory + search + narrow row OK")

        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'home', focus_search: false } })")
        page.wait_for_selector("#home-search")
        page.wait_for_timeout(30)
        focused_id = page.evaluate("() => document.activeElement?.id || ''")
        assert focused_id != "home-search", f"Expected focus_search:false not to steal focus into #home-search, got {focused_id!r}"

        # B-24: Switching spaces while #home-search is focused preserves draft + focus AND updates Space badge/footer
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {json.dumps({**MOCK_STATE, 'active_space_id': 'space-personal'})} }})")
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'home', focus_search: true } })")
        page.wait_for_selector("#home-search")
        page.focus("#home-search")
        page.fill("#home-search", "space draft")
        page.evaluate("() => { const inp = document.getElementById('home-search'); inp.setSelectionRange(6, 11); }")
        assert "Personal" in page.inner_text(".space-badge")
        assert "Default Profile" in page.inner_text(".home-mem-strip")
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {json.dumps({**MOCK_STATE, 'active_space_id': 'space-work'})} }})")
        page.wait_for_timeout(25)
        b24_work = page.evaluate("""() => {
          const inp = document.getElementById('home-search');
          return {
            badge: document.querySelector('.space-badge')?.textContent || '',
            footer: document.querySelector('.home-mem-strip')?.textContent || '',
            val: inp?.value || '',
            focused: document.activeElement?.id === 'home-search',
            selStart: inp?.selectionStart ?? -1,
            selEnd: inp?.selectionEnd ?? -1
          };
        }""")
        assert "Work" in b24_work["badge"] and "Isolated Session" in b24_work["footer"], f"B-24 space switch did not update Home badge/footer: {b24_work}"
        assert b24_work["val"] == "space draft" and b24_work["focused"] and b24_work["selStart"] == 6 and b24_work["selEnd"] == 11, f"B-24 lost draft/focus/selection: {b24_work}"
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {json.dumps({**MOCK_STATE, 'active_space_id': 'space-personal'})} }})")
        page.wait_for_timeout(25)
        b24_back = page.evaluate("() => ({ badge: document.querySelector('.space-badge')?.textContent || '', footer: document.querySelector('.home-mem-strip')?.textContent || '', val: document.getElementById('home-search')?.value || '', focused: document.activeElement?.id === 'home-search' })")
        assert "Personal" in b24_back["badge"] and "Default Profile" in b24_back["footer"] and b24_back["val"] == "space draft" and b24_back["focused"], f"B-24 failed restoring Personal on Home: {b24_back}"
        checks.append("welcome tutorial + zigzag ux: 8-step tour + misclick guard + Settings search + Browse picker + Home no-steal focus + B-24 space switch OK")

        # Windows header alignment: .sb-poster-strip and .topbar-root bottom hairlines + icon vertical centers match at 38px
        win_align_state = json.dumps({**MOCK_STATE, "os_name": "Windows", "mod_key": "Ctrl", "sidebar_mini": False})
        page.set_viewport_size({"width": 256, "height": 820})
        page.goto(f"{base}/sidebar.html")
        page.wait_for_selector(".sb-poster-strip .icon-btn")
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {win_align_state} }})")
        page.wait_for_timeout(25)
        sb_geom = page.evaluate("""() => {
          const strip = document.querySelector('.sb-poster-strip').getBoundingClientRect();
          const btn = document.querySelector('.sb-poster-strip .icon-btn').getBoundingClientRect();
          return { bottom: strip.bottom, iconCenterY: btn.top + btn.height / 2 };
        }""")
        page.set_viewport_size({"width": 900, "height": 38})
        page.goto(f"{base}/topbar.html")
        page.wait_for_selector("#tb-back")
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {win_align_state} }})")
        page.wait_for_timeout(25)
        tb_geom = page.evaluate("""() => {
          const bar = document.querySelector('.topbar-root').getBoundingClientRect();
          const btn = document.getElementById('tb-back').getBoundingClientRect();
          return { bottom: bar.bottom, iconCenterY: btn.top + btn.height / 2 };
        }""")
        assert abs(sb_geom["bottom"] - 38.0) <= 0.5, f"Windows .sb-poster-strip bottom != 38px: {sb_geom}"
        assert abs(tb_geom["bottom"] - 38.0) <= 0.5, f"Windows .topbar-root bottom != 38px: {tb_geom}"
        assert abs(sb_geom["iconCenterY"] - tb_geom["iconCenterY"]) <= 1.0, f"Windows sidebar/topbar icon vertical centers misaligned: sb={sb_geom}, tb={tb_geom}"
        checks.append(f"windows header alignment: sb_bottom={sb_geom['bottom']}px tb_bottom={tb_geom['bottom']}px sb_icon_y={sb_geom['iconCenterY']:.1f}px tb_icon_y={tb_geom['iconCenterY']:.1f}px OK")

        # #235 polish checks: Settings aliases, theme crossfade lifecycle, click wave stability, volcanic-orange Glass tokens
        page.set_viewport_size({"width": 1120, "height": 820})
        page.goto(f"{base}/overlay.html")
        page.wait_for_selector("#ov-close")
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {json.dumps({**MOCK_STATE, 'onboarding_completed': False})} }})")
        # 1) #w-tour-settings routes directly to Privacy with empty #set-search
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'welcome', step: 4 } })")
        page.wait_for_selector("#w-tour-settings")
        page.click("#w-tour-settings")
        page.wait_for_selector(".settings-rail")
        assert page.input_value("#set-search") == "", "Expected empty #set-search after Privacy alias route"
        priv_act = page.evaluate("[...document.querySelectorAll('.settings-cat-btn.active')].map(b => b.dataset.setCat)")
        assert priv_act == ["set-sec-privacy"], f"Expected set-sec-privacy active from #w-tour-settings, got {priv_act}"
        # 2) #home-go-backup routes directly to Vault with empty #set-search
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'home' } })")
        page.wait_for_selector("#home-go-backup")
        page.click("#home-go-backup")
        page.wait_for_selector(".settings-rail")
        assert page.input_value("#set-search") == "", "Expected empty #set-search after Vault alias route"
        vault_act = page.evaluate("[...document.querySelectorAll('.settings-cat-btn.active')].map(b => b.dataset.setCat)")
        assert vault_act == ["set-sec-vault"], f"Expected set-sec-vault active from #home-go-backup, got {vault_act}"
        # 3) Volcanic-orange Dust Slant tokens on both glass-dark and glass-light + data-theme-switching lifecycle
        page.wait_for_function("() => document.documentElement.dataset.motionReady === 'true'")
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {json.dumps({**MOCK_STATE, 'settings': {**MOCK_STATE['settings'], 'theme': 'glass-dark', 'window_material': 'mica'}})} }})")
        gd_chk = page.evaluate("""() => {
          const root = document.documentElement;
          const cs = getComputedStyle(root);
          const btn = document.querySelector('.settings-cat-btn.active');
          const bcs = btn ? getComputedStyle(btn) : null;
          return {
            switching: root.getAttribute('data-theme-switching'),
            primary: cs.getPropertyValue('--action-primary').trim(),
            btnBgDur: bcs ? bcs.transitionDuration : '0s',
            btnBgProp: bcs ? bcs.transitionProperty : '',
          };
        }""")
        assert gd_chk["switching"] == "true", f"Expected data-theme-switching='true' on theme swap: {gd_chk}"
        dur_ms = max((float(x.strip().rstrip('s')) * 1000 if x.strip().endswith('s') and not x.strip().endswith('ms') else float(x.strip().rstrip('ms')) for x in gd_chk["btnBgDur"].split(',') if x.strip()), default=0)
        assert dur_ms >= 300, f"Expected paint transition >= 300ms during theme switch: {gd_chk}"
        assert page.evaluate("""() => { const d = document.createElement('div'); d.style.color = 'var(--action-primary)'; document.body.appendChild(d); const c = getComputedStyle(d).color; d.remove(); return c; }""") == "rgb(255, 75, 10)", "glass-dark --action-primary must be rgb(255, 75, 10)"
        page.wait_for_timeout(560)
        assert page.get_attribute("html", "data-theme-switching") is None, "Expected data-theme-switching cleared after 500ms"
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {json.dumps({**MOCK_STATE, 'settings': {**MOCK_STATE['settings'], 'theme': 'glass-light', 'window_material': 'mica'}})} }})")
        assert page.evaluate("""() => { const d = document.createElement('div'); d.style.color = 'var(--action-primary)'; document.body.appendChild(d); const c = getComputedStyle(d).color; d.remove(); return c; }""") == "rgb(255, 75, 10)", "glass-light --action-primary must be rgb(255, 75, 10)"
        # 4) Click wave spawns & cleans up with <= 0.5px button stability
        page.evaluate("() => { window.__waveBtn = document.querySelector('[data-set-cat=\"set-sec-general\"]'); window.__waveBefore = window.__waveBtn.getBoundingClientRect().toJSON(); }")
        page.click("[data-set-cat='set-sec-general']")
        wave_cnt = page.locator(".vela-click-wave").count()
        assert wave_cnt >= 1, "Expected .vela-click-wave spawned on click"
        page.wait_for_timeout(380)
        assert page.locator(".vela-click-wave").count() == 0, "Expected .vela-click-wave cleaned up after animation"
        wave_delta = page.evaluate("""() => { const a = window.__waveBtn.getBoundingClientRect(); const b = window.__waveBefore; return Math.max(Math.abs(a.x - b.x), Math.abs(a.y - b.y), Math.abs(a.width - b.width), Math.abs(a.height - b.height)); }""")
        assert wave_delta <= 0.5, f"Click wave caused button shift: {wave_delta}px"
        # 5) Settings .toggle-switch (44x24) & .btn-primary <=0.5px drift across dust-slant / glass-dark / glass-light
        def measure_set_controls():
            return page.evaluate("""() => {
              const sw = document.querySelector('.toggle-switch');
              const bp = document.querySelector('#settings-main .btn-primary, .ov-body .btn-primary');
              const sr = sw ? sw.getBoundingClientRect() : null;
              const br = bp ? bp.getBoundingClientRect() : null;
              return {
                sw: sr ? { x: sr.x, y: sr.y, w: sr.width, h: sr.height } : null,
                bp: br ? { x: br.x, y: br.y, w: br.width, h: br.height } : null,
              };
            }""")
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {json.dumps({**MOCK_STATE, 'settings': {**MOCK_STATE['settings'], 'theme': 'dust-slant'}})} }})")
        page.wait_for_timeout(560)
        base_sc = measure_set_controls()
        assert base_sc["sw"] and abs(base_sc["sw"]["w"] - 44) <= 0.5 and abs(base_sc["sw"]["h"] - 24) <= 0.5, f"Expected 44x24 toggle-switch in dust-slant, got {base_sc['sw']}"
        for th in ("glass-dark", "glass-light"):
            page.evaluate(f"window.__velaReceive({{ event: 'state', data: {json.dumps({**MOCK_STATE, 'settings': {**MOCK_STATE['settings'], 'theme': th, 'window_material': 'mica'}})} }})")
            page.wait_for_timeout(560)
            cur_sc = measure_set_controls()
            assert cur_sc["sw"] and abs(cur_sc["sw"]["w"] - 44) <= 0.5 and abs(cur_sc["sw"]["h"] - 24) <= 0.5, f"Expected 44x24 toggle-switch in {th}, got {cur_sc['sw']}"
            sw_d = max(abs(cur_sc["sw"]["x"] - base_sc["sw"]["x"]), abs(cur_sc["sw"]["y"] - base_sc["sw"]["y"]), abs(cur_sc["sw"]["w"] - base_sc["sw"]["w"]), abs(cur_sc["sw"]["h"] - base_sc["sw"]["h"]))
            assert sw_d <= 0.5, f"toggle-switch drifted {sw_d:.2f}px in {th}: {base_sc['sw']} vs {cur_sc['sw']}"
            if base_sc["bp"] and cur_sc["bp"]:
                bp_d = max(abs(cur_sc["bp"]["x"] - base_sc["bp"]["x"]), abs(cur_sc["bp"]["y"] - base_sc["bp"]["y"]), abs(cur_sc["bp"]["w"] - base_sc["bp"]["w"]), abs(cur_sc["bp"]["h"] - base_sc["bp"]["h"]))
                assert bp_d <= 0.5, f".btn-primary drifted {bp_d:.2f}px in {th}: {base_sc['bp']} vs {cur_sc['bp']}"
        checks.append("polish #235/#242: Settings aliases + 420ms theme crossfade + click-wave + 44x24 toggle & .btn-primary <=0.5px drift OK")

        # Step 1B: In-app Scan for Updates + 1-Click Verified Download & Install UI QA
        page.set_viewport_size({"width": 1024, "height": 820})
        page.goto(f"{base}/overlay.html")
        page.wait_for_selector("#ov-close")
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {json.dumps({**MOCK_STATE, 'settings': {**MOCK_STATE['settings'], 'theme': 'dust-slant'}})} }})")
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'welcome', step: 7 } })")
        page.wait_for_selector("#w-auto-updates")
        assert "Scan for New Versions on Launch" in page.inner_text(".welcome-update-card")
        assert "Downloads and installs only when you click Download & Install." in page.inner_text(".welcome-update-card")

        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'settings' } })")
        page.wait_for_selector("#set-sec-about")
        upd_avail = {
            "status": "update_available",
            "current_version": "0.3.6",
            "latest_version": "v0.3.7",
            "release_url": "https://github.com/eugmars825/vela-browser/releases/tag/v0.3.7",
            "asset_name": "vela-browser-v0.3.7-windows-x64.zip",
            "asset_url": "https://github.com/eugmars825/vela-browser/releases/download/v0.3.7/vela-browser-v0.3.7-windows-x64.zip",
            "asset_size": 5242880,
            "checksums_url": "https://github.com/eugmars825/vela-browser/releases/download/v0.3.7/SHA256SUMS.txt",
            "message": "Update available: v0.3.7 (current v0.3.6)",
        }
        page.evaluate(f"window.__velaReceive({{ event: 'update_status', data: {json.dumps(upd_avail)} }})")
        page.wait_for_selector("#set-install-update")
        assert page.inner_text("#set-install-update").strip() == "Download & Install v0.3.7"
        assert "5.00 MB" in page.inner_text("#set-update-status")
        assert "btn-secondary" in (page.get_attribute("#set-open-release", "class") or "")
        page.evaluate("window.__posted = []")
        page.click("#set-install-update")
        page.wait_for_timeout(15)
        assert any(m.get("action") == "download_and_install_update" for m in page.evaluate("window.__posted")), "#set-install-update did not post download_and_install_update"
        page.evaluate("window.__posted = []")
        page.click("#set-open-release")
        page.wait_for_timeout(15)
        assert any(m.get("action") == "navigate" and m.get("url") == upd_avail["release_url"] for m in page.evaluate("window.__posted")), "#set-open-release did not post navigate"

        upd_dl = {
            "state": "downloading",
            "target_version": "v0.3.7",
            "progress_pct": 48,
            "downloaded_bytes": 2516582,
            "total_bytes": 5242880,
            "message": "Downloading Vela v0.3.7...",
            "error_message": None,
        }
        page.evaluate(f"window.__velaReceive({{ event: 'update_install', data: {json.dumps(upd_dl)} }})")
        page.wait_for_selector("#set-update-progress")
        assert page.get_attribute("#set-update-progress", "role") == "progressbar"
        assert page.get_attribute("#set-update-progress", "aria-valuenow") == "48"
        assert "48%" in page.inner_text("#set-sec-about")
        assert "2.40 MB / 5.00 MB" in page.inner_text("#set-sec-about")
        assert page.locator("#set-install-update").count() == 0
        assert page.is_disabled("#set-check-updates")
        page.wait_for_selector("#set-cancel-update")
        page.evaluate("window.__posted = []")
        page.click("#set-cancel-update")
        page.wait_for_timeout(15)
        assert any(m.get("action") == "cancel_update_download" for m in page.evaluate("window.__posted")), "#set-cancel-update did not post cancel_update_download"

        # State survives reopening Settings via state hydration
        page.evaluate(f"window.__velaReceive({{ event: 'state', data: {json.dumps({**MOCK_STATE, 'update_status': upd_avail, 'update_install': upd_dl})} }})")
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'home' } })")
        page.evaluate("window.__velaReceive({ event: 'view', data: { view: 'settings' } })")
        page.wait_for_selector("#set-update-progress")
        assert page.get_attribute("#set-update-progress", "aria-valuenow") == "48"

        # WCAG AA contrast across all 5 themes for downloading state
        for th in ("dust-slant", "glass-dark", "glass-light", "night-sky", "warm-paper"):
            page.evaluate(f"window.__velaReceive({{ event: 'state', data: {json.dumps({**MOCK_STATE, 'update_status': upd_avail, 'update_install': upd_dl, 'settings': {**MOCK_STATE['settings'], 'theme': th}})} }})")
            page.wait_for_timeout(560)
            ua = page.evaluate(audit_js)
            real_fails = [f for f in ua["fails"] if f.get("cls") != "sr-only"]
            assert not real_fails, f"Contrast fail on updater downloading ({th}): {real_fails[:4]}"

        # Error state shows error message, hides progress/cancel, and re-enables Retry Download & Install
        upd_err = {
            "state": "error",
            "target_version": "v0.3.7",
            "progress_pct": 0,
            "downloaded_bytes": 0,
            "total_bytes": 5242880,
            "message": "Update failed.",
            "error_message": "SHA-256 verification failed for vela-browser-v0.3.7-windows-x64.zip",
        }
        page.evaluate(f"window.__velaReceive({{ event: 'update_install', data: {json.dumps(upd_err)} }})")
        page.wait_for_selector("#set-install-update")
        assert "SHA-256 verification failed" in page.inner_text("#set-update-status")
        assert page.locator("#set-update-progress").count() == 0
        assert page.locator("#set-cancel-update").count() == 0
        assert not page.is_disabled("#set-check-updates")
        assert page.inner_text("#set-install-update").strip() == "Retry Download & Install"
        for th in ("dust-slant", "glass-dark", "glass-light", "night-sky", "warm-paper"):
            page.evaluate(f"window.__velaReceive({{ event: 'state', data: {json.dumps({**MOCK_STATE, 'update_status': upd_avail, 'update_install': upd_err, 'settings': {**MOCK_STATE['settings'], 'theme': th}})} }})")
            page.wait_for_timeout(560)
            ua = page.evaluate(audit_js)
            real_fails = [f for f in ua["fails"] if f.get("cls") != "sr-only"]
            assert not real_fails, f"Contrast fail on updater error ({th}): {real_fails[:4]}"
        checks.append("updater Step 1B: scan/install/progress/cancel/error/hydration + WCAG AA across 5 themes OK")

        browser.close()

    httpd.shutdown()

    # Static style hygiene gates (zero inline padding overrides, zero raw hex outside tokens.css, zero float-cta)
    hex_re = re.compile(r"#[0-9a-fA-F]{3,8}\b")
    shell_css = (ROOT / "styles" / "shell.css").read_text(encoding="utf-8")
    css_hex = hex_re.findall(shell_css)
    assert not css_hex, f"Raw hex found in shell.css: {css_hex}"
    assert "float-cta-" not in shell_css, "Stray float-cta class found in shell.css"
    js_pad_hits = []
    js_hex_hits = []
    for js_file in sorted((ROOT / "js").glob("*.js")):
        txt = js_file.read_text(encoding="utf-8")
        if 'style="padding:' in txt:
            js_pad_hits.append(js_file.name)
        found = hex_re.findall(txt)
        if found:
            js_hex_hits.append((js_file.name, found))
    assert not js_pad_hits, f"Inline style='padding:...' found in: {js_pad_hits}"
    assert not js_hex_hits, f"Raw hex found in JS files: {js_hex_hits}"
    checks.append("static hygiene: 0 inline padding overrides, 0 raw hex outside tokens.css, 0 float-cta classes")

    print(f"UI QA checks passed: {len(checks)}")
    for c in checks:
        print("  [PASS]", c)
    if errors:
        print("UI QA ERRORS:", errors)
        sys.exit(1)
    print("UI QA console/page errors: 0")


if __name__ == "__main__":
    main()

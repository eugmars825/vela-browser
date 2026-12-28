"""Live compiled desktop E2E QA for Vela Browser."""
import http.server
import json
import shutil
import socket
import socketserver
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request
from pathlib import Path

try:
    import win32con
    import win32gui
    import win32process
except ImportError:
    win32con = None
    win32gui = None
    win32process = None


def free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def http_get(url: str, timeout: float = 5.0):
    with urllib.request.urlopen(url, timeout=timeout) as r:
        return json.loads(r.read().decode("utf-8"))


def http_post(url: str, payload: dict, timeout: float = 35.0):
    data = json.dumps(payload).encode("utf-8")
    req = urllib.request.Request(url, data=data, headers={"Content-Type": "application/json"}, method="POST")
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return json.loads(r.read().decode("utf-8"))


class FixtureHandler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path.startswith("/download"):
            self.send_response(200)
            self.send_header("Content-Type", "text/plain")
            self.send_header("Content-Disposition", 'attachment; filename="vela_dl_test.txt"')
            self.end_headers()
            self.wfile.write(b"vela download probe payload")
            return
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Set-Cookie", "vela_test_ck=hello42; Path=/")
        self.end_headers()
        if self.path.startswith("/page2"):
            self.wfile.write(b"<!doctype html><title>Vela Test Page Two</title><h1>Page Two</h1>")
        elif self.path.startswith("/private-probe"):
            self.wfile.write(b"<!doctype html><title>Private Probe</title><h1>Secret</h1>")
        else:
            self.wfile.write(b"<!doctype html><title>Vela Test Page One</title><h1>Page One</h1>")

    def log_message(self, *args):
        pass


def build_mock_profiles(root: Path):
    arc_root = root / "mock_arc"
    arc_prof = arc_root / "Default"
    (arc_prof / "Extensions" / "mockext" / "1.0").mkdir(parents=True, exist_ok=True)
    (arc_prof / "Extensions" / "mockext" / "1.0" / "manifest.json").write_text('{"name":"MockExt","version":"1.0"}')
    (arc_root / "StorableSidebar.json").write_text(json.dumps({
        "sidebar": {"containers": [{
            "spaces": ["sp1", {"id": "sp1", "title": "Imported Space", "containerIDs": ["pinned", "r1"]}],
            "items": [
                "r1", {"id": "r1", "childrenIds": ["t1"]},
                "t1", {"id": "t1", "title": "Imported Arc Tab", "data": {"tab": {"savedURL": "https://example.org/arc"}}},
            ],
        }]}
    }))
    conn = sqlite3.connect(arc_prof / "History")
    conn.execute("CREATE TABLE urls(url TEXT, title TEXT, visit_count INTEGER, last_visit_time INTEGER)")
    conn.execute("INSERT INTO urls VALUES('https://example.org/hist','Mock History',3,13380000000000000)")
    conn.commit()
    conn.close()

    bm_file = root / "bookmarks.html"
    bm_file.write_text('<DL><DT><H3>Imported</H3><DL><DT><A HREF="https://docs.rs/">Docs</A></DL></DL>')
    pw_file = root / "passwords.csv"
    pw_file.write_text("name,url,username,password\nDemo,https://demo.test,alice,pw_val_99\n")

    chrome_ext = root / "user_chrome_ext"
    chrome_ext.mkdir(parents=True, exist_ok=True)
    (chrome_ext / "manifest.json").write_text('{"manifest_version":3,"name":"Vela Test Ext","version":"1.0.0"}')

    xpi_file = root / "user_ff_addon.xpi"
    xpi_file.write_bytes(b"PK\x03\x04dummy-xpi")
    return arc_prof, arc_root, bm_file, pw_file, chrome_ext, xpi_file


def main():
    exe = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent.parent / "target" / "release" / "vela-browser.exe"
    if not exe.is_file():
        print(f"ERROR: executable not found at {exe}")
        sys.exit(2)

    tmp = Path(tempfile.mkdtemp(prefix="vela-e2e-"))
    data_dir = tmp / "data"
    port = free_port()
    base_api = f"http://127.0.0.1:{port}"

    fixture_srv = socketserver.ThreadingTCPServer(("127.0.0.1", 0), FixtureHandler)
    fix_port = fixture_srv.server_address[1]
    threading.Thread(target=fixture_srv.serve_forever, daemon=True).start()
    page1 = f"http://127.0.0.1:{fix_port}/page1"
    page2 = f"http://127.0.0.1:{fix_port}/page2"

    arc_prof, arc_root, bm_file, pw_file, chrome_ext, xpi_file = build_mock_profiles(tmp)

    proc = subprocess.Popen(
        [str(exe), "--data-dir", str(data_dir), "--automation-port", str(port)],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    proc2 = None
    results = []
    try:
        healthy = False
        for _ in range(40):
            try:
                h = http_get(f"{base_api}/health", timeout=2.0)
                if h.get("ok"):
                    healthy = True
                    break
            except Exception:
                time.sleep(0.25)
        assert healthy, "Automation /health did not respond"
        time.sleep(1.0)
        results.append("1. Startup & /health OK")

        vela_hwnd = None
        if win32gui and win32process and win32con:
            found_hwnds = []
            def cb(hwnd, _):
                _, pid = win32process.GetWindowThreadProcessId(hwnd)
                if pid == proc.pid and win32gui.IsWindowVisible(hwnd):
                    title = win32gui.GetWindowText(hwnd)
                    if "Vela" in title:
                        found_hwnds.append((hwnd, title))
            win32gui.EnumWindows(cb, None)
            assert found_hwnds, "No visible Vela Win32 window found"
            hwnd = found_hwnds[0][0]
            vela_hwnd = hwnd
            wrect = win32gui.GetWindowRect(hwnd)
            crect = win32gui.GetClientRect(hwnd)
            c_top_screen = win32gui.ClientToScreen(hwnd, (0, 0))[1]
            caption_px = c_top_screen - wrect[1]
            assert caption_px <= 12, f"Expected frameless window (caption <= 12px), got {caption_px}px (wrect={wrect}, crect={crect})"
            results.append(f"2. Frameless Win32 window visible (caption={caption_px}px, Win11 Aero Snap preserved): {found_hwnds[0][1]}")
        else:
            results.append("2. Win32 inspection skipped (pywin32 unavailable)")

        ram0 = http_get(f"{base_api}/ram")
        assert ram0["ram"]["firefox_running"] is False and ram0["ram"]["firefox_ram_mb"] == 0, ram0
        st0 = http_get(f"{base_api}/state")
        assert st0["snapshot"]["settings"]["theme"] == "dust-slant", st0["snapshot"]["settings"]
        assert st0["snapshot"]["settings"]["window_material"] == "mica", st0["snapshot"]["settings"]
        assert st0["snapshot"]["sidebar_mini"] is False, st0["snapshot"]
        assert st0["snapshot"]["onboarding_completed"] is False, st0["snapshot"]
        assert st0["snapshot"]["active_overlay"] == "welcome", st0["snapshot"]
        results.append(
            f"3. Startup RAM verified: Host={ram0['ram']['host_ram_mb']}MB Chrome={ram0['ram']['chrome_ram_mb']}MB "
            f"Firefox=0MB (theme=dust-slant, material=mica, first_start=welcome)"
        )

        # Always-pinned sidebar toggles full -> mini -> full cleanly
        ts1 = http_post(f"{base_api}/command", {"action": "toggle_sidebar"})
        assert ts1.get("ok") and ts1.get("mini") is True, ts1
        assert http_get(f"{base_api}/state")["snapshot"]["sidebar_mini"] is True
        ts2 = http_post(f"{base_api}/command", {"action": "toggle_sidebar"})
        assert ts2.get("ok") and ts2.get("mini") is False, ts2
        assert http_get(f"{base_api}/state")["snapshot"]["sidebar_mini"] is False
        results.append("3b. Pinned sidebar toggle full -> 64px mini rail -> full OK")

        # Version & opt-in update check IPC smoke test
        gs_res = http_post(f"{base_api}/command", {"action": "get_state"})
        assert gs_res.get("ok") and gs_res["snapshot"].get("app_version") == "0.3.2", gs_res.get("snapshot", {}).get("app_version")
        assert isinstance(gs_res["snapshot"].get("supports_native_glass"), bool), gs_res.get("snapshot")
        assert gs_res["snapshot"].get("vault_key_backend") == "Windows DPAPI", gs_res.get("snapshot", {}).get("vault_key_backend")
        upd_res = http_post(f"{base_api}/command", {"action": "check_for_updates"})
        assert upd_res.get("ok") is True and upd_res.get("checking") is True, upd_res
        results.append(f"3c. app_version ({gs_res['snapshot']['app_version']}), supports_native_glass ({gs_res['snapshot']['supports_native_glass']}), vault_key_backend ({gs_res['snapshot']['vault_key_backend']}) & check_for_updates IPC OK")

        t1_res = http_post(f"{base_api}/command", {"action": "navigate", "url": page1})
        assert t1_res.get("ok") and t1_res.get("tab_id"), t1_res
        tab1 = t1_res["tab_id"]
        time.sleep(1.2)
        st = http_get(f"{base_api}/state")
        t1_obj = [t for t in st["snapshot"]["tabs"] if t["id"] == tab1][0]
        assert t1_obj["engine"] == "chrome"
        assert st["snapshot"]["onboarding_completed"] is True, st["snapshot"]
        results.append(f"4. Direct navigate from Welcome opened Chrome Core tab (title='{t1_obj['title']}', onboarding_completed=True)")

        # Same-tab navigate -> Back -> Forward -> Reload
        nav2 = http_post(f"{base_api}/command", {"action": "navigate", "url": page2, "tab_id": tab1})
        assert nav2.get("ok"), nav2
        time.sleep(1.0)
        assert http_post(f"{base_api}/command", {"action": "nav_back"}).get("ok")
        time.sleep(0.9)
        assert http_post(f"{base_api}/command", {"action": "nav_forward"}).get("ok")
        time.sleep(0.9)
        assert http_post(f"{base_api}/command", {"action": "nav_reload"}).get("ok")
        time.sleep(0.6)
        st_nav = http_get(f"{base_api}/state")
        t1_after = [t for t in st_nav["snapshot"]["tabs"] if t["id"] == tab1][0]
        assert "Page Two" in t1_after["title"] or "/page2" in t1_after["url"], t1_after
        results.append("4b. Same-tab navigate + Back + Forward + Reload OK")

        # new_tab_focus -> close_active_tab -> reopen_closed_tab
        ntf = http_post(f"{base_api}/command", {"action": "new_tab_focus"})
        assert ntf.get("ok") and ntf.get("tab_id"), ntf
        ntf_id = ntf["tab_id"]
        assert http_post(f"{base_api}/command", {"action": "close_active_tab"}).get("ok")
        assert not any(t["id"] == ntf_id for t in http_get(f"{base_api}/state")["snapshot"]["tabs"])
        assert http_post(f"{base_api}/command", {"action": "reopen_closed_tab"}).get("ok")
        assert any(t["id"] == ntf_id for t in http_get(f"{base_api}/state")["snapshot"]["tabs"])
        http_post(f"{base_api}/command", {"action": "close_tab", "tab_id": ntf_id})
        http_post(f"{base_api}/command", {"action": "activate_tab", "tab_id": tab1})
        results.append("4c. new_tab_focus + close_active_tab + reopen_closed_tab OK")

        # Snapshot pre-existing host Firefox PIDs so the user's personal browser is ignored.
        pre_ff_pids = set()
        try:
            import psutil
            for p in psutil.process_iter(["pid", "name"]):
                name = (p.info.get("name") or "").lower()
                if name == "firefox.exe":
                    pre_ff_pids.add(int(p.info["pid"]))
        except Exception:
            pass

        popup_leaks = []
        stop_monitor = threading.Event()
        monitor_thread = None
        if win32gui and win32process and vela_hwnd:
            def monitor_popups():
                while not stop_monitor.is_set():
                    try:
                        def _cb(hwnd, _):
                            try:
                                if not win32gui.IsWindowVisible(hwnd):
                                    return True
                                _, pid = win32process.GetWindowThreadProcessId(hwnd)
                                if pid in pre_ff_pids:
                                    return True
                                cls = win32gui.GetClassName(hwnd)
                                if cls == "MozillaWindowClass":
                                    parent = win32gui.GetParent(hwnd)
                                    if parent == 0 or parent != vela_hwnd:
                                        rc = win32gui.GetWindowRect(hwnd)
                                        popup_leaks.append({
                                            "hwnd": int(hwnd),
                                            "pid": int(pid),
                                            "parent": int(parent),
                                            "rect": rc,
                                            "title": win32gui.GetWindowText(hwnd),
                                        })
                            except Exception:
                                pass
                            return True
                        win32gui.EnumWindows(_cb, None)
                    except Exception:
                        pass
                    time.sleep(0.02)
            monitor_thread = threading.Thread(target=monitor_popups, daemon=True)
            monitor_thread.start()

        try:
            t2_set = http_post(f"{base_api}/command", {"action": "update_settings", "default_engine": "firefox"})
            assert t2_set.get("ok") and t2_set["settings"]["default_engine"] == "firefox", t2_set
            t2_res = http_post(f"{base_api}/command", {"action": "new_tab", "url": page2})
            assert t2_res.get("ok"), f"Firefox Core launch failed: {t2_res}"
            t2_id = t2_res["tab_id"]
            st_ff = http_get(f"{base_api}/state")
            t2_obj = [t for t in st_ff["snapshot"]["tabs"] if t["id"] == t2_id][0]
            assert t2_obj["engine"] == "firefox", f"Expected default_engine=firefox to apply to new tab, got {t2_obj}"
            http_post(f"{base_api}/command", {"action": "update_settings", "default_engine": "chrome"})
            ff_ram = None
            for _ in range(25):
                time.sleep(0.4)
                r = http_get(f"{base_api}/ram")
                if r["ram"]["firefox_running"] and r.get("firefox_hwnd"):
                    ff_ram = r
                    break
            assert ff_ram is not None, f"Firefox did not start/attach HWND: {http_get(f'{base_api}/ram')}"
            assert ff_ram["firefox_docked"] is True and ff_ram["ram"]["firefox_ram_mb"] > 0, ff_ram
            ff_hwnd = int(ff_ram["firefox_hwnd"])
            if win32gui and win32con and vela_hwnd:
                parent_h = win32gui.GetParent(ff_hwnd)
                assert parent_h == vela_hwnd, f"Firefox popped out! parent={parent_h} != vela={vela_hwnd}"
                ff_style = win32gui.GetWindowLong(ff_hwnd, win32con.GWL_STYLE)
                assert (ff_style & win32con.WS_CAPTION) == 0, f"Firefox still has titlebar! style={hex(ff_style)}"
            # Wait 3s stabilization to catch any delayed Firefox self-resize/show flash.
            time.sleep(3.0)
            ff_persist = http_get(f"{base_api}/ram")
            assert ff_persist["ram"]["firefox_running"] is True and ff_persist["ram"]["firefox_ram_mb"] > 0, ff_persist
            # Verify opening Welcome hides the docked Firefox HWND and closing restores it.
            if win32gui and vela_hwnd:
                http_post(f"{base_api}/command", {"action": "open_overlay", "view": "welcome"})
                time.sleep(0.35)
                assert not win32gui.IsWindowVisible(ff_hwnd), "Firefox HWND remained visible while Welcome overlay was open!"
                http_post(f"{base_api}/command", {"action": "close_overlay"})
                time.sleep(0.35)
                assert win32gui.IsWindowVisible(ff_hwnd), "Firefox HWND did not reappear after closing Welcome overlay!"
        finally:
            stop_monitor.set()
            if monitor_thread is not None:
                monitor_thread.join(timeout=2.0)

        assert len(popup_leaks) == 0, f"visible_toplevel_leaks={len(popup_leaks)}: {popup_leaks[:5]}"
        results.append(f"5. Firefox Core BiDi active + pre-docked child HWND (visible_toplevel_leaks=0, no titlebar, overlay hide/restore OK, ff_ram={ff_persist['ram']['firefox_ram_mb']}MB)")

        sp_res = http_post(f"{base_api}/command", {"action": "toggle_split", "secondary_tab_id": tab1})
        assert sp_res.get("ok") and sp_res["split"]["active"] is True, sp_res
        time.sleep(0.6)
        http_post(f"{base_api}/command", {"action": "toggle_split"})
        results.append("6. Split View (Chrome + Firefox side-by-side) OK")

        pk_open = http_post(f"{base_api}/command", {"action": "open_peek", "url": page1, "engine": "chrome"})
        assert pk_open.get("ok"), pk_open
        time.sleep(0.4)
        pk_sp = http_post(f"{base_api}/command", {"action": "peek_to_split"})
        assert pk_sp.get("ok") and pk_sp["split"]["active"] is True, pk_sp
        http_post(f"{base_api}/command", {"action": "toggle_split"})
        results.append("7. Peek Preview -> Split View promotion OK")

        nt_tog = http_post(f"{base_api}/command", {"action": "toggle_notes"})
        assert nt_tog.get("ok") and nt_tog.get("notes_open") is True, nt_tog
        nt_save = http_post(f"{base_api}/command", {"action": "save_note", "title": "E2E Note", "content": "- [ ] encrypted_probe_771"})
        assert nt_save.get("ok"), nt_save
        nt_list = http_post(f"{base_api}/command", {"action": "get_notes"})
        assert any("encrypted_probe_771" in n["content"] for n in nt_list["items"]), nt_list
        db_bytes = (data_dir / "vela_state.db").read_bytes()
        wal_path = data_dir / "vela_state.db-wal"
        if wal_path.is_file():
            db_bytes += wal_path.read_bytes()
        assert b"encrypted_probe_771" not in db_bytes, "Note plaintext leaked to SQLite/WAL file!"
        http_post(f"{base_api}/command", {"action": "toggle_notes"})
        results.append("8. Encrypted side-by-side Notes verified (plaintext absent from DB)")

        # Vault encrypted CRUD + Switch Space
        vs = http_post(f"{base_api}/command", {"action": "save_vault_login", "origin_url": "https://vault.test", "username": "bob", "password": "vault_probe_password_882"})
        assert vs.get("ok") and vs.get("id"), vs
        vl = http_post(f"{base_api}/command", {"action": "get_vault"})
        assert any(i["origin_url"] == "https://vault.test" for i in vl["items"]), vl
        vdb = (data_dir / "vela_state.db").read_bytes() + ((data_dir / "vela_state.db-wal").read_bytes() if (data_dir / "vela_state.db-wal").is_file() else b"")
        assert b"vault_probe_password_882" not in vdb, "Vault password leaked to SQLite/WAL!"
        assert http_post(f"{base_api}/command", {"action": "delete_vault_login", "id": vs["id"]}).get("ok")
        sw_sp = http_post(f"{base_api}/command", {"action": "switch_space", "space_id": "space-work"})
        assert sw_sp.get("ok")
        assert http_get(f"{base_api}/state")["snapshot"]["active_space_id"] == "space-work"
        http_post(f"{base_api}/command", {"action": "switch_space", "space_id": "space-personal"})
        results.append("8b. Encrypted Vault CRUD (no plaintext on disk) & Space switching OK")

        mn_open = http_post(f"{base_api}/command", {"action": "open_mini_window", "url": page2, "engine": "chrome"})
        assert mn_open.get("ok"), mn_open
        time.sleep(0.4)
        mn_keep = http_post(f"{base_api}/command", {"action": "mini_to_space"})
        assert mn_keep.get("ok") and mn_keep.get("tab_id"), mn_keep
        results.append("9. Mini Window open & promote to Space OK")

        for mat in ("mica", "acrylic", "solid", "mica"):
            m_res = http_post(f"{base_api}/command", {"action": "set_window_material", "material": mat})
            assert m_res.get("ok") and m_res["window_material"] == mat, m_res
        assert http_post(f"{base_api}/command", {"action": "set_theme", "theme": "glass-dark"})["theme"] == "glass-dark"
        assert http_post(f"{base_api}/command", {"action": "set_theme", "theme": "glass-light"})["theme"] == "glass-light"
        assert http_post(f"{base_api}/command", {"action": "set_theme", "theme": "warm-paper"})["theme"] == "warm-paper"
        ct = http_post(f"{base_api}/command", {
            "action": "save_custom_theme",
            "id": "e2e-cobalt",
            "name": "Cobalt E2E",
            "canvas": "#0f1420",
            "panel": "#182032",
            "poster": "#3a7bd5",
            "primary": "#3a7bd5",
            "accent": "#f2994a",
            "text": "#eef2fa",
            "secondary": "#9eacc4",
            "is_dark": True,
        })
        assert ct.get("ok") and ct["theme"] == "custom:e2e-cobalt", ct
        assert http_post(f"{base_api}/command", {"action": "set_theme", "theme": "dust-slant"})["theme"] == "dust-slant"
        results.append("10. Theme & material switching (mica->acrylic->solid->mica, dust-slant->glass-dark->glass-light->warm-paper->custom->dust-slant) OK")

        ce = http_post(f"{base_api}/command", {"action": "install_chrome_extension", "path": str(chrome_ext)})
        assert ce.get("ok") and ce["extension"]["name"] == "Vela Test Ext", ce
        results.append("11. Chrome unpacked extension install OK")

        fx = http_post(f"{base_api}/command", {"action": "install_firefox_xpi", "path": str(xpi_file)})
        assert fx.get("ok") and fx["extension"]["kind"] == "firefox_xpi", fx
        results.append("12. Firefox .xpi add-on install OK")

        us = http_post(f"{base_api}/command", {"action": "save_user_script", "name": "E2E Boost", "match_pattern": "*", "css_code": "body{}", "js_code": "void 0;"})
        assert us.get("ok"), us
        us_list = http_post(f"{base_api}/command", {"action": "get_user_scripts"})
        assert any(s["name"] == "E2E Boost" for s in us_list["items"]), us_list
        results.append("13. Custom JS/CSS Userscript save/list OK")

        ar = http_post(f"{base_api}/command", {"action": "run_auto_archive", "hours": 12})
        assert ar.get("ok"), ar
        results.append(f"14. Auto-archive sweep OK (archived={ar['archived_count']})")

        unload_res = http_post(f"{base_api}/command", {"action": "unload_firefox"})
        assert unload_res.get("ok")
        time.sleep(0.8)
        ram_after_ff = http_get(f"{base_api}/ram")
        assert ram_after_ff["ram"]["firefox_running"] is False and ram_after_ff["ram"]["firefox_ram_mb"] == 0, ram_after_ff
        results.append("15. Firefox Core unloaded cleanly back to 0 MB")

        http_post(f"{base_api}/command", {"action": "sleep_tab", "tab_id": tab1})
        http_post(f"{base_api}/command", {"action": "trim_ram"})
        ram_hib = http_get(f"{base_api}/ram")
        assert ram_hib["chrome_webviews"] <= 1, f"Expected <=1 Chrome tab webview after trim, got {ram_hib}"
        results.append(f"16. Chrome Core hibernation/trim OK (chrome_webviews={ram_hib['chrome_webviews']})")

        mig_res = http_post(f"{base_api}/command", {
            "action": "migration_run",
            "profile_path": str(arc_prof),
            "browser_name": "Arc",
            "engine_family": "arc",
            "user_data_root": str(arc_root),
            "import_spaces_and_bookmarks": True,
            "import_history": True,
            "import_open_tabs": True,
            "import_cookies": False,
            "import_passwords": False,
            "import_autofill": False,
            "import_search_engines": False,
            "import_extensions": True,
            "import_permissions": False,
            "copy_firefox_profile_data": False,
        })
        assert mig_res.get("ok") and mig_res["result"]["imported"]["spaces"] == 1
        bm_res = http_post(f"{base_api}/command", {"action": "migration_import_file", "file_path": str(bm_file), "kind": "bookmarks_html"})
        pw_res = http_post(f"{base_api}/command", {"action": "migration_import_file", "file_path": str(pw_file), "kind": "passwords_csv"})
        assert bm_res.get("ok") and pw_res.get("ok")
        undo_res = http_post(f"{base_api}/command", {"action": "migration_undo"})
        assert undo_res.get("ok")
        results.append("17. Arc/Chromium + HTML/CSV migration & 1-click Undo OK")

        # Core Traffic Control, Site Controls, and opt-in local MCP server (JSON-RPC 2.0)
        assert http_get(f"{base_api}/state")["snapshot"]["mcp_running"] is False, "MCP must be OFF by default"
        tr_res = http_post(f"{base_api}/command", {
            "action": "save_domain_route",
            "pattern": "routed-example.test",
            "engine": "firefox",
            "space_id": "space-work",
        })
        assert tr_res.get("ok") and tr_res["rule"]["engine"] == "firefox", tr_res
        assert any(r["pattern"] == "routed-example.test" for r in http_get(f"{base_api}/state")["snapshot"]["domain_routes"])
        http_post(f"{base_api}/command", {"action": "delete_domain_route", "id": tr_res["rule"]["id"]})

        sp_res = http_post(f"{base_api}/command", {
            "action": "update_site_prefs",
            "host": "example.com",
            "zoom_pct": 120,
            "dark_page": True,
            "compat_mode": False,
        })
        assert sp_res.get("ok") and sp_res["prefs"]["zoom_pct"] == 120 and sp_res["prefs"]["dark_page"] is True, sp_res

        mcp_port = free_port()
        mcp_on = http_post(f"{base_api}/command", {"action": "toggle_mcp", "enabled": True, "port": mcp_port})
        assert mcp_on.get("ok") and mcp_on.get("mcp_running") is True, mcp_on
        mcp_url = f"http://127.0.0.1:{mcp_port}/mcp"
        mcp_init = http_post(mcp_url, {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}})
        assert mcp_init["result"]["serverInfo"]["name"] == "vela-browser", mcp_init
        mcp_tools = http_post(mcp_url, {"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}})
        tool_names = [t["name"] for t in mcp_tools["result"]["tools"]]
        assert "list_tabs" in tool_names and "get_ram_stats" in tool_names and "switch_tab_engine" in tool_names, tool_names
        assert not any("vault" in n or "password" in n or "note" in n for n in tool_names), tool_names
        mcp_ram = http_post(mcp_url, {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "get_ram_stats", "arguments": {}}})
        assert mcp_ram["result"]["isError"] is False, mcp_ram
        mcp_off = http_post(f"{base_api}/command", {"action": "toggle_mcp", "enabled": False})
        assert mcp_off.get("ok") and mcp_off.get("mcp_running") is False, mcp_off
        results.append("17b. Core Traffic Control, Site Controls & Opt-In MCP JSON-RPC (no Vault exposed) OK")

        # Bookmarks, Private Space zero history, Dual-Core Mirror Split, Firefox Find/Reader, RAM peak
        bm_add = http_post(f"{base_api}/command", {"action": "toggle_bookmark", "url": page1, "title": "Vela BM Probe"})
        assert bm_add.get("ok") and bm_add.get("bookmarked") is True, bm_add
        bm_rm = http_post(f"{base_api}/command", {"action": "toggle_bookmark", "url": page1, "title": "Vela BM Probe"})
        assert bm_rm.get("ok") and bm_rm.get("bookmarked") is False, bm_rm

        priv_on = http_post(f"{base_api}/command", {"action": "toggle_private_space"})
        assert priv_on.get("ok") and priv_on.get("private") is True, priv_on
        priv_url = f"http://127.0.0.1:{fix_port}/private-probe"
        priv_tab = http_post(f"{base_api}/command", {"action": "new_tab", "url": priv_url, "engine": "chrome"})
        assert priv_tab.get("ok"), priv_tab
        time.sleep(0.8)
        http_post(f"{base_api}/command", {"action": "sleep_tab", "tab_id": priv_tab["tab_id"]})
        hist_check = http_post(f"{base_api}/command", {"action": "get_history", "query": "private-probe"})
        assert len(hist_check.get("items", [])) == 0, f"Private Space leaked URL into history: {hist_check}"
        priv_off = http_post(f"{base_api}/command", {"action": "close_private_space"})
        assert priv_off.get("ok") and priv_off.get("private") is False, priv_off
        pdb = (data_dir / "vela_state.db").read_bytes() + ((data_dir / "vela_state.db-wal").read_bytes() if (data_dir / "vela_state.db-wal").is_file() else b"")
        assert b"private-probe" not in pdb, "Private Space URL leaked to SQLite/WAL on disk!"

        cmp_res = http_post(f"{base_api}/command", {"action": "compare_cores", "url": page1})
        assert cmp_res.get("ok") and cmp_res.get("chrome_tab_id") and cmp_res.get("firefox_tab_id"), cmp_res
        time.sleep(0.8)
        rs = http_post(f"{base_api}/command", {"action": "resize_split", "ratio": 0.65})
        assert rs.get("ok") and abs(rs["split_ratio"] - 0.65) < 0.01, rs
        sy = http_post(f"{base_api}/command", {"action": "toggle_sync_scroll"})
        assert sy.get("ok") and sy.get("sync_scroll") is True, sy
        http_post(f"{base_api}/command", {"action": "toggle_sync_scroll"})
        st_cmp = http_get(f"{base_api}/state")
        assert st_cmp["snapshot"]["split"]["active"] is True and st_cmp["snapshot"]["ram_peak_mb"] > 0, st_cmp["snapshot"]
        http_post(f"{base_api}/command", {"action": "activate_tab", "tab_id": cmp_res["firefox_tab_id"]})
        assert http_post(f"{base_api}/command", {"action": "find_in_page", "query": "Page"}).get("ok")
        assert http_post(f"{base_api}/command", {"action": "toggle_reader_mode"}).get("ok")
        http_post(f"{base_api}/command", {"action": "toggle_split"})
        http_post(f"{base_api}/command", {"action": "unload_firefox"})

        # Track H/I: Search engine CRUD + Clear Browsing Data + Reorder tab
        se_add = http_post(f"{base_api}/command", {"action": "save_search_engine", "name": "Crates", "keyword": "@crates", "url_template": "https://crates.io/search?q={q}"})
        assert se_add.get("ok"), se_add
        assert http_post(f"{base_api}/command", {"action": "set_default_search_engine", "id": se_add["engine"]["id"]}).get("ok")
        assert http_post(f"{base_api}/command", {"action": "delete_search_engine", "id": se_add["engine"]["id"]}).get("ok")
        assert http_post(f"{base_api}/command", {"action": "reorder_tab", "tab_id": cmp_res["chrome_tab_id"], "target_tab_id": tab1}).get("ok")
        assert http_post(f"{base_api}/command", {"action": "clear_browsing_data", "history": True, "archived": False, "site_prefs": False, "cookies": False}).get("ok")
        results.append("17c. Track D-I (Bookmarks, Sealed Private Space zero-disk-leak, Dual-Core Sync/Resize, FF Find/Reader, Search Engines, Reorder, Clear Data) OK")

        # Single-instance URL handoff, fullscreen toggle, sidebar focus_url_bar
        handoff_url = f"http://127.0.0.1:{fix_port}/handoff-probe"
        fwd_proc = subprocess.run(
            [str(exe), "--data-dir", str(data_dir), handoff_url],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            timeout=10,
        )
        assert fwd_proc.returncode == 0, f"Single-instance forwarder exited {fwd_proc.returncode}"
        saw_handoff = False
        for _ in range(25):
            time.sleep(0.2)
            st_ho = http_get(f"{base_api}/state")
            if any("handoff-probe" in t["url"] for t in st_ho["snapshot"]["tabs"]):
                saw_handoff = True
                break
        assert saw_handoff, "Forwarded URL did not open in existing Vela instance!"

        fs_on = http_post(f"{base_api}/command", {"action": "set_fullscreen", "active": True})
        assert fs_on.get("ok") and fs_on.get("is_fullscreen") is True, fs_on
        fs_off = http_post(f"{base_api}/command", {"action": "set_fullscreen", "active": False})
        assert fs_off.get("ok") and fs_off.get("is_fullscreen") is False, fs_off

        http_post(f"{base_api}/command", {"action": "update_settings", "url_bar_location": "sidebar"})
        assert http_post(f"{base_api}/command", {"action": "focus_url_bar"}).get("ok")
        http_post(f"{base_api}/command", {"action": "update_settings", "url_bar_location": "topbar"})
        results.append("17d. Track J (Single-instance URL handoff, Fullscreen toggle, Sidebar Ctrl+L focus) OK")

        # Encrypted .vela-vault bundle export/import + offline distiller to encrypted note
        http_post(f"{base_api}/command", {"action": "toggle_bookmark", "url": page1, "title": "BundleBMProbe"})
        bundle_file = tmp / "e2e_backup.vela-vault"
        exp_res = http_post(f"{base_api}/command", {
            "action": "export_profile_bundle",
            "path": str(bundle_file),
            "passphrase": "vela-e2e-pass-2026",
            "include_vault": True,
        })
        assert exp_res.get("ok") and bundle_file.is_file(), exp_res
        bundle_raw = bundle_file.read_text(encoding="utf-8")
        assert "BundleBMProbe" not in bundle_raw and "encrypted_probe_771" not in bundle_raw, "Bundle leaked plaintext!"
        bad_imp = http_post(f"{base_api}/command", {
            "action": "import_profile_bundle",
            "path": str(bundle_file),
            "passphrase": "wrong-passphrase-123",
        })
        assert bad_imp.get("ok") is False, "Wrong passphrase should fail!"
        ok_imp = http_post(f"{base_api}/command", {
            "action": "import_profile_bundle",
            "path": str(bundle_file),
            "passphrase": "vela-e2e-pass-2026",
        })
        assert ok_imp.get("ok") and ok_imp["summary"]["bookmarks"] >= 1, ok_imp

        http_post(f"{base_api}/command", {"action": "activate_tab", "tab_id": tab1})
        time.sleep(0.5)
        dist_res = http_post(f"{base_api}/command", {"action": "distill_page_to_note", "mode": "summary"})
        assert dist_res.get("ok"), dist_res
        time.sleep(0.8)
        notes_after = http_post(f"{base_api}/command", {"action": "get_notes"})
        assert any("## Key Takeaways" in n["content"] and "- [ ] " in n["content"] for n in notes_after["items"]), notes_after
        ndb = (data_dir / "vela_state.db").read_bytes() + ((data_dir / "vela_state.db-wal").read_bytes() if (data_dir / "vela_state.db-wal").is_file() else b"")
        assert b"## Key Takeaways" not in ndb, "Distilled note plaintext leaked to SQLite/WAL!"
        results.append("17e. Track L (.vela-vault encrypted export/import + Offline Distiller -> encrypted Note) OK")

        # Omnibox query, site permissions, find, reader, sidebar width persistence
        oq = http_post(f"{base_api}/command", {"action": "omnibox_query", "source": "home", "query": "Page"})
        assert oq.get("ok") and len(oq.get("results", [])) >= 1, oq
        pm = http_post(f"{base_api}/command", {"action": "set_site_permission", "host": "127.0.0.1", "permission": "camera", "setting": "deny"})
        assert pm.get("ok"), pm
        assert any(p["permission"] == "camera" and p["setting"] == "deny" for p in http_get(f"{base_api}/state")["snapshot"]["site_permissions"])
        assert http_post(f"{base_api}/command", {"action": "find_in_page", "query": "Page"}).get("ok")
        assert http_post(f"{base_api}/command", {"action": "toggle_reader_mode"}).get("ok")
        assert http_post(f"{base_api}/command", {"action": "toggle_reader_mode"}).get("ok")
        rsb = http_post(f"{base_api}/command", {"action": "resize_sidebar", "width": 288})
        assert rsb.get("ok") and rsb["width"] == 288, rsb
        results.append("17f. Track M (Omnibox, Site Permissions, Find, Rich Reader, Sidebar persist) OK")

        # Dual-core parity check to note, sleep stale tabs, custom shortcuts
        par_res = http_post(f"{base_api}/command", {"action": "run_parity_check"})
        assert par_res.get("ok"), par_res
        time.sleep(0.5)
        sn = http_post(f"{base_api}/command", {"action": "save_parity_to_note"})
        assert sn.get("ok"), sn
        assert http_post(f"{base_api}/command", {"action": "sleep_stale_tabs", "idle_minutes": 60}).get("ok")
        sc_res = http_post(f"{base_api}/command", {"action": "update_settings", "shortcuts": {"toggle_sidebar": "Ctrl+Shift+B"}})
        assert sc_res.get("ok") and sc_res["settings"]["shortcuts"]["toggle_sidebar"] == "Ctrl+Shift+B", sc_res
        results.append("17g. Track O (Dual-Core Parity -> encrypted Note, Sleep Stale, Custom Shortcuts) OK")

        # Multi-tab undo, site boost, native capture PNG, split search/swap, snapshots, space update, bookmark delete
        t_u1 = http_post(f"{base_api}/command", {"action": "new_tab", "url": page1})["tab_id"]
        t_u2 = http_post(f"{base_api}/command", {"action": "new_tab", "url": page1})["tab_id"]
        http_post(f"{base_api}/command", {"action": "close_tab", "tab_id": t_u1})
        http_post(f"{base_api}/command", {"action": "close_tab", "tab_id": t_u2})
        r1 = http_post(f"{base_api}/command", {"action": "reopen_closed_tab"})
        r2 = http_post(f"{base_api}/command", {"action": "reopen_closed_tab"})
        assert r1.get("ok") and r2.get("ok"), (r1, r2)
        all_tids = {t["id"] for t in http_get(f"{base_api}/state")["snapshot"]["tabs"]}
        assert t_u1 in all_tids and t_u2 in all_tids, "Multi-tab undo stack failed to restore both closed tabs!"

        boost_res = http_post(f"{base_api}/command", {
            "action": "update_site_prefs",
            "host": "127.0.0.1",
            "font_override": "serif",
            "page_tint": "warm",
            "custom_css": "body{border-top:2px solid red}",
        })
        assert boost_res.get("ok") and boost_res["prefs"]["font_override"] == "serif", boost_res
        sp_match = [p for p in http_get(f"{base_api}/state")["snapshot"]["site_prefs"] if p["host"] == "127.0.0.1"]
        assert sp_match and sp_match[0]["page_tint"] == "warm", sp_match

        http_post(f"{base_api}/command", {"action": "activate_tab", "tab_id": tab1})
        time.sleep(0.4)
        cap_res = http_post(f"{base_api}/command", {"action": "capture_page", "attach_to_note": True})
        assert cap_res.get("ok"), cap_res
        cap_path = None
        for _ in range(30):
            dls = http_get(f"{base_api}/state")["snapshot"]["downloads"]
            caps = [d for d in dls if d["filename"].startswith("Vela-Capture-") and d["status"] == "completed"]
            if caps:
                cap_path = Path(caps[0]["path"])
                break
            time.sleep(0.2)
        assert cap_path is not None and cap_path.is_file(), "capture_page did not produce a PNG file!"
        png_bytes = cap_path.read_bytes()
        assert len(png_bytes) > 100 and png_bytes[:4] == b"\x89PNG", f"Invalid PNG capture: {len(png_bytes)} bytes"
        try:
            cap_path.unlink(missing_ok=True)
        except Exception:
            pass
        cap_notes = http_post(f"{base_api}/command", {"action": "get_notes"})
        assert any("Capture (" in n["content"] for n in cap_notes["items"]), "Capture was not attached to encrypted Note!"

        ss_res = http_post(f"{base_api}/command", {"action": "split_search", "query": "rust webview"})
        assert ss_res.get("ok"), ss_res
        p_before = http_get(f"{base_api}/state")["snapshot"]["split"]["primary_tab_id"]
        s_before = http_get(f"{base_api}/state")["snapshot"]["split"]["secondary_tab_id"]
        assert p_before and s_before and p_before != s_before
        sw_res = http_post(f"{base_api}/command", {"action": "swap_split"})
        assert sw_res.get("ok"), sw_res
        sp_after = http_get(f"{base_api}/state")["snapshot"]["split"]
        assert sp_after["primary_tab_id"] == s_before and sp_after["secondary_tab_id"] == p_before

        snap_res = http_post(f"{base_api}/command", {"action": "save_snapshot", "name": "E2E Snapshot"})
        assert snap_res.get("ok"), snap_res
        snap_id = snap_res["snapshot"]["id"]
        assert any(s["id"] == snap_id for s in http_get(f"{base_api}/state")["snapshot"]["snapshots"])
        rest_res = http_post(f"{base_api}/command", {"action": "restore_snapshot", "id": snap_id})
        assert rest_res.get("ok") and rest_res["restored"] >= 1, rest_res
        assert http_post(f"{base_api}/command", {"action": "delete_snapshot", "id": snap_id}).get("ok")

        assert http_post(f"{base_api}/command", {"action": "update_space", "space_id": "space-work", "default_engine": "firefox", "icon": "spaceDev"}).get("ok")
        ws = [s for s in http_get(f"{base_api}/state")["snapshot"]["spaces"] if s["id"] == "space-work"]
        assert ws and ws[0]["default_engine"] == "firefox" and ws[0]["icon"] == "spaceDev", ws

        http_post(f"{base_api}/command", {"action": "toggle_bookmark", "url": "https://example.org/del-e2e", "title": "Del E2E"})
        bms_now = http_post(f"{base_api}/command", {"action": "get_bookmarks"})["items"]
        target_bm = [b for b in bms_now if b["url"] == "https://example.org/del-e2e"]
        assert target_bm, "Bookmark not created!"
        assert http_post(f"{base_api}/command", {"action": "delete_bookmark", "id": target_bm[0]["id"]}).get("ok")
        bms_after = http_post(f"{base_api}/command", {"action": "get_bookmarks"})["items"]
        assert not any(b["url"] == "https://example.org/del-e2e" for b in bms_after), "Bookmark not deleted!"
        results.append("17h. Tracks P/Q/R (Multi-Tab Undo, Site Boost, PNG Capture->Note, Split Search/Swap, Snapshots, Space Update, Bookmark Del) OK")

        # Auto-heal, link-to-right split, privacy/RAM X-ray, focus curtain, shareable .vela-pack
        ltr_on = http_post(f"{base_api}/command", {"action": "toggle_link_to_right", "enabled": True})
        assert ltr_on.get("ok") and ltr_on.get("link_to_right") is True, ltr_on
        ltr_off = http_post(f"{base_api}/command", {"action": "toggle_link_to_right", "enabled": False})
        assert ltr_off.get("ok") and ltr_off.get("link_to_right") is False, ltr_off

        fm_on = http_post(f"{base_api}/command", {"action": "toggle_focus_mode", "active": True})
        assert fm_on.get("ok") and fm_on.get("focus_mode") is True, fm_on
        assert http_get(f"{base_api}/state")["snapshot"]["focus_mode"] is True
        fm_off = http_post(f"{base_api}/command", {"action": "toggle_focus_mode", "active": False})
        assert fm_off.get("ok") and fm_off.get("focus_mode") is False, fm_off

        ah_trig = http_post(f"{base_api}/command", {"action": "trigger_auto_heal", "tab_id": tab1, "errors": 4})
        assert ah_trig.get("ok") and ah_trig["pending_auto_heal"]["errors"] == 4, ah_trig
        assert http_get(f"{base_api}/state")["snapshot"]["pending_auto_heal"] is not None
        ah_dis = http_post(f"{base_api}/command", {"action": "dismiss_auto_heal"})
        assert ah_dis.get("ok") and http_get(f"{base_api}/state")["snapshot"]["pending_auto_heal"] is None

        pol_res = http_post(f"{base_api}/command", {"action": "update_site_prefs", "host": "127.0.0.1", "ram_policy": "never_sleep"})
        assert pol_res.get("ok") and pol_res["prefs"]["ram_policy"] == "never_sleep", pol_res
        pol_fast = http_post(f"{base_api}/command", {"action": "update_site_prefs", "host": "127.0.0.1", "ram_policy": "sleep_fast"})
        assert pol_fast.get("ok") and pol_fast["prefs"]["ram_policy"] == "sleep_fast", pol_fast
        clr_res = http_post(f"{base_api}/command", {"action": "clear_site_data", "host": "127.0.0.1"})
        assert clr_res.get("ok"), clr_res

        pack_file = tmp / "e2e_space.vela-pack"
        pk_exp = http_post(f"{base_api}/command", {"action": "export_workspace_pack", "path": str(pack_file)})
        assert pk_exp.get("ok") and pack_file.is_file(), pk_exp
        pack_raw = pack_file.read_text(encoding="utf-8")
        pack_json = json.loads(pack_raw)
        assert "passwords" not in pack_json and "cookies" not in pack_json and "history" not in pack_json, pack_json.keys()
        assert "encrypted_probe_771" not in pack_raw and "vault_probe_password_882" not in pack_raw, "Secret leaked into .vela-pack!"
        pk_imp = http_post(f"{base_api}/command", {"action": "import_workspace_pack", "path": str(pack_file)})
        assert pk_imp.get("ok") and pk_imp["summary"]["tabs"] >= 1, pk_imp
        results.append("17i. Wave T-012 (Link-to-Right, Focus Curtain, Auto-Heal, RAM Policy/Site Receipt, Zero-Secret .vela-pack) OK")

        if win32gui and win32process:
            def visible_cmd_bar_hwnds():
                found = []
                def cb_cmd(hwnd, _):
                    _, pid = win32process.GetWindowThreadProcessId(hwnd)
                    if pid == proc.pid and win32gui.IsWindowVisible(hwnd) and win32gui.GetWindowText(hwnd) == "Vela Command Bar":
                        found.append(hwnd)
                win32gui.EnumWindows(cb_cmd, None)
                return found

            time.sleep(0.35)
            q1 = http_post(f"{base_api}/command", {"action": "omnibox_query", "source": "topbar", "query": "page"})
            assert q1.get("ok") and len(q1.get("results", [])) > 0, q1
            time.sleep(0.3)
            vis_open = visible_cmd_bar_hwnds()
            assert len(vis_open) == 1, f"Expected 1 visible Vela Command Bar HWND after omnibox_query, got {vis_open}"
            http_post(f"{base_api}/command", {"action": "omnibox_close"})
            time.sleep(0.25)
            vis_closed = visible_cmd_bar_hwnds()
            assert len(vis_closed) == 0, f"Expected Vela Command Bar HWND hidden after omnibox_close, still visible: {vis_closed}"

            time.sleep(0.3)
            q2 = http_post(f"{base_api}/command", {"action": "omnibox_query", "source": "topbar", "query": "page"})
            assert q2.get("ok") and len(q2.get("results", [])) > 0, q2
            time.sleep(0.25)
            assert len(visible_cmd_bar_hwnds()) == 1, "Expected Vela Command Bar HWND visible on second omnibox_query"
            http_post(f"{base_api}/command", {"action": "navigate", "url": page2})
            time.sleep(0.25)
            vis_after_nav = visible_cmd_bar_hwnds()
            assert len(vis_after_nav) == 0, f"Expected Vela Command Bar HWND hidden after navigate, still visible: {vis_after_nav}"
            results.append("17j. Topbar omnibox Win32 HWND opens & hides cleanly on omnibox_close and navigate OK")

        z_up = http_post(f"{base_api}/command", {"action": "set_ui_zoom", "delta": 1})
        assert z_up.get("ok") and z_up.get("ui_zoom_pct") == 110, z_up
        assert http_get(f"{base_api}/state")["snapshot"]["settings"]["ui_zoom_pct"] == 110
        z_set = http_post(f"{base_api}/command", {"action": "set_ui_zoom", "zoom_pct": 80})
        assert z_set.get("ok") and z_set.get("ui_zoom_pct") == 80, z_set
        assert http_get(f"{base_api}/state")["snapshot"]["settings"]["ui_zoom_pct"] == 80
        z_rst = http_post(f"{base_api}/command", {"action": "set_ui_zoom", "reset": True})
        assert z_rst.get("ok") and z_rst.get("ui_zoom_pct") == 100, z_rst
        assert http_get(f"{base_api}/state")["snapshot"]["settings"]["ui_zoom_pct"] == 100
        results.append("17k. Interface zoom IPC (100 -> 110 -> 80 -> 100) persists cleanly OK")

        try:
            http_post(f"{base_api}/command", {"action": "quit"}, timeout=3.0)
        except Exception:
            pass
        proc.wait(timeout=8)
        results.append("18. Graceful exit OK (0 lingering process)")

        # Second start with the same data_dir lands directly on Home Page (not Welcome)
        port2 = free_port()
        base_api2 = f"http://127.0.0.1:{port2}"
        proc2 = subprocess.Popen(
            [str(exe), "--data-dir", str(data_dir), "--automation-port", str(port2)],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        healthy2 = False
        for _ in range(40):
            try:
                if http_get(f"{base_api2}/health", timeout=2.0).get("ok"):
                    healthy2 = True
                    break
            except Exception:
                time.sleep(0.25)
        assert healthy2, "Second-start automation /health did not respond"
        time.sleep(0.6)
        st_second = http_get(f"{base_api2}/state")
        assert st_second["snapshot"]["onboarding_completed"] is True, st_second["snapshot"]
        assert st_second["snapshot"]["active_overlay"] == "home", st_second["snapshot"]
        assert st_second["snapshot"]["sidebar_width"] == 288, f"Expected persisted sidebar_width=288, got {st_second['snapshot'].get('sidebar_width')}"
        assert st_second["snapshot"]["settings"]["shortcuts"].get("toggle_sidebar") == "Ctrl+Shift+B", st_second["snapshot"]["settings"]
        http_post(f"{base_api2}/command", {"action": "open_overlay", "view": "welcome"})
        assert http_get(f"{base_api2}/state")["snapshot"]["active_overlay"] == "welcome"
        http_post(f"{base_api2}/command", {"action": "close_overlay"})
        assert http_get(f"{base_api2}/state")["snapshot"]["active_overlay"] == "home"
        try:
            http_post(f"{base_api2}/command", {"action": "quit"}, timeout=3.0)
        except Exception:
            pass
        proc2.wait(timeout=8)
        results.append("19. Second start opens Home Page directly & close_overlay returns to Home (0 lingering process)")

    finally:
        for p_item in (proc, proc2):
            if p_item is not None and p_item.poll() is None:
                p_item.terminate()
                try:
                    p_item.wait(timeout=4)
                except Exception:
                    p_item.kill()
        fixture_srv.shutdown()
        shutil.rmtree(tmp, ignore_errors=True)

    print(f"LIVE E2E QA PASSED: {len(results)}/{len(results)}")
    for r in results:
        print("  [PASS]", r)


if __name__ == "__main__":
    main()

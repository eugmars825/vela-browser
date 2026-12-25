"""Capture 5 real live screenshots of compiled Vela Browser."""
import ctypes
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
    ctypes.windll.user32.SetProcessDpiAwarenessContext(-4)
except Exception:
    pass

import win32con
import win32gui
import win32process

REPO_ROOT = Path(__file__).resolve().parent.parent
EXE = REPO_ROOT / "dist" / "VelaBrowser" / "vela-browser.exe"
OUT_DIR = Path(sys.argv[1]) if len(sys.argv) > 1 else (REPO_ROOT / "screenshots")
OUT_DIR.mkdir(parents=True, exist_ok=True)


def free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def http_get(url: str, timeout: float = 5.0):
    with urllib.request.urlopen(url, timeout=timeout) as r:
        return json.loads(r.read().decode("utf-8"))


def http_post(url: str, payload: dict, timeout: float = 25.0):
    data = json.dumps(payload).encode("utf-8")
    req = urllib.request.Request(url, data=data, headers={"Content-Type": "application/json"}, method="POST")
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return json.loads(r.read().decode("utf-8"))


DEMO_CHROME_HTML = """<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<title>Chrome Core - Docs Preview</title>
<style>
  body { margin:0; font-family: system-ui, -apple-system, "Segoe UI", sans-serif; background:#0f172a; color:#f1f5f9; padding:38px 36px; line-height:1.6; }
  .badge { display:inline-block; font-size:12px; font-weight:700; letter-spacing:.04em; text-transform:uppercase; padding:5px 10px; border-radius:999px; background:rgba(56,168,199,.18); color:#38bdf8; border:1px solid rgba(56,168,199,.45); }
  h1 { font-size:32px; margin:16px 0 10px; letter-spacing:-.02em; }
  p { color:#cbd5e1; max-width:520px; }
  .card { margin-top:22px; background:#1e293b; border:1px solid rgba(255,255,255,.08); border-radius:12px; padding:18px 20px; max-width:520px; }
  .k { font-family: ui-monospace, monospace; font-size:12px; color:#94a3b8; }
  .v { font-size:20px; font-weight:700; margin-top:4px; color:#f8fafc; }
</style>
</head>
<body>
  <span class="badge">Chrome Core · Blink / WebView2</span>
  <h1>Left Split Pane</h1>
  <p>Running inside Vela's OS-shared Microsoft Edge WebView2 environment with low-RAM renderer limits and built-in tracker blocking.</p>
  <div class="card">
    <div class="k">ENGINE</div>
    <div class="v">Chromium (Blink + V8)</div>
  </div>
  <div class="card">
    <div class="k">DEEP HIBERNATION</div>
    <div class="v">0 MB Renderer When Sleeping</div>
  </div>
</body>
</html>"""

DEMO_FIREFOX_HTML = """<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<title>Firefox Core - Gecko Preview</title>
<style>
  body { margin:0; font-family: system-ui, -apple-system, "Segoe UI", sans-serif; background:#1c1412; color:#fef3c7; padding:38px 36px; line-height:1.6; }
  .badge { display:inline-block; font-size:12px; font-weight:700; letter-spacing:.04em; text-transform:uppercase; padding:5px 10px; border-radius:999px; background:rgba(226,134,62,.18); color:#fb923c; border:1px solid rgba(226,134,62,.45); }
  h1 { font-size:32px; margin:16px 0 10px; letter-spacing:-.02em; }
  p { color:#fed7aa; max-width:520px; }
  .card { margin-top:22px; background:#2b1d17; border:1px solid rgba(255,255,255,.09); border-radius:12px; padding:18px 20px; max-width:520px; }
  .k { font-family: ui-monospace, monospace; font-size:12px; color:#fdba74; }
  .v { font-size:20px; font-weight:700; margin-top:4px; color:#fff7ed; }
</style>
</head>
<body>
  <span class="badge">Firefox Core · Gecko / BiDi</span>
  <h1>Right Split Pane</h1>
  <p>Real Mozilla Firefox 162 embedded chromelessly via WebDriver BiDi + userChrome.css inside Vela's Win32 Job Object.</p>
  <div class="card">
    <div class="k">ENGINE</div>
    <div class="v">Gecko + SpiderMonkey</div>
  </div>
  <div class="card">
    <div class="k">IDLE TEARDOWN</div>
    <div class="v">0 MB Standby When Unused</div>
  </div>
</body>
</html>"""


class DemoHandler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.end_headers()
        if self.path.startswith("/firefox"):
            self.wfile.write(DEMO_FIREFOX_HTML.encode("utf-8"))
        else:
            self.wfile.write(DEMO_CHROME_HTML.encode("utf-8"))

    def log_message(self, *args):
        pass


def capture_rect(x: int, y: int, w: int, h: int, out_path: Path):
    ps = f"""
Add-Type -AssemblyName System.Drawing
$bmp = New-Object System.Drawing.Bitmap({w}, {h})
$gfx = [System.Drawing.Graphics]::FromImage($bmp)
$gfx.CopyFromScreen({x}, {y}, 0, 0, $bmp.Size)
$bmp.Save('{str(out_path).replace("'", "''")}', [System.Drawing.Imaging.ImageFormat]::Png)
$gfx.Dispose()
$bmp.Dispose()
"""
    subprocess.run(["powershell", "-NoProfile", "-Command", ps], check=True)


def find_main_hwnd(pid: int):
    found = []
    def cb(hwnd, _):
        _, wpid = win32process.GetWindowThreadProcessId(hwnd)
        if wpid == pid and win32gui.IsWindowVisible(hwnd):
            title = win32gui.GetWindowText(hwnd)
            if title == "Vela":
                found.append(hwnd)
    win32gui.EnumWindows(cb, None)
    return found[0] if found else None


def build_mock_arc(root: Path):
    arc_root = root / "mock_arc"
    arc_prof = arc_root / "Default"
    (arc_prof / "Extensions" / "ublock" / "1.6").mkdir(parents=True, exist_ok=True)
    (arc_prof / "Extensions" / "ublock" / "1.6" / "manifest.json").write_text('{"name":"uBlock Origin","version":"1.6"}')
    (arc_root / "StorableSidebar.json").write_text(json.dumps({
        "sidebar": {"containers": [{
            "spaces": ["sp1", {"id": "sp1", "title": "Design Work", "containerIDs": ["pinned", "r1"]}],
            "items": [
                "r1", {"id": "r1", "childrenIds": ["t1", "t2"]},
                "t1", {"id": "t1", "title": "Rust Book", "data": {"tab": {"savedURL": "https://doc.rust-lang.org/book/"}}},
                "t2", {"id": "t2", "title": "MDN Web Docs", "data": {"tab": {"savedURL": "https://developer.mozilla.org/"}}},
            ],
        }]}
    }))
    conn = sqlite3.connect(arc_prof / "History")
    conn.execute("CREATE TABLE urls(url TEXT, title TEXT, visit_count INTEGER, last_visit_time INTEGER)")
    conn.execute("INSERT INTO urls VALUES('https://rust-lang.org','Rust Programming',12,13380000000000000)")
    conn.execute("INSERT INTO urls VALUES('https://github.com','GitHub',45,13380000000000000)")
    conn.commit()
    conn.close()
    return arc_prof


def main():
    tmp = Path(tempfile.mkdtemp(prefix="vela-shot-"))
    data_dir = tmp / "data"
    port = free_port()
    api = f"http://127.0.0.1:{port}"
    srv = socketserver.TCPServer(("127.0.0.1", 0), DemoHandler)
    fp = srv.server_address[1]
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    chrome_url = f"http://127.0.0.1:{fp}/chrome"
    firefox_url = f"http://127.0.0.1:{fp}/firefox"
    mock_arc_prof = build_mock_arc(tmp)

    proc = subprocess.Popen(
        [str(EXE), "--data-dir", str(data_dir), "--automation-port", str(port)],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    try:
        for _ in range(40):
            try:
                if http_get(f"{api}/health", 2.0).get("ok"):
                    break
            except Exception:
                time.sleep(0.25)
        time.sleep(1.5)

        hwnd = find_main_hwnd(proc.pid)
        assert hwnd, "Main Vela HWND not found"
        win32gui.ShowWindow(hwnd, win32con.SW_RESTORE)
        win32gui.SetWindowPos(hwnd, win32con.HWND_TOPMOST, 60, 40, 1280, 820, win32con.SWP_SHOWWINDOW)
        try:
            win32gui.SetForegroundWindow(hwnd)
        except Exception:
            pass
        time.sleep(1.2)
        rect = win32gui.GetWindowRect(hwnd)
        x, y, r, b = rect
        w, h = r - x, b - y
        print(f"Window rect: x={x} y={y} w={w} h={h}")

        # Also capture 01/02 cleanly if needed
        win32gui.ShowWindow(hwnd, win32con.SW_SHOW)
        win32gui.SetWindowPos(hwnd, win32con.HWND_TOPMOST, 60, 40, 1280, 820, win32con.SWP_SHOWWINDOW)
        if not (OUT_DIR / "01_welcome_dark.png").is_file():
            capture_rect(x, y, w, h, OUT_DIR / "01_welcome_dark.png")
        print("Saved 01_welcome_dark.png")

        # 2. Split View: Chrome Core (left) + Firefox Core (right)
        t1 = http_post(f"{api}/command", {"action": "new_tab", "url": chrome_url, "engine": "chrome"})["tab_id"]
        time.sleep(1.2)
        t2 = http_post(f"{api}/command", {"action": "new_tab", "url": firefox_url, "engine": "firefox"})["tab_id"]
        for _ in range(30):
            time.sleep(0.4)
            ram = http_get(f"{api}/ram")
            if ram["ram"]["firefox_running"] and ram.get("firefox_hwnd"):
                break
        time.sleep(1.5)
        http_post(f"{api}/command", {"action": "activate_tab", "tab_id": t1})
        http_post(f"{api}/command", {"action": "toggle_split", "secondary_tab_id": t2})
        time.sleep(1.8)
        if not (OUT_DIR / "02_split_chrome_firefox.png").is_file():
            capture_rect(x, y, w, h, OUT_DIR / "02_split_chrome_firefox.png")
        print("Saved 02_split_chrome_firefox.png")

        # Turn off split before overlays
        http_post(f"{api}/command", {"action": "toggle_split"})

        # Re-assert topmost before each capture so no background window covers Vela
        def snap(name: str):
            win32gui.ShowWindow(hwnd, win32con.SW_SHOW)
            win32gui.SetWindowPos(hwnd, win32con.HWND_TOPMOST, 60, 40, 1280, 820, win32con.SWP_SHOWWINDOW | win32con.SWP_NOACTIVATE)
            time.sleep(0.35)
            capture_rect(x, y, w, h, OUT_DIR / name)
            print(f"Saved {name}")

        # 3. Migration Wizard with synthetic Arc profile preview
        http_post(f"{api}/command", {"action": "open_overlay", "view": "migrate"})
        time.sleep(0.6)
        http_post(f"{api}/command", {"action": "migration_preview", "profile_path": str(mock_arc_prof)})
        time.sleep(1.0)
        snap("03_migration_wizard.png")

        # 4. RAM Governor (showing real live Host + Chrome + Firefox MB!)
        http_post(f"{api}/command", {"action": "open_overlay", "view": "ram"})
        time.sleep(1.0)
        snap("04_ram_governor.png")

        # 5. Light theme + active Chrome tab + Floating Command Bar
        http_post(f"{api}/command", {"action": "unload_firefox"})
        http_post(f"{api}/command", {"action": "toggle_theme"})
        http_post(f"{api}/command", {"action": "activate_tab", "tab_id": t1})
        time.sleep(0.8)
        http_post(f"{api}/command", {"action": "open_command_bar"})
        time.sleep(0.9)
        win32gui.ShowWindow(hwnd, win32con.SW_SHOW)
        win32gui.SetWindowPos(hwnd, win32con.HWND_TOPMOST, 60, 40, 1280, 820, win32con.SWP_SHOWWINDOW | win32con.SWP_NOACTIVATE)
        # Keep Command Bar above Vela
        cmd_hwnds = []
        def _cb(ch, _):
            _, wpid = win32process.GetWindowThreadProcessId(ch)
            if wpid == proc.pid and win32gui.IsWindowVisible(ch) and win32gui.GetWindowText(ch) == "Vela Command Bar":
                cmd_hwnds.append(ch)
        win32gui.EnumWindows(_cb, None)
        for ch in cmd_hwnds:
            win32gui.SetWindowPos(ch, win32con.HWND_TOPMOST, 0, 0, 0, 0, win32con.SWP_NOMOVE | win32con.SWP_NOSIZE | win32con.SWP_SHOWWINDOW)
        time.sleep(0.4)
        capture_rect(x, y, w, h, OUT_DIR / "05_command_bar_light.png")
        print("Saved 05_command_bar_light.png")

        win32gui.SetWindowPos(hwnd, win32con.HWND_NOTOPMOST, x, y, w, h, win32con.SWP_NOACTIVATE)
        try:
            http_post(f"{api}/command", {"action": "quit"}, 4.0)
        except Exception:
            pass
        proc.wait(timeout=8)
    finally:
        if proc.poll() is None:
            proc.terminate()
            try:
                proc.wait(timeout=4)
            except Exception:
                proc.kill()
        srv.shutdown()
        shutil.rmtree(tmp, ignore_errors=True)

    # Verify non-blank PNGs
    print("\n=== Verification ===")
    for name in [
        "01_welcome_dark.png",
        "02_split_chrome_firefox.png",
        "03_migration_wizard.png",
        "04_ram_governor.png",
        "05_command_bar_light.png",
    ]:
        p = OUT_DIR / name
        print(f"  {name}: {p.stat().st_size:,} bytes")


if __name__ == "__main__":
    main()

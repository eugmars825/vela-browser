"""Echo Monitoring & RAM Benchmark Probe for Vela Browser."""
import http.server
import json
import shutil
import socket
import socketserver
import statistics
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request
from pathlib import Path


def free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def get_json(url: str):
    with urllib.request.urlopen(url, timeout=5) as r:
        return json.loads(r.read().decode())


def post_json(url: str, body: dict):
    req = urllib.request.Request(url, data=json.dumps(body).encode(), headers={"Content-Type": "application/json"}, method="POST")
    with urllib.request.urlopen(req, timeout=25) as r:
        return json.loads(r.read().decode())


class SimplePage(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.end_headers()
        self.wfile.write(b"<!doctype html><title>Bench</title><p>Vela RAM benchmark page</p>")
    def log_message(self, *args):
        pass


def main():
    exe = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent.parent / "dist" / "VelaBrowser" / "vela-browser.exe"
    if not exe.is_file():
        exe = Path(__file__).resolve().parent.parent / "target" / "release" / "vela-browser.exe"
    if not exe.is_file():
        print("EXE not found:", exe)
        sys.exit(2)

    tmp = Path(tempfile.mkdtemp(prefix="vela-ram-"))
    port = free_port()
    base = f"http://127.0.0.1:{port}"
    srv = socketserver.TCPServer(("127.0.0.1", 0), SimplePage)
    fp = srv.server_address[1]
    threading.Thread(target=srv.serve_forever, daemon=True).start()

    proc = subprocess.Popen([str(exe), "--data-dir", str(tmp / "data"), "--automation-port", str(port)],
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        for _ in range(40):
            try:
                if get_json(f"{base}/health").get("ok"):
                    break
            except Exception:
                time.sleep(0.25)
        time.sleep(1.5)

        def snap(label):
            r = get_json(f"{base}/ram")["ram"]
            print(f"| {label:<30} | Host: {r['host_ram_mb']:6.1f} MB | Chrome: {r['chrome_ram_mb']:6.1f} MB | Firefox: {r['firefox_ram_mb']:6.1f} MB | Total: {r['total_ram_mb']:6.1f} MB | Awake: {r['awake_tabs']} | Hib: {r['hibernated_tabs']} |")
            return r

        print("\n=== Vela Browser Real Measured RAM Benchmark ===")
        s0 = snap("Startup (Firefox Standby)")
        tids = []
        for i in range(5):
            r = post_json(f"{base}/command", {"action": "new_tab", "url": f"http://127.0.0.1:{fp}/t{i}", "engine": "chrome"})
            tids.append(r["tab_id"])
            time.sleep(0.4)
        s1 = snap("Chrome Core: 5 Tabs Awake")

        post_json(f"{base}/command", {"action": "trim_ram"})
        time.sleep(1.0)
        s2 = snap("After Trim (4 Hib + 1 Active)")

        # Latency probe (20 requests)
        latencies = []
        errs = 0
        for _ in range(20):
            t0 = time.perf_counter()
            try:
                get_json(f"{base}/health")
                latencies.append((time.perf_counter() - t0) * 1000.0)
            except Exception:
                errs += 1
        latencies.sort()
        p50 = statistics.median(latencies)
        p95 = latencies[int(len(latencies) * 0.95) - 1]
        print(f"\nIPC Probe: n=20 errors={errs} p50={p50:.2f}ms p95={p95:.2f}ms max={max(latencies):.2f}ms")
        assert errs == 0 and p95 < 150.0, f"IPC latency/error threshold breached: errs={errs}, p95={p95}"
        assert s0["firefox_ram_mb"] == 0, "Firefox Core must be 0 MB at startup"
        assert s2["total_ram_mb"] <= s1["total_ram_mb"], "Trim did not hold/reduce RAM"

        try:
            post_json(f"{base}/command", {"action": "quit"})
        except Exception:
            pass
        proc.wait(timeout=8)
    finally:
        if proc.poll() is None:
            proc.kill()
        srv.shutdown()
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    main()

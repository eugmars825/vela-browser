use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use tao::event_loop::EventLoopProxy;
use vela_core::models::{BrowserSnapshot, RamSnapshot};

#[derive(Debug, Clone)]
pub struct AutomationRequest {
    pub action: String,
    pub payload: Value,
    pub reply: Arc<Mutex<Option<Value>>>,
}

#[derive(Clone, Default)]
pub struct SharedTelemetry {
    pub snapshot: Arc<Mutex<Option<BrowserSnapshot>>>,
    pub ram: Arc<Mutex<RamSnapshot>>,
    pub firefox_docked: Arc<Mutex<bool>>,
    pub firefox_hwnd: Arc<Mutex<Option<isize>>>,
    pub chrome_webviews: Arc<Mutex<usize>>,
}

/// Strictly loopback-only (`127.0.0.1`) HTTP control server enabled ONLY when `--automation-port`
/// is explicitly passed on the CLI for automated E2E QA and RAM benchmarks.
pub fn start_automation_server<E: From<AutomationRequest> + Send + 'static>(
    port: u16,
    proxy: EventLoopProxy<E>,
    telemetry: SharedTelemetry,
) -> std::io::Result<()> {
    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    let listener = TcpListener::bind(addr)?;
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let proxy = proxy.clone();
            let tel = telemetry.clone();
            thread::spawn(move || handle_client(stream, proxy, tel));
        }
    });
    Ok(())
}

/// Handle for the opt-in local MCP JSON-RPC 2.0 server (`127.0.0.1:<port>/mcp`).
/// Never exposes passwords, Vault, Notes, or migration secrets.
pub struct McpServerHandle {
    stop: Arc<AtomicBool>,
    pub port: u16,
}

impl McpServerHandle {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect_timeout(
            &SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), self.port),
            std::time::Duration::from_millis(80),
        );
    }
}

impl Drop for McpServerHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn start_mcp_server<E: From<AutomationRequest> + Send + 'static>(
    port: u16,
    proxy: EventLoopProxy<E>,
    telemetry: SharedTelemetry,
) -> std::io::Result<McpServerHandle> {
    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    let listener = TcpListener::bind(addr)?;
    let stop = Arc::new(AtomicBool::new(false));
    let stop_bg = Arc::clone(&stop);
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            if stop_bg.load(Ordering::SeqCst) {
                break;
            }
            let proxy = proxy.clone();
            let tel = telemetry.clone();
            thread::spawn(move || handle_client(stream, proxy, tel));
        }
    });
    Ok(McpServerHandle { stop, port })
}

fn dispatch_action<E: From<AutomationRequest> + Send + 'static>(
    action: &str,
    payload: Value,
    proxy: &EventLoopProxy<E>,
) -> Value {
    let reply = Arc::new(Mutex::new(None));
    let req_obj = AutomationRequest {
        action: action.to_string(),
        payload,
        reply: Arc::clone(&reply),
    };
    if proxy.send_event(E::from(req_obj)).is_ok() {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while std::time::Instant::now() < deadline {
            if let Ok(mut g) = reply.lock()
                && let Some(val) = g.take()
            {
                return val;
            }
            thread::sleep(std::time::Duration::from_millis(25));
        }
        json!({ "ok": false, "error": "timeout" })
    } else {
        json!({ "ok": false, "error": "event loop closed" })
    }
}

fn handle_mcp_jsonrpc<E: From<AutomationRequest> + Send + 'static>(
    body: &str,
    proxy: &EventLoopProxy<E>,
    telemetry: &SharedTelemetry,
) -> Value {
    let Ok(req) = serde_json::from_str::<Value>(body) else {
        return json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "Parse error" } });
    };
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    let result = match method {
        "initialize" => json!({
            "protocolVersion": "2024-11-05",
            "serverInfo": { "name": "vela-browser", "version": env!("CARGO_PKG_VERSION") },
            "capabilities": { "tools": {} }
        }),
        "notifications/initialized" => return json!({ "jsonrpc": "2.0", "id": id, "result": {} }),
        "tools/list" => json!({
            "tools": [
                {
                    "name": "list_tabs",
                    "description": "List open and hibernated tabs across Vela Spaces (excludes private secrets and Vault).",
                    "inputSchema": { "type": "object", "properties": {} }
                },
                {
                    "name": "open_tab",
                    "description": "Open a new tab in Vela Browser using Chrome or Gecko.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "url": { "type": "string" },
                            "engine": { "type": "string", "enum": ["chrome", "firefox"] }
                        },
                        "required": ["url"]
                    }
                },
                {
                    "name": "navigate",
                    "description": "Navigate the active tab (or specified tab_id) to a URL or search query.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "url": { "type": "string" },
                            "tab_id": { "type": "string" }
                        },
                        "required": ["url"]
                    }
                },
                {
                    "name": "activate_tab",
                    "description": "Focus and wake a tab by its ID.",
                    "inputSchema": {
                        "type": "object",
                        "properties": { "tab_id": { "type": "string" } },
                        "required": ["tab_id"]
                    }
                },
                {
                    "name": "close_tab",
                    "description": "Close a tab by its ID.",
                    "inputSchema": {
                        "type": "object",
                        "properties": { "tab_id": { "type": "string" } },
                        "required": ["tab_id"]
                    }
                },
                {
                    "name": "switch_tab_engine",
                    "description": "Switch a tab between primary core (Chrome Core / WebKit / WebKitGTK) and Gecko with optional cookie carry-over.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "tab_id": { "type": "string" },
                            "engine": { "type": "string", "enum": ["chrome", "firefox"] },
                            "carry_cookies": { "type": "boolean" }
                        }
                    }
                },
                {
                    "name": "get_ram_stats",
                    "description": "Read live Host, primary core (Chrome Core / WebKit / WebKitGTK), and Gecko memory usage in MB.",
                    "inputSchema": { "type": "object", "properties": {} }
                }
            ]
        }),
        "tools/call" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let (out, is_err) = match name {
                "list_tabs" => {
                    let tabs = telemetry
                        .snapshot
                        .lock()
                        .ok()
                        .and_then(|g| g.clone())
                        .map(|s| s.tabs)
                        .unwrap_or_default();
                    (json!({ "tabs": tabs }), false)
                }
                "get_ram_stats" => {
                    let ram = telemetry.ram.lock().map(|g| g.clone()).unwrap_or_default();
                    (json!({ "ram": ram }), false)
                }
                "open_tab" => (dispatch_action("new_tab", args, proxy), false),
                "navigate" => (dispatch_action("navigate", args, proxy), false),
                "activate_tab" => (dispatch_action("activate_tab", args, proxy), false),
                "close_tab" => (dispatch_action("close_tab", args, proxy), false),
                "switch_tab_engine" => (dispatch_action("switch_engine", args, proxy), false),
                _ => (json!({ "error": format!("Unknown or restricted MCP tool: {name}") }), true),
            };
            json!({
                "content": [{ "type": "text", "text": out.to_string() }],
                "isError": is_err
            })
        }
        _ => {
            return json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("Method not found: {method}") }
            });
        }
    };

    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn handle_client<E: From<AutomationRequest> + Send + 'static>(
    mut stream: TcpStream,
    proxy: EventLoopProxy<E>,
    telemetry: SharedTelemetry,
) {
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
    let mut data: Vec<u8> = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    let mut header_end: Option<usize> = None;
    let mut content_length: usize = 0;

    loop {
        let n = match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => break,
        };
        data.extend_from_slice(&tmp[..n]);
        if header_end.is_none()
            && let Some(pos) = data.windows(4).position(|w| w == b"\r\n\r\n")
        {
            let he = pos + 4;
            header_end = Some(he);
            let hdr_str = String::from_utf8_lossy(&data[..pos]);
            for line in hdr_str.lines() {
                if let Some((k, v)) = line.split_once(':')
                    && k.trim().eq_ignore_ascii_case("content-length")
                {
                    content_length = v.trim().parse::<usize>().unwrap_or(0);
                }
            }
        }
        if let Some(he) = header_end
            && data.len() >= he + content_length
        {
            break;
        }
        if data.len() > 1024 * 1024 {
            break;
        }
    }
    if data.is_empty() {
        return;
    }
    let he = header_end.unwrap_or(data.len());
    let req = String::from_utf8_lossy(&data[..he]);
    let first_line = req.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("GET");
    let path = parts.next().unwrap_or("/");
    let body_bytes = if data.len() > he {
        &data[he..(he + content_length).min(data.len())]
    } else {
        &[]
    };
    let body = String::from_utf8_lossy(body_bytes);
    let body = body.trim();

    let resp_json = match (method, path) {
        ("GET", "/health") => json!({ "ok": true, "app": "vela-browser" }),
        ("GET", "/ram") => {
            let ram = telemetry.ram.lock().map(|g| g.clone()).unwrap_or_default();
            let docked = telemetry.firefox_docked.lock().map(|g| *g).unwrap_or(false);
            let ff_hwnd = telemetry.firefox_hwnd.lock().map(|g| *g).unwrap_or(None);
            let cw = telemetry.chrome_webviews.lock().map(|g| *g).unwrap_or(0);
            json!({
                "ram": ram,
                "firefox_docked": docked,
                "firefox_hwnd": ff_hwnd,
                "chrome_webviews": cw
            })
        }
        ("GET", "/state") => {
            let snap = telemetry.snapshot.lock().ok().and_then(|g| g.clone());
            let gecko_setup = snap.as_ref().map(|s| s.gecko_setup.clone());
            let docked = telemetry.firefox_docked.lock().map(|g| *g).unwrap_or(false);
            let ff_hwnd = telemetry.firefox_hwnd.lock().map(|g| *g).unwrap_or(None);
            let cw = telemetry.chrome_webviews.lock().map(|g| *g).unwrap_or(0);
            json!({
                "snapshot": snap,
                "gecko_setup": gecko_setup,
                "firefox_docked": docked,
                "firefox_hwnd": ff_hwnd,
                "chrome_webviews": cw
            })
        }
        ("POST", "/mcp") => handle_mcp_jsonrpc(body, &proxy, &telemetry),
        ("POST", "/command") => {
            let payload: Value = serde_json::from_str(body).unwrap_or_else(|_| json!({}));
            let action = payload
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            dispatch_action(&action, payload, &proxy)
        }
        _ => json!({ "ok": false, "error": "not found" }),
    };

    let payload = resp_json.to_string();
    let http = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        payload.len(),
        payload
    );
    let _ = stream.write_all(http.as_bytes());
    let _ = stream.flush();
}

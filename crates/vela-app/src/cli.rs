use crate::automation::AutomationRequest;
use crate::platform;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::Duration;
use tao::event_loop::EventLoopProxy;
use uuid::Uuid;
use vela_core::models::{CoreEngine, ParityPaneMetrics};

#[derive(Debug, Clone)]
pub(crate) enum UserEvent {
    Ipc { #[allow(dead_code)] source: String, raw: String },
    TabTitle { tab_id: String, title: String },
    #[allow(dead_code)]
    TabNavigated { tab_id: String, url: String },
    TabCommitted { tab_id: String, url: String, #[allow(dead_code)] finished: bool },
    TabNavFailed { tab_id: String, failed_url: String, #[allow(dead_code)] error: String },
    AdblockRulesReady,
    ExtensionInstallCompleted { ext: vela_core::models::ExtensionEntry, ok: bool, error: Option<String> },
    OpenUrlInNewTab(String),
    PeekUrl { url: String, engine: CoreEngine },
    ClipNoteCaptured { tab_id: String, title: String, url: String, excerpt: String },
    DistilledNoteReady { space_id: String, tab_id: Option<String>, title: String, content: String },
    ScrollSync { tab_id: String, ratio: f64 },
    Shortcut(String),
    DownloadStarted { url: String, filename: String, path: String, tab_id: String, expected_bytes: Option<u64> },
    DownloadCompleted { url: String, path: Option<String>, success: bool },
    /// The user dismissed the "Save Download As" prompt; the engine never got a destination.
    DownloadCanceled { url: String },
    /// A retried WebView2 download carried a non-zero interrupt reason while staying in-progress.
    DownloadInterrupted { url: String },
    ZapSelectorCaptured { tab_id: String, selector: String },
    FirefoxChannelMsg { #[allow(dead_code)] channel: String, payload: String },
    ExternalOpen { urls: Vec<String>, mini_url: Option<String> },
    HtmlFullscreenChanged { #[allow(dead_code)] tab_id: String, fullscreen: bool },
    WebContextMenu(platform::ContextMenuAction),
    FindCount { #[allow(dead_code)] tab_id: String, current: u32, total: u32 },
    LoginFormDetected { tab_id: String, origin: String },
    LoginSubmitted { tab_id: String, origin: String, username: String, password: String },
    LoginOutcomeCheck { tab_id: String, generation: u64 },
    LoginOutcomeReported { tab_id: String, current_url: String, has_visible_password: bool, error_text: String },
    AdblockCountUpdated,
    PdfExported { path: String, ok: bool, error: Option<String> },
    VaultAuthCompleted { ok: bool, error: Option<String>, action: String, id: String },
    ParitySample { metrics: ParityPaneMetrics },
    PageCaptured { path: String, title: String, url: String, attach_to_note: bool, ok: bool, error: Option<String> },
    PageBroken { tab_id: String, url: String, errors: u32 },
    LinkToRight { url: String },
    TrackerBlocked { page_host: String, tracker_host: String },
    PageContextAction { tab_id: String, cmd: String, url: String, img_url: String, selection: String, page_url: String },
    SavePageHtml { tab_id: String, title: String, html: String },
    MailtoLink { url: String },
    DismissPopups,
    UpdateCheckFinished(vela_core::updater::UpdateCheckResult),
    UpdateInstallProgress(vela_core::updater::UpdateInstallState),
    UpdateReadyToRestart,
    GeckoSetupUpdated(vela_core::models::GeckoSetupStatus),
    GeckoStartAutoSetup,
    DockRetry,
    StartupTrim,
    Automation(AutomationRequest),
    Tick,
    Quit,
}

impl From<AutomationRequest> for UserEvent {
    fn from(r: AutomationRequest) -> Self {
        UserEvent::Automation(r)
    }
}

pub(crate) struct CliArgs {
    pub(crate) data_dir: PathBuf,
    pub(crate) automation_port: Option<u16>,
    pub(crate) mini_url: Option<String>,
    pub(crate) open_urls: Vec<String>,
    pub(crate) no_single_instance: bool,
}

pub(crate) fn parse_cli_target_url(arg: &str) -> Option<String> {
    let trimmed = arg.trim();
    if trimmed.is_empty() || trimmed.starts_with('-') {
        return None;
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") || trimmed.starts_with("file://") {
        return Some(trimmed.to_string());
    }
    let path = PathBuf::from(trimmed);
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());
    if path.is_file() && matches!(ext.as_deref(), Some("html" | "htm" | "pdf" | "svg")) {
        return url::Url::from_file_path(&path).ok().map(|u| u.to_string());
    }
    None
}

pub(crate) fn parse_cli() -> CliArgs {
    let mut data_dir = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("VelaBrowser");
    let mut automation_port = None;
    let mut mini_url = None;
    let mut open_urls = Vec::new();
    let mut no_single_instance = false;
    let args: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--data-dir" => {
                if let Some(p) = args.get(i + 1) {
                    data_dir = PathBuf::from(p);
                    i += 1;
                }
            }
            "--automation-port" => {
                if let Some(p) = args.get(i + 1)
                    && let Ok(port) = p.parse::<u16>()
                {
                    automation_port = Some(port);
                    i += 1;
                }
            }
            "--mini" => {
                if let Some(u) = args.get(i + 1) {
                    mini_url = Some(u.clone());
                    i += 1;
                }
            }
            "--new-instance" | "--no-single-instance" => {
                no_single_instance = true;
            }
            other => {
                if let Some(url) = parse_cli_target_url(other) {
                    open_urls.push(url);
                }
            }
        }
        i += 1;
    }
    CliArgs {
        data_dir,
        automation_port,
        mini_url,
        open_urls,
        no_single_instance,
    }
}

pub(crate) fn try_forward_to_existing_instance(data_dir: &std::path::Path, urls: &[String], mini_url: &Option<String>) -> bool {
    use std::io::{BufRead, BufReader, Write};
    use std::net::{SocketAddr, TcpStream};
    let port_file = data_dir.join("instance.port");
    let Ok(raw) = std::fs::read_to_string(&port_file) else {
        return false;
    };
    let mut parts = raw.trim().split_whitespace();
    let (Some(port_s), Some(token)) = (parts.next(), parts.next()) else {
        return false;
    };
    let Ok(port) = port_s.parse::<u16>() else {
        return false;
    };
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(300)) else {
        let _ = std::fs::remove_file(&port_file);
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(1200)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(1200)));
    let payload = json!({
        "token": token,
        "urls": urls,
        "mini_url": mini_url,
    });
    if writeln!(stream, "{payload}").is_err() {
        return false;
    }
    let _ = stream.flush();
    let mut resp = String::new();
    let mut reader = BufReader::new(stream);
    reader.read_line(&mut resp).is_ok() && resp.trim() == "OK"
}

pub(crate) fn start_single_instance_listener(data_dir: &std::path::Path, proxy: EventLoopProxy<UserEvent>) -> Option<PathBuf> {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    let _ = std::fs::create_dir_all(data_dir);
    let listener = TcpListener::bind("127.0.0.1:0").ok()?;
    let port = listener.local_addr().ok()?.port();
    let token = Uuid::new_v4().simple().to_string();
    let port_file = data_dir.join("instance.port");
    if std::fs::write(&port_file, format!("{port} {token}")).is_err() {
        return None;
    }
    std::thread::spawn(move || {
        for incoming in listener.incoming() {
            let Ok(mut stream) = incoming else {
                break;
            };
            let _ = stream.set_read_timeout(Some(Duration::from_millis(1500)));
            let mut line = String::new();
            let read_ok = {
                let mut reader = BufReader::new(&stream);
                reader.read_line(&mut line).is_ok()
            };
            if !read_ok {
                continue;
            }
            if let Ok(v) = serde_json::from_str::<Value>(&line)
                && v.get("token").and_then(|t| t.as_str()) == Some(token.as_str())
            {
                let urls: Vec<String> = v
                    .get("urls")
                    .and_then(|a| a.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|x| x.as_str())
                            .filter_map(parse_cli_target_url)
                            .collect()
                    })
                    .unwrap_or_default();
                let mini_url = v
                    .get("mini_url")
                    .and_then(|x| x.as_str())
                    .map(|s| s.to_string());
                let _ = proxy.send_event(UserEvent::ExternalOpen { urls, mini_url });
                let _ = writeln!(stream, "OK");
                let _ = stream.flush();
            }
        }
    });
    Some(port_file)
}

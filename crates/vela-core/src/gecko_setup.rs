use crate::bidi::FirefoxBiDiClient;
use crate::gecko::{
    GeckoProfileManager, detect_managed_firefox_binary, detect_system_firefox_binary,
    read_firefox_version,
};
use crate::gecko_pgp::{parse_sha256sums_entry, verify_sha256sums_signature};
use crate::models::GeckoSetupStatus;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::runtime::Runtime;
use url::Url;

pub const MIN_SYSTEM_FIREFOX_MAJOR: u32 = 128;
pub const UPDATE_CHECK_INTERVAL_MS: i64 = 24 * 60 * 60 * 1000;
const EXTRA_DISK_HEADROOM_BYTES: u64 = 256 * 1024 * 1024;
const PROGRESS_THROTTLE_MS: u64 = 150;

pub fn separate_window_platform() -> bool {
    cfg!(target_os = "macos") || cfg!(target_os = "linux")
}

pub fn mozilla_os_target() -> &'static str {
    if cfg!(all(target_os = "windows", target_arch = "aarch64")) {
        "win64-aarch64"
    } else if cfg!(target_os = "windows") {
        "win64"
    } else if cfg!(target_os = "macos") {
        "osx"
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        "linux64-aarch64"
    } else {
        "linux64"
    }
}

pub fn installed_size_ratio() -> f64 {
    match mozilla_os_target() {
        "osx" => 3.291,
        "win64" => 3.892,
        "win64-aarch64" => 3.786,
        "linux64" => 3.736,
        "linux64-aarch64" => 3.887,
        _ => 3.892,
    }
}

pub fn estimate_installed_bytes(download_bytes: u64) -> u64 {
    ((download_bytes as f64) * installed_size_ratio()).round() as u64
}

pub fn detect_system_lang() -> String {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(raw) = std::env::var(key) {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed == "C" || trimmed == "POSIX" {
                continue;
            }
            let base = trimmed.split('.').next().unwrap_or(trimmed);
            let base = base.split('@').next().unwrap_or(base);
            let normalized = base.replace('_', "-");
            if normalized.len() >= 2 {
                return normalized;
            }
        }
    }
    "en-US".to_string()
}

pub fn is_valid_firefox_major(version: &str) -> bool {
    let major = version
        .trim()
        .split('.')
        .next()
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);
    major >= MIN_SYSTEM_FIREFOX_MAJOR
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[derive(Debug, Clone)]
pub struct GeckoPaths {
    pub engines_dir: PathBuf,
    pub active_dir: PathBuf,
    pub prev_dir: PathBuf,
    pub staging_dir: PathBuf,
    pub download_dir: PathBuf,
    pub meta_path: PathBuf,
}

impl GeckoPaths {
    pub fn new(data_dir: &Path) -> Self {
        let engines_dir = data_dir.join("engines");
        Self {
            active_dir: engines_dir.join("firefox"),
            prev_dir: engines_dir.join("firefox-prev"),
            staging_dir: engines_dir.join("firefox-staging"),
            download_dir: engines_dir.join("firefox-download"),
            meta_path: engines_dir.join("gecko_meta.json"),
            engines_dir,
        }
    }

    pub fn part_path(&self, version: &str) -> PathBuf {
        self.download_dir
            .join(format!("{}.part", sanitize_version(version)))
    }

    pub fn state_path(&self) -> PathBuf {
        self.download_dir.join("state.json")
    }

    pub fn staging_version_dir(&self, version: &str) -> PathBuf {
        self.staging_dir.join(sanitize_version(version))
    }
}

fn sanitize_version(ver: &str) -> String {
    ver.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-' || *c == '_')
        .collect()
}

pub fn managed_binary_in_dir(dir: &Path) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let candidates = [dir.join("core").join("firefox.exe"), dir.join("firefox.exe")];
    #[cfg(target_os = "macos")]
    let candidates = [dir
        .join("Firefox.app")
        .join("Contents")
        .join("MacOS")
        .join("firefox")];
    #[cfg(target_os = "linux")]
    let candidates = [dir.join("firefox").join("firefox"), dir.join("firefox")];
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    let candidates: [PathBuf; 0] = [];
    candidates.into_iter().find(|p| p.is_file())
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SystemProbeCache {
    pub path: String,
    pub mtime_sec: u64,
    pub version: Option<String>,
    pub bidi_ok: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GeckoMeta {
    pub installed_version: Option<String>,
    pub installed_bytes: Option<u64>,
    pub download_bytes: Option<u64>,
    pub last_update_check_ms: i64,
    pub pending_update_version: Option<String>,
    pub pending_health_check: Option<String>,
    #[serde(default)]
    pub failed_versions: Vec<String>,
    pub system_probe_cache: Option<SystemProbeCache>,
}

impl GeckoMeta {
    pub fn load(data_dir: &Path) -> Self {
        let path = GeckoPaths::new(data_dir).meta_path;
        fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<GeckoMeta>(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, data_dir: &Path) -> std::io::Result<()> {
        let paths = GeckoPaths::new(data_dir);
        fs::create_dir_all(&paths.engines_dir)?;
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = paths.meta_path.with_extension("json.tmp");
        fs::write(&tmp, json)?;
        fs::rename(&tmp, &paths.meta_path)?;
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadState {
    pub url: String,
    pub version: String,
    pub etag: Option<String>,
    pub expected_bytes: Option<u64>,
    pub downloaded_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct DiscoveredRelease {
    pub version: String,
    pub download_url: String,
    pub rel_path: String,
    pub download_bytes: Option<u64>,
    pub estimated_installed_bytes: Option<u64>,
    pub etag: Option<String>,
    pub lang: String,
}

fn local_http_test_allowed() -> bool {
    std::env::var("VELA_GECKO_ALLOW_LOCAL_HTTP").ok().as_deref() == Some("1")
}

fn validate_download_url(raw_url: &str) -> Result<Url, String> {
    let parsed = Url::parse(raw_url).map_err(|e| format!("Invalid URL '{raw_url}': {e}"))?;
    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    match parsed.scheme() {
        "https" => {
            if local_http_test_allowed() && (host == "127.0.0.1" || host == "localhost") {
                return Ok(parsed);
            }
            let allowed = host == "download.mozilla.org"
                || host == "releases.mozilla.org"
                || host == "archive.mozilla.org"
                || host == "ftp.mozilla.org"
                || host.ends_with(".cdn.mozilla.net")
                || host.ends_with(".mozilla.org");
            if !allowed {
                return Err(format!("Refused non-Mozilla download host: {host}"));
            }
            Ok(parsed)
        }
        "http" if local_http_test_allowed() && (host == "127.0.0.1" || host == "localhost") => {
            Ok(parsed)
        }
        other => Err(format!("Refused unsupported URL scheme: {other}")),
    }
}

fn build_agent(follow_redirects: bool) -> Result<ureq::Agent, String> {
    let tls = Arc::new(
        ureq::native_tls::TlsConnector::new()
            .map_err(|e| format!("Failed initializing TLS connector: {e}"))?,
    );
    let mut builder = ureq::AgentBuilder::new()
        .tls_connector(tls)
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(60))
        .timeout_write(Duration::from_secs(15));
    if !follow_redirects {
        builder = builder.redirects(0);
    } else {
        builder = builder.redirects(5);
    }
    Ok(builder.build())
}

fn percent_decode_path(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(val) = u8::from_str_radix(&raw[i + 1..i + 3], 16)
        {
            out.push(val);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn parse_release_from_url(final_url: &str) -> Option<(String, String)> {
    let parsed = Url::parse(final_url).ok()?;
    let decoded_path = percent_decode_path(parsed.path());
    if let Some(pos) = decoded_path.find("/pub/firefox/releases/") {
        let rest = &decoded_path[pos + "/pub/firefox/releases/".len()..];
        let (ver, rel) = rest.split_once('/')?;
        if !ver.is_empty() && !rel.is_empty() {
            return Some((ver.to_string(), rel.to_string()));
        }
    }
    None
}

fn parse_uncompressed_content_length(resp: &ureq::Response) -> Option<u64> {
    if let Some(enc) = resp.header("Content-Encoding") {
        let low = enc.trim().to_ascii_lowercase();
        if !low.is_empty() && low != "identity" {
            return None;
        }
    }
    resp.header("Content-Length")
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|&n| n > 0)
}

pub fn discover_latest_firefox(lang_override: Option<&str>) -> Result<DiscoveredRelease, String> {
    if std::env::var("VELA_GECKO_FORCE_OFFLINE").ok().as_deref() == Some("1") {
        return Err("offline".to_string());
    }
    let os_target = mozilla_os_target();
    let preferred_lang = lang_override
        .map(str::to_string)
        .unwrap_or_else(detect_system_lang);

    if let Ok(custom_url) = std::env::var("VELA_GECKO_DOWNLOAD_URL")
        && !custom_url.trim().is_empty()
    {
        let validated = validate_download_url(custom_url.trim())?;
        let agent = build_agent(true)?;
        let resp = agent
            .head(validated.as_str())
            .set("Accept-Encoding", "identity")
            .call()
            .map_err(|e| format!("HEAD failed for custom Gecko URL: {e}"))?;
        let final_url = resp.get_url().to_string();
        let dl_bytes = parse_uncompressed_content_length(&resp);
        let etag = resp.header("ETag").map(str::to_string);
        let (version, rel_path) = parse_release_from_url(&final_url).unwrap_or_else(|| {
            let fname = validated
                .path_segments()
                .and_then(|mut s| s.next_back())
                .unwrap_or("firefox.bin")
                .to_string();
            ("999.0.0-test".to_string(), percent_decode_path(&fname))
        });
        return Ok(DiscoveredRelease {
            version,
            download_url: final_url,
            rel_path,
            download_bytes: dl_bytes,
            estimated_installed_bytes: dl_bytes.map(estimate_installed_bytes),
            etag,
            lang: preferred_lang,
        });
    }

    let mut langs_to_try = vec![preferred_lang.clone()];
    if preferred_lang != "en-US" {
        langs_to_try.push("en-US".to_string());
    }

    let no_redir = build_agent(false)?;
    let follow = build_agent(true)?;
    let mut last_err = String::new();

    for lang in langs_to_try {
        let entry_url = format!(
            "https://download.mozilla.org/?product=firefox-latest-ssl&os={os_target}&lang={lang}"
        );
        let location = match no_redir.head(&entry_url).call() {
            Ok(resp) => match resp.header("Location") {
                Some(loc) => loc.to_string(),
                None => resp.get_url().to_string(),
            },
            Err(ureq::Error::Status(code, resp)) if (300..400).contains(&code) => {
                match resp.header("Location") {
                    Some(loc) => loc.to_string(),
                    None => {
                        last_err = format!("Redirect {code} missing Location header");
                        continue;
                    }
                }
            }
            Err(e) => {
                last_err = format!("Mozilla discovery failed for {lang}: {e}");
                continue;
            }
        };

        let validated_loc = match validate_download_url(&location) {
            Ok(u) => u,
            Err(e) => {
                last_err = e;
                continue;
            }
        };

        let Some((version, rel_path)) = parse_release_from_url(validated_loc.as_str()) else {
            last_err = format!("Could not parse Firefox version from redirect URL: {validated_loc}");
            continue;
        };

        let head_resp = follow
            .head(validated_loc.as_str())
            .set("Accept-Encoding", "identity")
            .call()
            .map_err(|e| format!("Failed reading Firefox download metadata: {e}"))?;
        let dl_bytes = parse_uncompressed_content_length(&head_resp);
        let etag = head_resp.header("ETag").map(str::to_string);
        return Ok(DiscoveredRelease {
            version,
            download_url: head_resp.get_url().to_string(),
            rel_path,
            download_bytes: dl_bytes,
            estimated_installed_bytes: dl_bytes.map(estimate_installed_bytes),
            etag,
            lang,
        });
    }

    Err(if last_err.is_empty() {
        "Unable to discover latest Firefox release".to_string()
    } else {
        last_err
    })
}

pub fn required_disk_bytes(download_bytes: u64, estimated_installed_bytes: u64) -> u64 {
    if let Ok(raw) = std::env::var("VELA_GECKO_MIN_FREE_BYTES")
        && let Ok(val) = raw.trim().parse::<u64>()
    {
        return val;
    }
    download_bytes
        .saturating_add(estimated_installed_bytes.saturating_mul(2))
        .saturating_add(EXTRA_DISK_HEADROOM_BYTES)
}

pub fn free_disk_bytes(path: &Path) -> Option<u64> {
    let mut probe = path.to_path_buf();
    while !probe.exists() {
        if let Some(p) = probe.parent() {
            probe = p.to_path_buf();
        } else {
            break;
        }
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        use windows::core::PCWSTR;
        let mut wide: Vec<u16> = probe.as_os_str().encode_wide().collect();
        wide.push(0);
        let mut avail: u64 = 0;
        let res = unsafe {
            GetDiskFreeSpaceExW(
                PCWSTR(wide.as_ptr()),
                Some(&mut avail as *mut u64),
                None,
                None,
            )
        };
        res.ok().map(|_| avail)
    }
    #[cfg(unix)]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        let c_path = CString::new(probe.as_os_str().as_bytes()).ok()?;
        let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
        let rc = unsafe { libc::statvfs(c_path.as_ptr(), &mut stat) };
        if rc == 0 {
            Some((stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64))
        } else {
            None
        }
    }
    #[cfg(not(any(target_os = "windows", unix)))]
    {
        None
    }
}

pub fn is_metered_network(override_metered: bool) -> bool {
    if override_metered {
        return false;
    }
    if std::env::var("VELA_GECKO_FORCE_METERED").ok().as_deref() == Some("1") {
        return true;
    }
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Networking::NetworkListManager::{
            INetworkCostManager, NLM_CONNECTION_COST_FIXED, NLM_CONNECTION_COST_OVERDATALIMIT,
            NLM_CONNECTION_COST_ROAMING, NLM_CONNECTION_COST_VARIABLE, NetworkListManager,
        };
        use windows::Win32::System::Com::{
            CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
        };
        unsafe {
            let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
            let need_uninit = hr.is_ok();
            let result = (|| -> Option<bool> {
                let mgr: INetworkCostManager =
                    CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL).ok()?;
                let mut cost: u32 = 0;
                mgr.GetCost(&mut cost, std::ptr::null()).ok()?;
                let mask = (NLM_CONNECTION_COST_FIXED.0
                    | NLM_CONNECTION_COST_VARIABLE.0
                    | NLM_CONNECTION_COST_ROAMING.0
                    | NLM_CONNECTION_COST_OVERDATALIMIT.0) as u32;
                Some((cost & mask) != 0)
            })();
            if need_uninit {
                CoUninitialize();
            }
            return result.unwrap_or(false);
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(out) = std::process::Command::new("nmcli")
            .args(["-t", "-f", "METERED", "dev", "status"])
            .output()
            && out.status.success()
        {
            let txt = String::from_utf8_lossy(&out.stdout);
            return txt
                .lines()
                .any(|l| l.trim().to_ascii_lowercase().starts_with("yes"));
        }
        false
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        false
    }
}

pub fn dir_size_bytes(dir: &Path) -> u64 {
    let mut total = 0u64;
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            total = total.saturating_add(dir_size_bytes(&entry.path()));
        } else if ft.is_file()
            && let Ok(meta) = entry.metadata()
        {
            total = total.saturating_add(meta.len());
        }
    }
    total
}

fn file_mtime_secs(path: &Path) -> u64 {
    fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn save_download_state(path: &Path, st: &DownloadState) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string(st) {
        let _ = fs::write(path, json);
    }
}

fn load_download_state(path: &Path) -> Option<DownloadState> {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
}

fn parse_content_range_start(hdr: &str) -> Option<u64> {
    let rest = hdr.trim().strip_prefix("bytes ")?;
    let (start_s, _) = rest.split_once('-')?;
    start_s.trim().parse::<u64>().ok()
}

pub fn download_with_resume<F>(
    url: &str,
    version: &str,
    initial_expected_bytes: Option<u64>,
    initial_etag: Option<&str>,
    part_path: &Path,
    state_path: &Path,
    cancel: &AtomicBool,
    mut on_progress: F,
) -> Result<u64, String>
where
    F: FnMut(u64, Option<u64>),
{
    let validated = validate_download_url(url)?;
    if let Some(parent) = part_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed creating download dir: {e}"))?;
    }
    let agent = build_agent(true)?;

    for attempt in 0..2 {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".to_string());
        }
        let saved = load_download_state(state_path);
        let mut offset = if part_path.is_file()
            && saved
                .as_ref()
                .is_some_and(|s| s.url == validated.as_str() && s.version == version)
        {
            fs::metadata(part_path).map(|m| m.len()).unwrap_or(0)
        } else {
            0
        };
        let mut etag = saved
            .as_ref()
            .filter(|s| s.url == validated.as_str() && s.version == version)
            .and_then(|s| s.etag.clone())
            .or_else(|| initial_etag.map(str::to_string));
        let mut expected_bytes = saved
            .as_ref()
            .filter(|s| s.url == validated.as_str() && s.version == version)
            .and_then(|s| s.expected_bytes)
            .or(initial_expected_bytes);

        let mut req = agent
            .get(validated.as_str())
            .set("Accept-Encoding", "identity");
        if offset > 0 {
            req = req.set("Range", &format!("bytes={offset}-"));
            if let Some(ref e) = etag
                && !e.is_empty()
            {
                req = req.set("If-Range", e);
            }
        }

        let resp = match req.call() {
            Ok(r) => r,
            Err(ureq::Error::Status(416, _)) => {
                if let Some(exp) = expected_bytes
                    && offset == exp
                {
                    on_progress(offset, Some(exp));
                    return Ok(offset);
                }
                let _ = fs::remove_file(part_path);
                let _ = fs::remove_file(state_path);
                if attempt == 0 {
                    continue;
                }
                return Err("HTTP 416 range error while downloading Gecko".to_string());
            }
            Err(ureq::Error::Status(code, _)) => {
                return Err(format!("HTTP {code} while downloading Gecko"));
            }
            Err(e) => {
                return Err(format!("Network error downloading Gecko: {e}"));
            }
        };

        let status = resp.status();
        let mut file = if status == 206 && offset > 0 {
            if let Some(cr) = resp.header("Content-Range")
                && let Some(start) = parse_content_range_start(cr)
                && start != offset
            {
                let _ = fs::remove_file(part_path);
                let _ = fs::remove_file(state_path);
                if attempt == 0 {
                    continue;
                }
                return Err("Server returned mismatched Content-Range offset".to_string());
            }
            if let Some(new_etag) = resp.header("ETag") {
                etag = Some(new_etag.to_string());
            }
            if let Some(cr) = resp.header("Content-Range")
                && let Some((_, total_s)) = cr.rsplit_once('/')
                && let Ok(total) = total_s.trim().parse::<u64>()
            {
                expected_bytes = Some(total);
            }
            OpenOptions::new()
                .create(true)
                .append(true)
                .open(part_path)
                .map_err(|e| format!("Failed opening partial file for append: {e}"))?
        } else if status == 200 {
            offset = 0;
            expected_bytes = parse_uncompressed_content_length(&resp).or(expected_bytes);
            if let Some(new_etag) = resp.header("ETag") {
                etag = Some(new_etag.to_string());
            }
            File::create(part_path)
                .map_err(|e| format!("Failed creating partial download file: {e}"))?
        } else {
            return Err(format!("Unexpected HTTP status {status} downloading Gecko"));
        };

        let mut reader = resp.into_reader();
        let mut buf = [0u8; 64 * 1024];
        let mut downloaded = offset;
        let mut last_report = Instant::now();
        let mut last_pct: u8 = 255;

        loop {
            if cancel.load(Ordering::Relaxed) {
                save_download_state(
                    state_path,
                    &DownloadState {
                        url: validated.as_str().to_string(),
                        version: version.to_string(),
                        etag: etag.clone(),
                        expected_bytes,
                        downloaded_bytes: downloaded,
                    },
                );
                return Err("cancelled".to_string());
            }
            let n = reader.read(&mut buf).map_err(|e| {
                save_download_state(
                    state_path,
                    &DownloadState {
                        url: validated.as_str().to_string(),
                        version: version.to_string(),
                        etag: etag.clone(),
                        expected_bytes,
                        downloaded_bytes: downloaded,
                    },
                );
                format!("Read error downloading Gecko: {e}")
            })?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])
                .map_err(|e| format!("Write error saving Gecko download: {e}"))?;
            downloaded = downloaded.saturating_add(n as u64);

            let pct = expected_bytes
                .filter(|&e| e > 0)
                .map(|e| ((downloaded.saturating_mul(100)) / e).min(100) as u8)
                .unwrap_or(0);
            if last_report.elapsed() >= Duration::from_millis(PROGRESS_THROTTLE_MS)
                || pct != last_pct
            {
                last_report = Instant::now();
                last_pct = pct;
                save_download_state(
                    state_path,
                    &DownloadState {
                        url: validated.as_str().to_string(),
                        version: version.to_string(),
                        etag: etag.clone(),
                        expected_bytes,
                        downloaded_bytes: downloaded,
                    },
                );
                on_progress(downloaded, expected_bytes);
            }
        }
        file.flush()
            .map_err(|e| format!("Failed flushing Gecko download: {e}"))?;
        drop(file);

        if let Some(exp) = expected_bytes
            && downloaded != exp
        {
            let _ = fs::remove_file(part_path);
            let _ = fs::remove_file(state_path);
            return Err(format!(
                "Truncated Gecko download: got {downloaded} bytes, expected {exp} bytes"
            ));
        }

        let _ = fs::remove_file(state_path);
        on_progress(downloaded, expected_bytes.or(Some(downloaded)));
        return Ok(downloaded);
    }

    Err("Failed downloading Gecko after retry".to_string())
}

fn compute_file_sha256(path: &Path) -> Result<String, String> {
    let mut f = File::open(path).map_err(|e| format!("Failed opening file for SHA-256: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f
            .read(&mut buf)
            .map_err(|e| format!("Failed reading file for SHA-256: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    Ok(out)
}

fn fetch_url_bytes(url: &str) -> Result<Vec<u8>, String> {
    let validated = validate_download_url(url)?;
    let agent = build_agent(true)?;
    let resp = agent
        .get(validated.as_str())
        .set("Accept-Encoding", "identity")
        .call()
        .map_err(|e| format!("Failed fetching {url}: {e}"))?;
    let mut out = Vec::new();
    resp.into_reader()
        .take(8 * 1024 * 1024)
        .read_to_end(&mut out)
        .map_err(|e| format!("Failed reading {url}: {e}"))?;
    Ok(out)
}

pub fn verify_release_checksums(
    releases_base: &str,
    rel_path: &str,
    file_path: &Path,
    now_unix: u64,
) -> Result<String, String> {
    let base = releases_base.trim_end_matches('/');
    let key_bytes = fetch_url_bytes(&format!("{base}/KEY"))?;
    let sums_bytes = fetch_url_bytes(&format!("{base}/SHA256SUMS"))?;
    let sig_bytes = fetch_url_bytes(&format!("{base}/SHA256SUMS.asc"))?;

    let key_armor = std::str::from_utf8(&key_bytes)
        .map_err(|_| "Mozilla KEY file is not valid UTF-8".to_string())?;
    let sig_armor = std::str::from_utf8(&sig_bytes)
        .map_err(|_| "Mozilla SHA256SUMS.asc is not valid UTF-8".to_string())?;
    let sums_text = std::str::from_utf8(&sums_bytes)
        .map_err(|_| "Mozilla SHA256SUMS is not valid UTF-8".to_string())?;

    let skip_pin_local = local_http_test_allowed()
        && std::env::var("VELA_GECKO_SKIP_OS_SIG_FOR_LOCAL_TEST")
            .ok()
            .as_deref()
            == Some("1")
        && base.starts_with("http://");

    if !skip_pin_local {
        let _verified = verify_sha256sums_signature(key_armor, sig_armor, &sums_bytes, now_unix)
            .map_err(|e| format!("OpenPGP verification failed: {e}"))?;
    }

    let expected_sha = parse_sha256sums_entry(sums_text, rel_path).ok_or_else(|| {
        format!("Missing SHA-256 checksum entry for '{rel_path}' in SHA256SUMS")
    })?;
    let actual_sha = compute_file_sha256(file_path)?;
    if !actual_sha.eq_ignore_ascii_case(&expected_sha) {
        return Err(format!(
            "SHA-256 mismatch for '{rel_path}': expected {expected_sha}, got {actual_sha}"
        ));
    }
    Ok(actual_sha)
}

#[cfg(target_os = "windows")]
fn verify_windows_authenticode(path: &Path) -> Result<(), String> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Security::Cryptography::{
        CERT_NAME_ATTR_TYPE, CERT_QUERY_CONTENT_FLAG_PKCS7_SIGNED_EMBED,
        CERT_QUERY_FORMAT_FLAG_BINARY, CERT_QUERY_OBJECT_FILE, CertCloseStore,
        CertEnumCertificatesInStore, CertFreeCertificateContext, CertGetNameStringW,
        CryptQueryObject, HCERTSTORE,
    };
    use windows::Win32::Security::WinTrust::{
        WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO,
        WTD_CHOICE_FILE, WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY,
        WTD_UI_NONE, WinVerifyTrust,
    };
    use windows::core::{GUID, PCWSTR};

    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);

    unsafe {
        let mut file_info = WINTRUST_FILE_INFO {
            cbStruct: std::mem::size_of::<WINTRUST_FILE_INFO>() as u32,
            pcwszFilePath: PCWSTR(wide.as_ptr()),
            hFile: windows::Win32::Foundation::HANDLE::default(),
            pgKnownSubject: std::ptr::null_mut(),
        };
        let mut data = WINTRUST_DATA {
            cbStruct: std::mem::size_of::<WINTRUST_DATA>() as u32,
            dwUIChoice: WTD_UI_NONE,
            fdwRevocationChecks: WTD_REVOKE_NONE,
            dwUnionChoice: WTD_CHOICE_FILE,
            Anonymous: WINTRUST_DATA_0 {
                pFile: &mut file_info,
            },
            dwStateAction: WTD_STATEACTION_VERIFY,
            ..Default::default()
        };
        let mut action: GUID = WINTRUST_ACTION_GENERIC_VERIFY_V2;
        let status = WinVerifyTrust(
            HWND::default(),
            &mut action,
            &mut data as *mut WINTRUST_DATA as *mut c_void,
        );
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        let _ = WinVerifyTrust(
            HWND::default(),
            &mut action,
            &mut data as *mut WINTRUST_DATA as *mut c_void,
        );
        if status != 0 {
            return Err(format!(
                "WinVerifyTrust failed for {} (status 0x{status:08x})",
                path.display()
            ));
        }

        let mut store: HCERTSTORE = HCERTSTORE::default();
        let qres = CryptQueryObject(
            CERT_QUERY_OBJECT_FILE,
            wide.as_ptr() as *const c_void,
            CERT_QUERY_CONTENT_FLAG_PKCS7_SIGNED_EMBED,
            CERT_QUERY_FORMAT_FLAG_BINARY,
            0,
            None,
            None,
            None,
            Some(&mut store),
            None,
            None,
        );
        if qres.is_err() || store.is_invalid() {
            return Err(format!(
                "Could not read Authenticode certificates from {}",
                path.display()
            ));
        }

        let mut found_mozilla = false;
        let mut prev = std::ptr::null();
        loop {
            let ctx = CertEnumCertificatesInStore(store, Some(prev));
            if ctx.is_null() {
                break;
            }
            let oid = b"2.5.4.10\0"; // szOID_ORGANIZATION_NAME (O)
            let mut buf = [0u16; 256];
            let len = CertGetNameStringW(
                ctx,
                CERT_NAME_ATTR_TYPE,
                0,
                Some(oid.as_ptr() as *const c_void),
                Some(&mut buf),
            );
            if len > 1 {
                let org = String::from_utf16_lossy(&buf[..(len - 1) as usize]);
                if org.trim().eq_ignore_ascii_case("Mozilla Corporation") {
                    found_mozilla = true;
                    let _ = CertFreeCertificateContext(Some(ctx));
                    break;
                }
            }
            prev = ctx;
        }
        let _ = CertCloseStore(Some(store), 0);
        if !found_mozilla {
            return Err(format!(
                "Authenticode signer organization is not Mozilla Corporation for {}",
                path.display()
            ));
        }
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn extract_and_verify_windows(
    installer_path: &Path,
    staging_ver: &Path,
    skip_os_sig: bool,
) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    if !skip_os_sig {
        verify_windows_authenticode(installer_path)?;
    }
    let tmp_extract = staging_ver.with_file_name(format!(
        "{}-extract",
        staging_ver
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("tmp")
    ));
    let _ = fs::remove_dir_all(&tmp_extract);
    let _ = fs::remove_dir_all(staging_ver);
    fs::create_dir_all(&tmp_extract).map_err(|e| e.to_string())?;
    fs::create_dir_all(staging_ver).map_err(|e| e.to_string())?;

    let status = std::process::Command::new(installer_path)
        .arg(format!("/ExtractDir={}", tmp_extract.to_string_lossy()))
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .status()
        .map_err(|e| format!("Failed launching Firefox installer extractor: {e}"))?;
    if !status.success() {
        let _ = fs::remove_dir_all(&tmp_extract);
        let _ = fs::remove_dir_all(staging_ver);
        return Err(format!(
            "Firefox silent extraction failed with status {status}"
        ));
    }

    let extracted_core = tmp_extract.join("core");
    let target_core = staging_ver.join("core");
    if !extracted_core.is_dir() {
        let _ = fs::remove_dir_all(&tmp_extract);
        let _ = fs::remove_dir_all(staging_ver);
        return Err("Extracted Firefox package missing core/ directory".to_string());
    }
    fs::rename(&extracted_core, &target_core)
        .map_err(|e| format!("Failed moving extracted core/ into staging: {e}"))?;
    let _ = fs::remove_dir_all(&tmp_extract);

    let firefox_exe = target_core.join("firefox.exe");
    if !firefox_exe.is_file() {
        let _ = fs::remove_dir_all(staging_ver);
        return Err("Extracted Firefox core/ missing firefox.exe".to_string());
    }
    if !skip_os_sig {
        verify_windows_authenticode(&firefox_exe)?;
    }
    Ok(())
}

#[cfg(target_os = "macos")]
struct DmgUnmountGuard {
    mount_point: PathBuf,
    mounted: bool,
}

#[cfg(target_os = "macos")]
impl Drop for DmgUnmountGuard {
    fn drop(&mut self) {
        if self.mounted {
            let ok = std::process::Command::new("hdiutil")
                .arg("detach")
                .arg(&self.mount_point)
                .status()
                .is_ok_and(|s| s.success());
            if !ok {
                let _ = std::process::Command::new("hdiutil")
                    .arg("detach")
                    .arg("-force")
                    .arg(&self.mount_point)
                    .status();
            }
            let _ = fs::remove_dir(&self.mount_point);
        }
    }
}

#[cfg(target_os = "macos")]
fn extract_and_verify_macos(
    dmg_path: &Path,
    staging_ver: &Path,
    skip_os_sig: bool,
) -> Result<(), String> {
    let _ = fs::remove_dir_all(staging_ver);
    fs::create_dir_all(staging_ver).map_err(|e| e.to_string())?;
    let mnt = staging_ver.with_file_name(format!(
        "{}-mnt",
        staging_ver
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("tmp")
    ));
    let _ = fs::remove_dir_all(&mnt);
    fs::create_dir_all(&mnt).map_err(|e| e.to_string())?;

    let attach = std::process::Command::new("hdiutil")
        .arg("attach")
        .arg("-nobrowse")
        .arg("-readonly")
        .arg(dmg_path)
        .arg("-mountpoint")
        .arg(&mnt)
        .output()
        .map_err(|e| format!("Failed launching hdiutil: {e}"))?;
    if !attach.status.success() {
        let _ = fs::remove_dir(&mnt);
        let _ = fs::remove_dir_all(staging_ver);
        return Err(format!(
            "hdiutil attach failed: {}",
            String::from_utf8_lossy(&attach.stderr).trim()
        ));
    }
    let _guard = DmgUnmountGuard {
        mount_point: mnt.clone(),
        mounted: true,
    };

    let src_app = mnt.join("Firefox.app");
    let dst_app = staging_ver.join("Firefox.app");
    if !src_app.is_dir() {
        let _ = fs::remove_dir_all(staging_ver);
        return Err("Mounted DMG does not contain Firefox.app".to_string());
    }
    let ditto = std::process::Command::new("ditto")
        .arg(&src_app)
        .arg(&dst_app)
        .output()
        .map_err(|e| format!("Failed launching ditto: {e}"))?;
    if !ditto.status.success() {
        let _ = fs::remove_dir_all(staging_ver);
        return Err(format!(
            "ditto failed: {}",
            String::from_utf8_lossy(&ditto.stderr).trim()
        ));
    }

    if !skip_os_sig {
        let verify = std::process::Command::new("codesign")
            .arg("--verify")
            .arg("--deep")
            .arg("--strict")
            .arg(&dst_app)
            .output()
            .map_err(|e| format!("Failed launching codesign --verify: {e}"))?;
        if !verify.status.success() {
            let _ = fs::remove_dir_all(staging_ver);
            return Err(format!(
                "codesign verify failed: {}",
                String::from_utf8_lossy(&verify.stderr).trim()
            ));
        }

        let info = std::process::Command::new("codesign")
            .arg("-dvv")
            .arg(&dst_app)
            .output()
            .map_err(|e| format!("Failed launching codesign -dvv: {e}"))?;
        let stderr = String::from_utf8_lossy(&info.stderr);
        if !stderr.contains("Identifier=org.mozilla.firefox")
            || !stderr.contains("TeamIdentifier=43AQ936H96")
        {
            let _ = fs::remove_dir_all(staging_ver);
            return Err("Firefox.app codesign Identifier/TeamIdentifier mismatch".to_string());
        }

        let spctl = std::process::Command::new("spctl")
            .arg("--assess")
            .arg("--type")
            .arg("execute")
            .arg(&dst_app)
            .output()
            .map_err(|e| format!("Failed launching spctl: {e}"))?;
        if !spctl.status.success() {
            let _ = fs::remove_dir_all(staging_ver);
            return Err(format!(
                "spctl assessment failed: {}",
                String::from_utf8_lossy(&spctl.stderr).trim()
            ));
        }
    }

    Ok(())
}

pub fn validate_tar_rel_path(path: &Path) -> Result<PathBuf, String> {
    let mut clean = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Normal(part) => {
                let s = part.to_string_lossy();
                if s.contains('\0') {
                    return Err("Refused tar entry with NUL byte".to_string());
                }
                clean.push(part);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("Refused unsafe tar entry path: {}", path.display()));
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err("Refused empty tar entry path".to_string());
    }
    Ok(clean)
}

#[cfg(any(target_os = "linux", test))]
pub fn extract_tar_xz_safe(archive_path: &Path, dst_dir: &Path) -> Result<(), String> {
    struct TmpFileGuard(PathBuf);
    impl Drop for TmpFileGuard {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    let _ = fs::remove_dir_all(dst_dir);
    fs::create_dir_all(dst_dir).map_err(|e| e.to_string())?;
    let canon_root = fs::canonicalize(dst_dir).map_err(|e| e.to_string())?;

    let tmp_tar = dst_dir.with_file_name(format!(
        "{}-{}-{}.tar.tmp",
        dst_dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("gecko"),
        now_unix_ms(),
        std::process::id()
    ));
    let _tmp_guard = TmpFileGuard(tmp_tar.clone());

    let mut f = std::io::BufReader::new(
        File::open(archive_path).map_err(|e| format!("Failed opening archive: {e}"))?,
    );
    let mut tmp_out = std::io::BufWriter::new(
        File::create(&tmp_tar).map_err(|e| format!("Failed creating temp tar file: {e}"))?,
    );
    lzma_rs::xz_decompress(&mut f, &mut tmp_out)
        .map_err(|e| format!("Failed decompressing xz archive: {e}"))?;
    tmp_out
        .flush()
        .map_err(|e| format!("Failed flushing temp tar file: {e}"))?;
    drop(tmp_out);

    let tar_file = File::open(&tmp_tar).map_err(|e| format!("Failed reopening temp tar: {e}"))?;
    let mut archive = tar::Archive::new(tar_file);
    for entry_res in archive
        .entries()
        .map_err(|e| format!("Failed reading tar entries: {e}"))?
    {
        let mut entry = entry_res.map_err(|e| format!("Bad tar entry: {e}"))?;
        let raw_path = entry
            .path()
            .map_err(|e| format!("Bad tar entry path: {e}"))?
            .into_owned();
        if raw_path.as_os_str() == "." {
            continue;
        }
        let rel = validate_tar_rel_path(&raw_path)?;
        let out_path = canon_root.join(&rel);
        let etype = entry.header().entry_type();

        if etype.is_symlink() || etype.is_hard_link() {
            let link_target = entry
                .link_name()
                .map_err(|e| format!("Bad tar link target: {e}"))?
                .ok_or("Tar link entry missing target")?;
            if link_target.is_absolute()
                || link_target
                    .to_string_lossy()
                    .starts_with(['/', '\\'])
            {
                return Err(format!(
                    "Refused absolute tar symlink target: {}",
                    link_target.display()
                ));
            }
            let parent = out_path.parent().unwrap_or(&canon_root);
            let mut normalized = parent.to_path_buf();
            for comp in link_target.components() {
                match comp {
                    Component::Normal(p) => normalized.push(p),
                    Component::CurDir => {}
                    Component::ParentDir => {
                        if !normalized.pop() || !normalized.starts_with(&canon_root) {
                            return Err(format!(
                                "Refused escaping tar symlink target: {}",
                                link_target.display()
                            ));
                        }
                    }
                    Component::RootDir | Component::Prefix(_) => {
                        return Err("Refused unsafe tar symlink target".to_string());
                    }
                }
            }
            if !normalized.starts_with(&canon_root) {
                return Err("Refused tar symlink escaping extraction root".to_string());
            }
            #[cfg(unix)]
            if etype.is_symlink() {
                if let Some(p) = out_path.parent() {
                    fs::create_dir_all(p).map_err(|e| e.to_string())?;
                }
                let _ = fs::remove_file(&out_path);
                std::os::unix::fs::symlink(link_target.as_ref(), &out_path)
                    .map_err(|e| format!("Failed creating symlink: {e}"))?;
            }
            continue;
        }

        if etype.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
        } else if etype.is_file() {
            if let Some(p) = out_path.parent() {
                fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            entry
                .unpack(&out_path)
                .map_err(|e| format!("Failed extracting {}: {e}", rel.display()))?;
            #[cfg(unix)]
            if let Ok(mode) = entry.header().mode() {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&out_path, fs::Permissions::from_mode(mode & 0o777));
            }
        }
    }
    Ok(())
}

fn remove_dir_all_with_retry(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Ok(());
    }
    let mut last_err = String::new();
    for attempt in 0..4 {
        match fs::remove_dir_all(path) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => {
                last_err = format!("Failed removing {}: {e}", path.display());
                if attempt < 3 {
                    std::thread::sleep(Duration::from_millis(120 * (attempt + 1)));
                }
            }
        }
    }
    Err(last_err)
}

fn move_aside_if_undeletable(path: &Path, engines_dir: &Path) -> Result<(), String> {
    if !path.exists() {
        return Ok(());
    }
    if remove_dir_all_with_retry(path).is_ok() {
        return Ok(());
    }
    let _ = fs::create_dir_all(engines_dir);
    let trash = engines_dir.join(format!(
        "firefox-trash-{}-{}",
        now_unix_ms(),
        std::process::id()
    ));
    fs::rename(path, &trash).map_err(|e| {
        format!(
            "Failed clearing {} (and failed moving aside to {}): {e}",
            path.display(),
            trash.display()
        )
    })
}

fn sweep_trash_dirs(engines_dir: &Path) -> Vec<String> {
    let mut errs = Vec::new();
    let Ok(entries) = fs::read_dir(engines_dir) else {
        return errs;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with("firefox-trash-")
            && let Err(e) = remove_dir_all_with_retry(&entry.path())
        {
            errs.push(e);
        }
    }
    errs
}

/// Applies a staged verified update ONLY while Gecko is stopped.
/// Moves `firefox` -> `firefox-prev`, `firefox-staging/<ver>` -> `firefox`,
/// and records `pending_health_check`.
pub fn apply_pending_update_if_stopped(data_dir: &Path) -> Option<String> {
    let paths = GeckoPaths::new(data_dir);
    let mut meta = GeckoMeta::load(data_dir);
    let ver = meta.pending_update_version.clone()?;
    let staged = paths.staging_version_dir(&ver);
    if managed_binary_in_dir(&staged).is_none() {
        meta.pending_update_version = None;
        let _ = meta.save(data_dir);
        return None;
    }

    let _ = sweep_trash_dirs(&paths.engines_dir);
    if let Err(e) = move_aside_if_undeletable(&paths.prev_dir, &paths.engines_dir) {
        eprintln!("Failed clearing previous Gecko backup dir: {e}");
        return None;
    }
    if paths.active_dir.exists()
        && let Err(e) = fs::rename(&paths.active_dir, &paths.prev_dir)
    {
        eprintln!("Failed backing up previous Gecko dir: {e}");
        return None;
    }
    if let Err(e) = fs::rename(&staged, &paths.active_dir) {
        eprintln!("Failed promoting staged Gecko update: {e}");
        if paths.prev_dir.exists() && !paths.active_dir.exists() {
            let _ = fs::rename(&paths.prev_dir, &paths.active_dir);
        }
        return None;
    }
    meta.pending_update_version = None;
    meta.pending_health_check = Some(ver.clone());
    let _ = meta.save(data_dir);
    Some(ver)
}

/// Called immediately after the first BiDi `session.new()` handshake succeeds.
/// Records exact installed size and deletes `engines/firefox-prev` immediately.
pub fn mark_health_check_passed(data_dir: &Path) -> Option<u64> {
    let paths = GeckoPaths::new(data_dir);
    if !paths.active_dir.is_dir() {
        return None;
    }
    let mut meta = GeckoMeta::load(data_dir);
    if let Some(ver) = meta.pending_health_check.take() {
        meta.installed_version = Some(ver);
    }
    let exact = dir_size_bytes(&paths.active_dir);
    if exact > 0 {
        meta.installed_bytes = Some(exact);
    }
    // Change #3: delete rollback backup IMMEDIATELY after first successful BiDi health check.
    if paths.prev_dir.exists()
        && let Err(e) = remove_dir_all_with_retry(&paths.prev_dir)
    {
        eprintln!("Warning: could not remove previous Gecko backup: {e}");
    }
    for e in sweep_trash_dirs(&paths.engines_dir) {
        eprintln!("Warning: could not sweep Gecko trash dir: {e}");
    }
    let _ = meta.save(data_dir);
    if exact > 0 { Some(exact) } else { None }
}

/// Rolls back a failed Gecko update: removes (or atomically moves aside) broken `engines/firefox`,
/// restores `engines/firefox-prev` -> `engines/firefox`, and adds the broken version to `failed_versions`.
pub fn rollback_failed_update(data_dir: &Path) -> Option<String> {
    let paths = GeckoPaths::new(data_dir);
    let mut meta = GeckoMeta::load(data_dir);
    let bad_ver = meta.pending_health_check.take()?;
    if paths.active_dir.exists()
        && let Err(e) = move_aside_if_undeletable(&paths.active_dir, &paths.engines_dir)
    {
        eprintln!("Failed clearing broken Gecko dir during rollback: {e}");
        return None;
    }
    if paths.prev_dir.exists()
        && let Err(e) = fs::rename(&paths.prev_dir, &paths.active_dir)
    {
        eprintln!("Failed restoring previous Gecko backup during rollback: {e}");
        return None;
    }
    if !meta.failed_versions.contains(&bad_ver) {
        meta.failed_versions.push(bad_ver.clone());
    }
    meta.pending_update_version = None;
    let _ = meta.save(data_dir);
    Some(bad_ver)
}

/// Deletes ONLY Vela's managed Gecko directories under `<data_dir>/engines/`.
/// NEVER touches the user's own Firefox installation or profile.
/// Returns `Err` if any `engines/firefox*` entry could not be removed.
pub fn remove_managed_gecko(data_dir: &Path) -> Result<(), String> {
    let paths = GeckoPaths::new(data_dir);
    let mut errs = Vec::new();
    for p in [
        &paths.active_dir,
        &paths.prev_dir,
        &paths.staging_dir,
        &paths.download_dir,
    ] {
        if p.exists()
            && let Err(e) = remove_dir_all_with_retry(p)
        {
            errs.push(e);
        }
    }
    errs.extend(sweep_trash_dirs(&paths.engines_dir));
    if errs.is_empty() {
        if paths.meta_path.is_file()
            && let Err(e) = fs::remove_file(&paths.meta_path)
        {
            return Err(format!("Failed removing {}: {e}", paths.meta_path.display()));
        }
        Ok(())
    } else {
        Err(errs.join("; "))
    }
}

pub fn probe_system_firefox(data_dir: &Path, rt: &Runtime) -> Option<(PathBuf, String)> {
    let bin = detect_system_firefox_binary()?;
    let path_str = bin.to_string_lossy().to_string();
    let mtime = file_mtime_secs(&bin);
    let mut meta = GeckoMeta::load(data_dir);

    if let Some(ref cache) = meta.system_probe_cache
        && cache.path == path_str
        && cache.mtime_sec == mtime
    {
        if cache.bidi_ok
            && let Some(ref ver) = cache.version
            && is_valid_firefox_major(ver)
        {
            return Some((bin, ver.clone()));
        }
        return None;
    }

    let version = read_firefox_version(&bin);
    let major_ok = version
        .as_deref()
        .is_some_and(is_valid_firefox_major);
    let bidi_ok = if major_ok {
        run_headless_bidi_probe(data_dir, &bin, rt)
    } else {
        false
    };

    meta.system_probe_cache = Some(SystemProbeCache {
        path: path_str,
        mtime_sec: mtime,
        version: version.clone(),
        bidi_ok,
    });
    let _ = meta.save(data_dir);

    if bidi_ok {
        version.map(|v| (bin, v))
    } else {
        None
    }
}

fn run_headless_bidi_probe(data_dir: &Path, bin: &Path, rt: &Runtime) -> bool {
    let probe_profile = data_dir.join("profiles").join("gecko-probe");
    let _ = fs::remove_dir_all(&probe_profile);
    if fs::create_dir_all(&probe_profile).is_err() {
        return false;
    }
    let _ = fs::write(probe_profile.join("user.js"), GeckoProfileManager::USER_JS);
    let Ok(port) = GeckoProfileManager::pick_free_port() else {
        let _ = fs::remove_dir_all(&probe_profile);
        return false;
    };

    let mut cmd = std::process::Command::new(bin);
    cmd.env("MOZ_NO_REMOTE", "1")
        .env("MOZ_DISABLE_LAUNCHER_PROCESS", "1")
        .args([
            "--headless",
            "--no-remote",
            "--profile",
            &probe_profile.to_string_lossy(),
            "--remote-debugging-port",
            &port.to_string(),
            "--remote-allow-hosts",
            "localhost,127.0.0.1",
            "about:blank",
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }

    let Ok(mut child) = cmd.spawn() else {
        let _ = fs::remove_dir_all(&probe_profile);
        return false;
    };

    let ws_url = format!("ws://127.0.0.1:{port}/session");
    let ok = rt.block_on(async {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(12);
        while tokio::time::Instant::now() < deadline {
            if let Ok(Ok((client, _rx))) =
                tokio::time::timeout(Duration::from_millis(800), FirefoxBiDiClient::connect(&ws_url))
                    .await
            {
                let res = tokio::time::timeout(Duration::from_secs(6), client.session_new()).await;
                if matches!(res, Ok(Ok(_))) {
                    let _ = tokio::time::timeout(Duration::from_secs(1), client.close_browser()).await;
                    return true;
                }
                return false;
            }
            tokio::time::sleep(Duration::from_millis(120)).await;
        }
        false
    });

    let _ = child.kill();
    let _ = child.wait();
    let _ = fs::remove_dir_all(&probe_profile);
    ok
}

pub struct GeckoSetupManager {
    data_dir: PathBuf,
    cancel: Arc<AtomicBool>,
    in_flight: Arc<AtomicBool>,
}

impl GeckoSetupManager {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            data_dir,
            cancel: Arc::new(AtomicBool::new(false)),
            in_flight: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn cancel_handle(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.cancel)
    }

    pub fn is_busy(&self) -> bool {
        self.in_flight.load(Ordering::Relaxed)
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn reset_cancel(&self) {
        self.cancel.store(false, Ordering::Relaxed);
    }

    /// Computes initial status snapshot without blocking on network or probing.
    pub fn initial_status(&self, user_removed: bool, window_notice_shown: bool) -> GeckoSetupStatus {
        let meta = GeckoMeta::load(&self.data_dir);
        let paths = GeckoPaths::new(&self.data_dir);
        let sep = separate_window_platform();

        if let Some(_bin) = detect_managed_firefox_binary(&self.data_dir) {
            let exact = meta.installed_bytes.or_else(|| {
                let sz = dir_size_bytes(&paths.active_dir);
                if sz > 0 { Some(sz) } else { None }
            });
            return GeckoSetupStatus {
                state: "ready".to_string(),
                source: "managed".to_string(),
                version: meta.installed_version,
                progress_pct: 100,
                downloaded_bytes: meta.download_bytes.unwrap_or(0),
                download_bytes: meta.download_bytes,
                installed_bytes: exact,
                installed_bytes_exact: exact.is_some(),
                update_pending_version: meta.pending_update_version,
                error_message: None,
                user_removed: false,
                separate_window_platform: sep,
                window_notice_shown,
            };
        }

        if user_removed {
            return GeckoSetupStatus {
                state: "removed".to_string(),
                source: "none".to_string(),
                version: None,
                progress_pct: 0,
                downloaded_bytes: 0,
                download_bytes: meta.download_bytes,
                installed_bytes: meta
                    .download_bytes
                    .map(estimate_installed_bytes),
                installed_bytes_exact: false,
                update_pending_version: None,
                error_message: None,
                user_removed: true,
                separate_window_platform: sep,
                window_notice_shown,
            };
        }

        GeckoSetupStatus {
            state: "idle".to_string(),
            source: "none".to_string(),
            version: None,
            progress_pct: 0,
            downloaded_bytes: 0,
            download_bytes: meta.download_bytes,
            installed_bytes: meta.download_bytes.map(estimate_installed_bytes),
            installed_bytes_exact: false,
            update_pending_version: None,
            error_message: None,
            user_removed: false,
            separate_window_platform: sep,
            window_notice_shown,
        }
    }

    pub fn spawn_setup<F>(
        &self,
        rt: Arc<Runtime>,
        override_metered: bool,
        window_notice_shown: bool,
        on_update: F,
    ) -> bool
    where
        F: Fn(GeckoSetupStatus) + Send + Sync + 'static,
    {
        if self
            .in_flight
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return false;
        }
        self.reset_cancel();
        let data_dir = self.data_dir.clone();
        let cancel = Arc::clone(&self.cancel);
        let in_flight = Arc::clone(&self.in_flight);
        let sep = separate_window_platform();

        std::thread::spawn(move || {
            let emit = |st: GeckoSetupStatus| on_update(st);
            let run_result = (|| {
                // 1. Check user's own Firefox installation first (Change #5).
                emit(GeckoSetupStatus {
                    state: "checking".to_string(),
                    source: "none".to_string(),
                    separate_window_platform: sep,
                    window_notice_shown,
                    ..Default::default()
                });
                if let Some((sys_bin, sys_ver)) = probe_system_firefox(&data_dir, &rt) {
                    let parent_dir = sys_bin
                        .parent()
                        .map(PathBuf::from)
                        .unwrap_or_default();
                    let sz = dir_size_bytes(&parent_dir);
                    emit(GeckoSetupStatus {
                        state: "ready".to_string(),
                        source: "system".to_string(),
                        version: Some(sys_ver),
                        progress_pct: 100,
                        downloaded_bytes: 0,
                        download_bytes: None,
                        installed_bytes: if sz > 0 { Some(sz) } else { None },
                        installed_bytes_exact: sz > 0,
                        update_pending_version: None,
                        error_message: None,
                        user_removed: false,
                        separate_window_platform: sep,
                        window_notice_shown,
                    });
                    return;
                }

                // 2. If Vela's managed copy already exists, use it immediately.
                let paths = GeckoPaths::new(&data_dir);
                if detect_managed_firefox_binary(&data_dir).is_some() {
                    let meta = GeckoMeta::load(&data_dir);
                    let exact = meta.installed_bytes.or_else(|| {
                        let s = dir_size_bytes(&paths.active_dir);
                        if s > 0 { Some(s) } else { None }
                    });
                    emit(GeckoSetupStatus {
                        state: "ready".to_string(),
                        source: "managed".to_string(),
                        version: meta.installed_version,
                        progress_pct: 100,
                        downloaded_bytes: meta.download_bytes.unwrap_or(0),
                        download_bytes: meta.download_bytes,
                        installed_bytes: exact,
                        installed_bytes_exact: exact.is_some(),
                        update_pending_version: meta.pending_update_version,
                        error_message: None,
                        user_removed: false,
                        separate_window_platform: sep,
                        window_notice_shown,
                    });
                    return;
                }

                // 3. Metered network check.
                if is_metered_network(override_metered) {
                    emit(GeckoSetupStatus {
                        state: "paused_metered".to_string(),
                        source: "none".to_string(),
                        error_message: Some(
                            "Paused on a metered connection. Click Download anyway to continue."
                                .to_string(),
                        ),
                        separate_window_platform: sep,
                        window_notice_shown,
                        ..Default::default()
                    });
                    return;
                }

                // 4. Discover latest Firefox version and real Content-Length.
                let rel = match discover_latest_firefox(None) {
                    Ok(r) => r,
                    Err(e) => {
                        let is_off = e == "offline"
                            || e.to_ascii_lowercase().contains("dns")
                            || e.to_ascii_lowercase().contains("connection")
                            || e.to_ascii_lowercase().contains("timed out");
                        emit(GeckoSetupStatus {
                            state: if is_off { "offline" } else { "error" }.to_string(),
                            source: "none".to_string(),
                            error_message: Some(e),
                            separate_window_platform: sep,
                            window_notice_shown,
                            ..Default::default()
                        });
                        return;
                    }
                };

                let est_installed = rel.estimated_installed_bytes.unwrap_or(320 * 1024 * 1024);
                let dl_size_est = rel.download_bytes.unwrap_or(90 * 1024 * 1024);
                let req_bytes = required_disk_bytes(dl_size_est, est_installed);
                if let Some(free) = free_disk_bytes(&data_dir)
                    && free < req_bytes
                {
                    emit(GeckoSetupStatus {
                        state: "paused_disk".to_string(),
                        source: "none".to_string(),
                        version: Some(rel.version),
                        download_bytes: rel.download_bytes,
                        installed_bytes: rel.estimated_installed_bytes,
                        installed_bytes_exact: false,
                        error_message: Some(format!(
                            "Not enough free disk space. Need at least {} free ({} available).",
                            crate::models::format_bytes(req_bytes),
                            crate::models::format_bytes(free)
                        )),
                        separate_window_platform: sep,
                        window_notice_shown,
                        ..Default::default()
                    });
                    return;
                }

                // 5. Resumable download.
                let part_path = paths.part_path(&rel.version);
                let state_path = paths.state_path();
                emit(GeckoSetupStatus {
                    state: "downloading".to_string(),
                    source: "none".to_string(),
                    version: Some(rel.version.clone()),
                    progress_pct: 0,
                    downloaded_bytes: 0,
                    download_bytes: rel.download_bytes,
                    installed_bytes: rel.estimated_installed_bytes,
                    installed_bytes_exact: false,
                    separate_window_platform: sep,
                    window_notice_shown,
                    ..Default::default()
                });

                let dl_res = download_with_resume(
                    &rel.download_url,
                    &rel.version,
                    rel.download_bytes,
                    rel.etag.as_deref(),
                    &part_path,
                    &state_path,
                    &cancel,
                    |done, total| {
                        let pct = total
                            .filter(|&t| t > 0)
                            .map(|t| ((done.saturating_mul(100)) / t).min(100) as u8)
                            .unwrap_or(0);
                        emit(GeckoSetupStatus {
                            state: "downloading".to_string(),
                            source: "none".to_string(),
                            version: Some(rel.version.clone()),
                            progress_pct: pct,
                            downloaded_bytes: done,
                            download_bytes: total.or(rel.download_bytes),
                            installed_bytes: rel.estimated_installed_bytes,
                            installed_bytes_exact: false,
                            separate_window_platform: sep,
                            window_notice_shown,
                            ..Default::default()
                        });
                    },
                );
                let downloaded_total = match dl_res {
                    Ok(n) => n,
                    Err(e) if e == "cancelled" => {
                        let _ = fs::remove_file(&part_path);
                        let _ = fs::remove_file(&state_path);
                        return;
                    }
                    Err(e) => {
                        let _ = fs::remove_file(&part_path);
                        let _ = fs::remove_file(&state_path);
                        emit(GeckoSetupStatus {
                            state: "error".to_string(),
                            source: "none".to_string(),
                            version: Some(rel.version),
                            error_message: Some(e),
                            separate_window_platform: sep,
                            window_notice_shown,
                            ..Default::default()
                        });
                        return;
                    }
                };

                // 6. Verify OpenPGP + SHA-256.
                emit(GeckoSetupStatus {
                    state: "verifying".to_string(),
                    source: "none".to_string(),
                    version: Some(rel.version.clone()),
                    progress_pct: 100,
                    downloaded_bytes: downloaded_total,
                    download_bytes: Some(downloaded_total),
                    installed_bytes: rel.estimated_installed_bytes,
                    installed_bytes_exact: false,
                    separate_window_platform: sep,
                    window_notice_shown,
                    ..Default::default()
                });
                let releases_base = std::env::var("VELA_GECKO_RELEASES_BASE")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| {
                        format!(
                            "https://releases.mozilla.org/pub/firefox/releases/{}",
                            rel.version
                        )
                    });
                if let Err(e) = verify_release_checksums(
                    &releases_base,
                    &rel.rel_path,
                    &part_path,
                    now_unix_secs(),
                ) {
                    let _ = fs::remove_file(&part_path);
                    let _ = fs::remove_file(&state_path);
                    emit(GeckoSetupStatus {
                        state: "error".to_string(),
                        source: "none".to_string(),
                        version: Some(rel.version),
                        error_message: Some(e),
                        separate_window_platform: sep,
                        window_notice_shown,
                        ..Default::default()
                    });
                    return;
                }

                // 7. Extract and verify OS signature.
                emit(GeckoSetupStatus {
                    state: "extracting".to_string(),
                    source: "none".to_string(),
                    version: Some(rel.version.clone()),
                    progress_pct: 100,
                    downloaded_bytes: downloaded_total,
                    download_bytes: Some(downloaded_total),
                    installed_bytes: rel.estimated_installed_bytes,
                    installed_bytes_exact: false,
                    separate_window_platform: sep,
                    window_notice_shown,
                    ..Default::default()
                });

                let staging_ver = paths.staging_version_dir(&rel.version);
                let skip_os_sig = local_http_test_allowed()
                    && std::env::var("VELA_GECKO_SKIP_OS_SIG_FOR_LOCAL_TEST")
                        .ok()
                        .as_deref()
                        == Some("1");

                let extract_res = {
                    #[cfg(target_os = "windows")]
                    {
                        extract_and_verify_windows(&part_path, &staging_ver, skip_os_sig)
                    }
                    #[cfg(target_os = "macos")]
                    {
                        extract_and_verify_macos(&part_path, &staging_ver, skip_os_sig)
                    }
                    #[cfg(target_os = "linux")]
                    {
                        let _ = skip_os_sig;
                        extract_tar_xz_safe(&part_path, &staging_ver)
                    }
                    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
                    {
                        let _ = skip_os_sig;
                        Err("Unsupported platform for managed Gecko extraction".to_string())
                    }
                };
                let _ = fs::remove_file(&part_path);
                let _ = fs::remove_file(&state_path);
                if let Err(e) = extract_res {
                    let _ = fs::remove_dir_all(&staging_ver);
                    emit(GeckoSetupStatus {
                        state: "error".to_string(),
                        source: "none".to_string(),
                        version: Some(rel.version),
                        error_message: Some(e),
                        separate_window_platform: sep,
                        window_notice_shown,
                        ..Default::default()
                    });
                    return;
                }

                // 8. Promote staging -> active.
                if paths.active_dir.exists()
                    && let Err(e) = move_aside_if_undeletable(&paths.active_dir, &paths.engines_dir)
                {
                    let _ = fs::remove_dir_all(&staging_ver);
                    emit(GeckoSetupStatus {
                        state: "error".to_string(),
                        source: "none".to_string(),
                        version: Some(rel.version),
                        error_message: Some(e),
                        separate_window_platform: sep,
                        window_notice_shown,
                        ..Default::default()
                    });
                    return;
                }
                if let Err(e) = fs::rename(&staging_ver, &paths.active_dir) {
                    let _ = fs::remove_dir_all(&staging_ver);
                    emit(GeckoSetupStatus {
                        state: "error".to_string(),
                        source: "none".to_string(),
                        version: Some(rel.version),
                        error_message: Some(format!("Failed activating managed Gecko: {e}")),
                        separate_window_platform: sep,
                        window_notice_shown,
                        ..Default::default()
                    });
                    return;
                }
                let exact = dir_size_bytes(&paths.active_dir);
                let mut meta = GeckoMeta::load(&data_dir);
                meta.installed_version = Some(rel.version.clone());
                meta.installed_bytes = Some(exact);
                meta.download_bytes = Some(downloaded_total);
                meta.last_update_check_ms = now_unix_ms();
                meta.pending_update_version = None;
                meta.pending_health_check = None;
                let _ = meta.save(&data_dir);

                emit(GeckoSetupStatus {
                    state: "ready".to_string(),
                    source: "managed".to_string(),
                    version: Some(rel.version),
                    progress_pct: 100,
                    downloaded_bytes: downloaded_total,
                    download_bytes: Some(downloaded_total),
                    installed_bytes: Some(exact),
                    installed_bytes_exact: true,
                    update_pending_version: None,
                    error_message: None,
                    user_removed: false,
                    separate_window_platform: sep,
                    window_notice_shown,
                });
            })();
            let _ = run_result;
            in_flight.store(false, Ordering::SeqCst);
        });
        true
    }

    /// Background 24h update check for managed Gecko ONLY.
    /// Downloads, verifies, and stages into `engines/firefox-staging/<new_ver>/` without touching running Gecko.
    pub fn spawn_update_check<F>(&self, window_notice_shown: bool, on_update: F) -> bool
    where
        F: Fn(GeckoSetupStatus) + Send + Sync + 'static,
    {
        if self
            .in_flight
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return false;
        }
        self.reset_cancel();
        let data_dir = self.data_dir.clone();
        let cancel = Arc::clone(&self.cancel);
        let in_flight = Arc::clone(&self.in_flight);
        let sep = separate_window_platform();

        std::thread::spawn(move || {
            let paths = GeckoPaths::new(&data_dir);
            let mut meta = GeckoMeta::load(&data_dir);
            meta.last_update_check_ms = now_unix_ms();
            let _ = meta.save(&data_dir);

            if detect_managed_firefox_binary(&data_dir).is_none() || is_metered_network(false) {
                in_flight.store(false, Ordering::SeqCst);
                return;
            }
            let Ok(rel) = discover_latest_firefox(None) else {
                in_flight.store(false, Ordering::SeqCst);
                return;
            };
            if meta.installed_version.as_deref() == Some(rel.version.as_str())
                || meta.pending_update_version.as_deref() == Some(rel.version.as_str())
                || meta.failed_versions.contains(&rel.version)
            {
                in_flight.store(false, Ordering::SeqCst);
                return;
            }
            let est_installed = rel.estimated_installed_bytes.unwrap_or(320 * 1024 * 1024);
            let dl_size_est = rel.download_bytes.unwrap_or(90 * 1024 * 1024);
            let req_bytes = required_disk_bytes(dl_size_est, est_installed);
            if let Some(free) = free_disk_bytes(&data_dir)
                && free < req_bytes
            {
                in_flight.store(false, Ordering::SeqCst);
                return;
            }

            let part_path = paths.part_path(&rel.version);
            let state_path = paths.state_path();
            let dl_res = download_with_resume(
                &rel.download_url,
                &rel.version,
                rel.download_bytes,
                rel.etag.as_deref(),
                &part_path,
                &state_path,
                &cancel,
                |_, _| {},
            );
            let Ok(_downloaded) = dl_res else {
                let _ = fs::remove_file(&part_path);
                let _ = fs::remove_file(&state_path);
                in_flight.store(false, Ordering::SeqCst);
                return;
            };

            let releases_base = std::env::var("VELA_GECKO_RELEASES_BASE")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| {
                    format!(
                        "https://releases.mozilla.org/pub/firefox/releases/{}",
                        rel.version
                    )
                });
            if verify_release_checksums(&releases_base, &rel.rel_path, &part_path, now_unix_secs())
                .is_err()
            {
                let _ = fs::remove_file(&part_path);
                let _ = fs::remove_file(&state_path);
                in_flight.store(false, Ordering::SeqCst);
                return;
            }

            let staging_ver = paths.staging_version_dir(&rel.version);
            let skip_os_sig = local_http_test_allowed()
                && std::env::var("VELA_GECKO_SKIP_OS_SIG_FOR_LOCAL_TEST")
                    .ok()
                    .as_deref()
                    == Some("1");
            let extract_ok = {
                #[cfg(target_os = "windows")]
                {
                    extract_and_verify_windows(&part_path, &staging_ver, skip_os_sig).is_ok()
                }
                #[cfg(target_os = "macos")]
                {
                    extract_and_verify_macos(&part_path, &staging_ver, skip_os_sig).is_ok()
                }
                #[cfg(target_os = "linux")]
                {
                    let _ = skip_os_sig;
                    extract_tar_xz_safe(&part_path, &staging_ver).is_ok()
                }
                #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
                {
                    let _ = skip_os_sig;
                    false
                }
            };
            let _ = fs::remove_file(&part_path);
            let _ = fs::remove_file(&state_path);
            if !extract_ok {
                let _ = fs::remove_dir_all(&staging_ver);
                in_flight.store(false, Ordering::SeqCst);
                return;
            }

            let mut meta = GeckoMeta::load(&data_dir);
            meta.pending_update_version = Some(rel.version.clone());
            let _ = meta.save(&data_dir);

            let exact = meta.installed_bytes.or_else(|| {
                let s = dir_size_bytes(&paths.active_dir);
                if s > 0 { Some(s) } else { None }
            });
            on_update(GeckoSetupStatus {
                state: "ready".to_string(),
                source: "managed".to_string(),
                version: meta.installed_version,
                progress_pct: 100,
                downloaded_bytes: meta.download_bytes.unwrap_or(0),
                download_bytes: meta.download_bytes,
                installed_bytes: exact,
                installed_bytes_exact: exact.is_some(),
                update_pending_version: Some(rel.version),
                error_message: None,
                user_removed: false,
                separate_window_platform: sep,
                window_notice_shown,
            });
            in_flight.store(false, Ordering::SeqCst);
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn write_tar_xz(path: &Path, tar_bytes: &[u8]) {
        let mut reader = Cursor::new(tar_bytes);
        let mut xz_out = Vec::new();
        lzma_rs::xz_compress(&mut reader, &mut xz_out).expect("xz compress");
        fs::write(path, xz_out).expect("write tar.xz");
    }

    fn temp_test_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "vela-gecko-tar-test-{tag}-{}-{}",
            now_unix_ms(),
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir temp");
        dir
    }

    #[test]
    fn extract_tar_xz_safe_extracts_clean_archive_and_cleans_tmp() {
        let dir = temp_test_dir("clean");
        let archive_path = dir.join("good.tar.xz");
        let dst = dir.join("out");

        let mut tar_buf = Vec::new();
        {
            let mut builder = tar::Builder::new(&mut tar_buf);
            let data = b"hello gecko";
            let mut hdr = tar::Header::new_gnu();
            hdr.set_size(data.len() as u64);
            hdr.set_mode(0o644);
            hdr.set_cksum();
            builder
                .append_data(&mut hdr, "firefox/marker.txt", &data[..])
                .expect("append file");
            builder.finish().expect("finish tar");
        }
        write_tar_xz(&archive_path, &tar_buf);

        extract_tar_xz_safe(&archive_path, &dst).expect("clean tar.xz should extract");
        assert_eq!(
            fs::read(dst.join("firefox").join("marker.txt")).expect("read extracted"),
            b"hello gecko"
        );
        let leftover_tmp = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().ends_with(".tar.tmp"));
        assert!(!leftover_tmp, "temp .tar.tmp file must be cleaned up");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn extract_tar_xz_safe_rejects_traversal_and_absolute_symlink() {
        let dir = temp_test_dir("reject");

        // 1. Path traversal: write raw GNU tar header directly (tar::Builder rejects `..`).
        let trav_archive = dir.join("trav.tar.xz");
        let mut tar_buf = Vec::new();
        {
            let mut hdr = tar::Header::new_gnu();
            let raw_name = b"../escape.txt";
            let hdr_bytes = hdr.as_mut_bytes();
            hdr_bytes[..raw_name.len()].copy_from_slice(raw_name);
            hdr.set_entry_type(tar::EntryType::Regular);
            hdr.set_size(3);
            hdr.set_mode(0o644);
            hdr.set_cksum();
            tar_buf.extend_from_slice(hdr.as_bytes());
            let mut data_block = [0u8; 512];
            data_block[..3].copy_from_slice(b"bad");
            tar_buf.extend_from_slice(&data_block);
            tar_buf.extend_from_slice(&[0u8; 1024]);
        }
        write_tar_xz(&trav_archive, &tar_buf);
        let err = extract_tar_xz_safe(&trav_archive, &dir.join("out-trav")).unwrap_err();
        assert!(err.contains("unsafe tar entry path"), "unexpected err: {err}");

        // 2. Absolute symlink target
        let sym_archive = dir.join("sym.tar.xz");
        let mut sym_tar = Vec::new();
        {
            let mut builder = tar::Builder::new(&mut sym_tar);
            let mut hdr = tar::Header::new_gnu();
            hdr.set_entry_type(tar::EntryType::Symlink);
            hdr.set_size(0);
            hdr.set_mode(0o777);
            builder
                .append_link(&mut hdr, "firefox/badlink", "/etc/passwd")
                .expect("append symlink");
            builder.finish().expect("finish sym tar");
        }
        write_tar_xz(&sym_archive, &sym_tar);
        let err2 = extract_tar_xz_safe(&sym_archive, &dir.join("out-sym")).unwrap_err();
        assert!(
            err2.contains("absolute tar symlink target"),
            "unexpected err: {err2}"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}

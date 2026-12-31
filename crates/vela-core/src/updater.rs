use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::time::{Duration, Instant};

const RELEASES_PAGE_URL: &str = "https://github.com/eugmars825/vela-browser/releases";
const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/eugmars825/vela-browser/releases/latest";
const TEST_API_URL_ENV: &str = "VELA_UPDATE_TEST_API_URL";

const ALLOWED_GITHUB_HOSTS: &[&str] = &[
    "github.com",
    "api.github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
    "github-releases.githubusercontent.com",
];

const MAX_REDIRECTS: usize = 5;
const MAX_API_BODY_BYTES: u64 = 2 * 1024 * 1024;
const MAX_SUMS_BYTES: u64 = 1024 * 1024;
const DOWNLOAD_CHUNK_SIZE: usize = 64 * 1024;
const RELEASE_NOTES_MAX_CHARS: usize = 280;
const PROGRESS_EMIT_INTERVAL: Duration = Duration::from_millis(120);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateCheckResult {
    pub status: String,
    pub current_version: String,
    pub latest_version: Option<String>,
    pub release_url: String,
    pub message: String,
    #[serde(default)]
    pub asset_name: Option<String>,
    #[serde(default)]
    pub asset_url: Option<String>,
    #[serde(default)]
    pub asset_size: Option<u64>,
    #[serde(default)]
    pub checksums_url: Option<String>,
    #[serde(default)]
    pub release_notes: Option<String>,
}

impl UpdateCheckResult {
    fn offline_or_error(current_version: &str) -> Self {
        Self {
            status: "offline_or_error".to_string(),
            current_version: current_version.to_string(),
            latest_version: None,
            release_url: RELEASES_PAGE_URL.to_string(),
            message: "Could not check GitHub Releases. Check network access.".to_string(),
            asset_name: None,
            asset_url: None,
            asset_size: None,
            checksums_url: None,
            release_notes: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateInstallState {
    pub state: String,
    pub target_version: Option<String>,
    pub progress_pct: u8,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub staged_path: Option<String>,
    pub message: String,
    pub error_message: Option<String>,
}

impl UpdateInstallState {
    pub fn idle() -> Self {
        Self {
            state: "idle".to_string(),
            target_version: None,
            progress_pct: 0,
            downloaded_bytes: 0,
            total_bytes: None,
            staged_path: None,
            message: String::new(),
            error_message: None,
        }
    }

    pub fn is_active(&self) -> bool {
        matches!(
            self.state.as_str(),
            "downloading" | "verifying" | "installing" | "restarting"
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateLaunchOutcome {
    Restarting { message: String },
    ManualFallback { path: PathBuf, message: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct AllowedOrigin {
    scheme: String,
    host: String,
    port: u16,
}

impl AllowedOrigin {
    fn from_url(url: &url::Url) -> Option<Self> {
        let port = url.port_or_known_default()?;
        let host = url.host_str()?.to_string();
        Some(Self {
            scheme: url.scheme().to_string(),
            host,
            port,
        })
    }

    fn matches(&self, url: &url::Url) -> bool {
        if url.scheme() != self.scheme {
            return false;
        }
        if !is_strict_loopback_ip(url) {
            return false;
        }
        url.host_str() == Some(self.host.as_str()) && url.port_or_known_default() == Some(self.port)
    }
}

fn is_strict_loopback_ip(url: &url::Url) -> bool {
    match url.host() {
        Some(url::Host::Ipv4(v4)) => v4.is_loopback() && v4 == std::net::Ipv4Addr::LOCALHOST,
        Some(url::Host::Ipv6(v6)) => v6.is_loopback() && v6 == std::net::Ipv6Addr::LOCALHOST,
        _ => false,
    }
}

fn parse_loopback_test_api_url(raw: &str) -> Result<url::Url, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Empty loopback test URL".to_string());
    }
    let parsed = url::Url::parse(trimmed)
        .map_err(|e| format!("Invalid {TEST_API_URL_ENV}: {e}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(format!(
            "Rejected {TEST_API_URL_ENV} scheme '{}'; only http/https allowed",
            parsed.scheme()
        ));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(format!("Rejected {TEST_API_URL_ENV} containing userinfo"));
    }
    if !is_strict_loopback_ip(&parsed) {
        return Err(format!(
            "Rejected {TEST_API_URL_ENV} host '{}'; only 127.0.0.1 or [::1] allowed",
            parsed.host_str().unwrap_or("")
        ));
    }
    if parsed.port_or_known_default().is_none() {
        return Err(format!("Rejected {TEST_API_URL_ENV} without valid port"));
    }
    Ok(parsed)
}

fn read_configured_test_api_url() -> Result<Option<url::Url>, String> {
    match std::env::var(TEST_API_URL_ENV) {
        Ok(raw) if !raw.trim().is_empty() => parse_loopback_test_api_url(&raw).map(Some),
        _ => Ok(None),
    }
}

fn configured_loopback_origin() -> Option<AllowedOrigin> {
    read_configured_test_api_url()
        .ok()
        .flatten()
        .and_then(|u| AllowedOrigin::from_url(&u))
}

fn is_allowed_github_url(url: &url::Url) -> bool {
    if url.scheme() != "https" {
        return false;
    }
    if !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    if let Some(port) = url.port()
        && port != 443
    {
        return false;
    }
    let Some(url::Host::Domain(domain)) = url.host() else {
        return false;
    };
    let lower = domain.to_ascii_lowercase();
    ALLOWED_GITHUB_HOSTS.contains(&lower.as_str())
}

fn validate_url_with_origin(
    raw: &str,
    allowed_loopback: Option<&AllowedOrigin>,
) -> Result<url::Url, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Empty update URL".to_string());
    }
    let parsed = url::Url::parse(trimmed).map_err(|e| format!("Invalid update URL: {e}"))?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("Rejected update URL containing userinfo".to_string());
    }
    if is_allowed_github_url(&parsed) {
        return Ok(parsed);
    }
    if let Some(origin) = allowed_loopback
        && origin.matches(&parsed)
    {
        return Ok(parsed);
    }
    Err(format!(
        "Rejected untrusted update URL host '{}'",
        parsed.host_str().unwrap_or("")
    ))
}

/// Validates an update download or release URL against the official GitHub Releases HTTPS
/// host allowlist (plus the exact loopback origin of `VELA_UPDATE_TEST_API_URL` when that
/// variable holds a valid `127.0.0.1` or `[::1]` URL).
pub fn validate_release_download_url(raw: &str) -> Result<url::Url, String> {
    let origin = configured_loopback_origin();
    validate_url_with_origin(raw, origin.as_ref())
}

fn is_safe_asset_filename(name: &str) -> bool {
    if name.is_empty() || name == "." || name == ".." {
        return false;
    }
    if name.contains('/') || name.contains('\\') || name.contains('\0') || name.contains(':') {
        return false;
    }
    if name.contains("..") {
        return false;
    }
    true
}

fn sanitize_version_dir_name(version: &str) -> String {
    let mut out = String::with_capacity(version.len());
    for ch in version.trim().chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_') {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches(|c| c == '.' || c == '_');
    if trimmed.is_empty() || trimmed.contains("..") {
        "latest".to_string()
    } else {
        trimmed.to_string()
    }
}

fn truncate_release_notes(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let total_chars = trimmed.chars().count();
    if total_chars <= RELEASE_NOTES_MAX_CHARS {
        Some(trimmed.to_string())
    } else {
        let mut s: String = trimmed.chars().take(RELEASE_NOTES_MAX_CHARS - 3).collect();
        if let Some(pos) = s.rfind(char::is_whitespace)
            && pos >= RELEASE_NOTES_MAX_CHARS / 2
        {
            s.truncate(pos);
        }
        s = s.trim_end().to_string();
        s.push_str("...");
        Some(s)
    }
}

fn split_version(raw: &str) -> ((u64, u64, u64), Option<&str>) {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let no_build = stripped.split('+').next().unwrap_or(stripped);
    let (core, pre) = match no_build.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (no_build, None),
    };
    let mut parts = core.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
    let major = parts.next().unwrap_or(0);
    let minor = parts.next().unwrap_or(0);
    let patch = parts.next().unwrap_or(0);
    ((major, minor, patch), pre)
}

pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let (core_a, pre_a) = split_version(a);
    let (core_b, pre_b) = split_version(b);
    match core_a.cmp(&core_b) {
        Ordering::Equal => match (pre_a, pre_b) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(pa), Some(pb)) => pa.cmp(pb),
        },
        ord => ord,
    }
}

fn pick_release_assets(
    val: &serde_json::Value,
    target_os: &str,
    allowed_loopback: Option<&AllowedOrigin>,
) -> (Option<String>, Option<String>, Option<u64>, Option<String>) {
    let Some(assets) = val.get("assets").and_then(|v| v.as_array()) else {
        return (None, None, None, None);
    };

    let mut chosen: Option<(String, String, Option<u64>)> = None;
    let mut mac_fallback: Option<(String, String, Option<u64>)> = None;
    let mut checksums_url: Option<String> = None;

    for asset in assets {
        let Some(name) = asset.get("name").and_then(|v| v.as_str()).map(str::trim) else {
            continue;
        };
        if !is_safe_asset_filename(name) {
            continue;
        }
        let Some(dl_url) = asset
            .get("browser_download_url")
            .and_then(|v| v.as_str())
            .map(str::trim)
        else {
            continue;
        };
        let validated = match validate_url_with_origin(dl_url, allowed_loopback) {
            Ok(u) => u.to_string(),
            Err(_) => continue,
        };
        let size = asset
            .get("size")
            .and_then(|v| v.as_u64())
            .filter(|&n| n > 0);
        let lower = name.to_ascii_lowercase();

        if name == "SHA256SUMS.txt" {
            checksums_url = Some(validated);
            continue;
        }

        match target_os {
            "windows" if lower.ends_with("-windows-x64.zip") && chosen.is_none() => {
                chosen = Some((name.to_string(), validated, size));
            }
            "macos" => {
                if lower.ends_with("-macos-universal.dmg") {
                    chosen = Some((name.to_string(), validated, size));
                } else if lower.ends_with(".dmg") && mac_fallback.is_none() {
                    mac_fallback = Some((name.to_string(), validated, size));
                }
            }
            "linux" if lower.ends_with("-linux-x64.tar.gz") && chosen.is_none() => {
                chosen = Some((name.to_string(), validated, size));
            }
            _ => {}
        }
    }

    let final_asset = chosen.or(mac_fallback);
    match final_asset {
        Some((name, url, size)) => (Some(name), Some(url), size, checksums_url),
        None => (None, None, None, checksums_url),
    }
}

fn parse_github_release_json_inner(
    body: &str,
    current_version: &str,
    target_os: &str,
    allowed_loopback: Option<&AllowedOrigin>,
) -> UpdateCheckResult {
    let parsed: Result<serde_json::Value, _> = serde_json::from_str(body);
    let Ok(val) = parsed else {
        return UpdateCheckResult::offline_or_error(current_version);
    };

    if let Some(tag) = val
        .get("tag_name")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
    {
        let raw_html_url = val
            .get("html_url")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(RELEASES_PAGE_URL);
        let release_url = validate_url_with_origin(raw_html_url, allowed_loopback)
            .map(|u| u.to_string())
            .unwrap_or_else(|_| RELEASES_PAGE_URL.to_string());
        let (asset_name, asset_url, asset_size, checksums_url) =
            pick_release_assets(&val, target_os, allowed_loopback);
        let release_notes = val
            .get("body")
            .and_then(|v| v.as_str())
            .and_then(truncate_release_notes);

        return match compare_versions(tag, current_version) {
            Ordering::Greater => UpdateCheckResult {
                status: "update_available".to_string(),
                current_version: current_version.to_string(),
                latest_version: Some(tag.to_string()),
                release_url,
                message: format!("Update available: {tag} (current v{current_version})"),
                asset_name,
                asset_url,
                asset_size,
                checksums_url,
                release_notes,
            },
            Ordering::Equal | Ordering::Less => UpdateCheckResult {
                status: "up_to_date".to_string(),
                current_version: current_version.to_string(),
                latest_version: Some(tag.to_string()),
                release_url,
                message: format!("Up to date (v{current_version})"),
                asset_name,
                asset_url,
                asset_size,
                checksums_url,
                release_notes,
            },
        };
    }

    if val.get("message").and_then(|v| v.as_str()) == Some("Not Found") {
        return UpdateCheckResult {
            status: "no_release".to_string(),
            current_version: current_version.to_string(),
            latest_version: None,
            release_url: RELEASES_PAGE_URL.to_string(),
            message: format!("Up to date (v{current_version}, no tagged GitHub Release yet)"),
            asset_name: None,
            asset_url: None,
            asset_size: None,
            checksums_url: None,
            release_notes: None,
        };
    }

    UpdateCheckResult::offline_or_error(current_version)
}

pub fn parse_github_release_json_for_os(
    body: &str,
    current_version: &str,
    target_os: &str,
) -> UpdateCheckResult {
    let origin = configured_loopback_origin();
    parse_github_release_json_inner(body, current_version, target_os, origin.as_ref())
}

pub fn parse_github_release_json(body: &str, current_version: &str) -> UpdateCheckResult {
    parse_github_release_json_for_os(body, current_version, std::env::consts::OS)
}

fn build_update_agent(timeout_read_secs: u64) -> Result<ureq::Agent, String> {
    let tls = Arc::new(
        ureq::native_tls::TlsConnector::new()
            .map_err(|e| format!("Failed initializing TLS connector: {e}"))?,
    );
    Ok(ureq::AgentBuilder::new()
        .tls_connector(tls)
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(timeout_read_secs))
        .timeout_write(Duration::from_secs(10))
        .redirects(0)
        .build())
}

fn get_with_validated_redirects(
    agent: &ureq::Agent,
    initial_url: &str,
    headers: &[(&str, &str)],
    allowed_loopback: Option<&AllowedOrigin>,
) -> Result<(url::Url, ureq::Response), String> {
    let mut current = validate_url_with_origin(initial_url, allowed_loopback)?;
    for _ in 0..=MAX_REDIRECTS {
        let mut req = agent.get(current.as_str());
        for (k, v) in headers {
            req = req.set(k, v);
        }
        match req.call() {
            Ok(resp) => return Ok((current, resp)),
            Err(ureq::Error::Status(code, resp)) if (300..400).contains(&code) => {
                let loc = resp
                    .header("Location")
                    .ok_or_else(|| format!("Redirect HTTP {code} missing Location header"))?;
                let next = current
                    .join(loc.trim())
                    .map_err(|e| format!("Invalid redirect URL: {e}"))?;
                current = validate_url_with_origin(next.as_str(), allowed_loopback)?;
            }
            Err(ureq::Error::Status(code, _)) => {
                return Err(format!("Update server returned HTTP {code}"));
            }
            Err(e) => return Err(format!("Update request failed: {e}")),
        }
    }
    Err("Too many redirects while fetching update".to_string())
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

fn read_bounded_utf8(resp: ureq::Response, max_bytes: u64) -> Result<String, String> {
    let mut buf = Vec::new();
    resp.into_reader()
        .take(max_bytes)
        .read_to_end(&mut buf)
        .map_err(|e| format!("Failed reading response body: {e}"))?;
    String::from_utf8(buf).map_err(|_| "Response body was not valid UTF-8".to_string())
}

/// Opt-in release check against GitHub Releases (or a valid loopback `VELA_UPDATE_TEST_API_URL`)
/// using `ureq` with native TLS and a 10s timeout. Zero background telemetry.
pub fn check_latest_release(current_version: &str) -> UpdateCheckResult {
    let (target_url, allowed_origin) = match read_configured_test_api_url() {
        Ok(Some(test_url)) => {
            let origin = AllowedOrigin::from_url(&test_url);
            (test_url.to_string(), origin)
        }
        Ok(None) => (LATEST_RELEASE_API.to_string(), None),
        Err(_) => return UpdateCheckResult::offline_or_error(current_version),
    };

    let Ok(agent) = build_update_agent(10) else {
        return UpdateCheckResult::offline_or_error(current_version);
    };
    let ua = format!("VelaBrowser/{current_version}");
    let headers = [
        ("Accept", "application/vnd.github+json"),
        ("User-Agent", ua.as_str()),
    ];

    let mut current = match validate_url_with_origin(&target_url, allowed_origin.as_ref()) {
        Ok(u) => u,
        Err(_) => return UpdateCheckResult::offline_or_error(current_version),
    };
    for _ in 0..=MAX_REDIRECTS {
        let mut req = agent.get(current.as_str());
        for (k, v) in &headers {
            req = req.set(k, v);
        }
        match req.call() {
            Ok(resp) => {
                let Ok(body) = read_bounded_utf8(resp, MAX_API_BODY_BYTES) else {
                    return UpdateCheckResult::offline_or_error(current_version);
                };
                return parse_github_release_json_inner(
                    &body,
                    current_version,
                    std::env::consts::OS,
                    allowed_origin.as_ref(),
                );
            }
            Err(ureq::Error::Status(404, resp)) => {
                let Ok(body) = read_bounded_utf8(resp, MAX_API_BODY_BYTES) else {
                    return UpdateCheckResult::offline_or_error(current_version);
                };
                return parse_github_release_json_inner(
                    &body,
                    current_version,
                    std::env::consts::OS,
                    allowed_origin.as_ref(),
                );
            }
            Err(ureq::Error::Status(code, resp)) if (300..400).contains(&code) => {
                let Some(loc) = resp.header("Location") else {
                    return UpdateCheckResult::offline_or_error(current_version);
                };
                let Ok(next) = current.join(loc.trim()) else {
                    return UpdateCheckResult::offline_or_error(current_version);
                };
                match validate_url_with_origin(next.as_str(), allowed_origin.as_ref()) {
                    Ok(u) => current = u,
                    Err(_) => return UpdateCheckResult::offline_or_error(current_version),
                }
            }
            Err(_) => return UpdateCheckResult::offline_or_error(current_version),
        }
    }
    UpdateCheckResult::offline_or_error(current_version)
}

/// Parses a `SHA256SUMS.txt` file and returns the exact lowercase 64-character hex digest
/// matching `<hash>  <asset_name>` or `<hash> *<asset_name>`.
pub fn parse_release_sha256sums(sums_text: &str, asset_name: &str) -> Option<String> {
    let target = asset_name.trim();
    if target.is_empty() || !is_safe_asset_filename(target) {
        return None;
    }
    for raw_line in sums_text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((hash_part, rest)) = line.split_once(char::is_whitespace) else {
            continue;
        };
        if hash_part.len() != 64 || !hash_part.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let file_part = rest.trim_start();
        let file_name = file_part.strip_prefix('*').unwrap_or(file_part).trim_end();
        if file_name == target {
            return Some(hash_part.to_ascii_lowercase());
        }
    }
    None
}

/// Computes the streaming SHA-256 digest of `path` and verifies exact match against `expected_hex`.
pub fn verify_file_sha256(path: &Path, expected_hex: &str) -> Result<(), String> {
    let expected = expected_hex.trim().to_ascii_lowercase();
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Invalid expected SHA-256 digest format".to_string());
    }
    let mut file = File::open(path).map_err(|e| format!("Failed opening file for verification: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; DOWNLOAD_CHUNK_SIZE];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("Failed reading file for verification: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut actual = String::with_capacity(64);
    for byte in digest {
        actual.push_str(&format!("{byte:02x}"));
    }
    if actual != expected {
        return Err(format!(
            "SHA-256 verification failed: expected {expected}, got {actual}"
        ));
    }
    Ok(())
}

struct PartFileGuard {
    path: PathBuf,
    committed: bool,
}

impl PartFileGuard {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            committed: false,
        }
    }

    fn commit(&mut self) {
        self.committed = true;
    }
}

impl Drop for PartFileGuard {
    fn drop(&mut self) {
        if !self.committed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn download_and_verify_update_with_origin<F>(
    data_dir: &Path,
    release: &UpdateCheckResult,
    cancel_flag: &AtomicBool,
    mut on_progress: F,
    allowed_loopback: Option<&AllowedOrigin>,
) -> Result<PathBuf, String>
where
    F: FnMut(UpdateInstallState),
{
    if cancel_flag.load(AtomicOrdering::Relaxed) {
        return Err("Update download canceled.".to_string());
    }
    let target_version = release
        .latest_version
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Release metadata is missing target version.".to_string())?;
    let asset_name = release
        .asset_name
        .as_deref()
        .map(str::trim)
        .filter(|s| is_safe_asset_filename(s))
        .ok_or_else(|| "Release metadata is missing a valid platform asset.".to_string())?;
    let asset_url_raw = release
        .asset_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Release metadata is missing asset download URL.".to_string())?;
    let checksums_url_raw = release
        .checksums_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Release metadata is missing SHA256SUMS.txt URL.".to_string())?;

    let validated_sums_url = validate_url_with_origin(checksums_url_raw, allowed_loopback)?;
    let validated_asset_url = validate_url_with_origin(asset_url_raw, allowed_loopback)?;

    let stage_dir = data_dir
        .join("updates")
        .join(sanitize_version_dir_name(target_version));
    fs::create_dir_all(&stage_dir)
        .map_err(|e| format!("Failed creating update staging directory: {e}"))?;

    let agent = build_update_agent(60)?;
    let ua = format!("VelaBrowser/{}", release.current_version);
    let headers = [("User-Agent", ua.as_str())];

    let (_, sums_resp) =
        get_with_validated_redirects(&agent, validated_sums_url.as_str(), &headers, allowed_loopback)?;
    let sums_text = read_bounded_utf8(sums_resp, MAX_SUMS_BYTES)?;
    let expected_sha = parse_release_sha256sums(&sums_text, asset_name)
        .ok_or_else(|| format!("SHA256SUMS.txt is missing an entry for '{asset_name}'."))?;

    if cancel_flag.load(AtomicOrdering::Relaxed) {
        return Err("Update download canceled.".to_string());
    }

    let (_, asset_resp) =
        get_with_validated_redirects(&agent, validated_asset_url.as_str(), &headers, allowed_loopback)?;
    let content_len = parse_uncompressed_content_length(&asset_resp);
    let total_bytes = content_len.or(release.asset_size.filter(|&n| n > 0));

    let part_path = stage_dir.join(format!("{asset_name}.part"));
    let final_path = stage_dir.join(asset_name);
    let mut guard = PartFileGuard::new(part_path.clone());
    let mut part_file = File::create(&part_path)
        .map_err(|e| format!("Failed creating temporary update file: {e}"))?;

    on_progress(UpdateInstallState {
        state: "downloading".to_string(),
        target_version: Some(target_version.to_string()),
        progress_pct: 0,
        downloaded_bytes: 0,
        total_bytes,
        staged_path: None,
        message: format!("Downloading Vela {target_version}..."),
        error_message: None,
    });

    let mut reader = asset_resp.into_reader();
    let mut buf = [0u8; DOWNLOAD_CHUNK_SIZE];
    let mut downloaded: u64 = 0;
    let mut last_emit = Instant::now();

    loop {
        if cancel_flag.load(AtomicOrdering::Relaxed) {
            drop(part_file);
            return Err("Update download canceled.".to_string());
        }
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("Failed reading update download stream: {e}"))?;
        if n == 0 {
            break;
        }
        if cancel_flag.load(AtomicOrdering::Relaxed) {
            drop(part_file);
            return Err("Update download canceled.".to_string());
        }
        part_file
            .write_all(&buf[..n])
            .map_err(|e| format!("Failed writing update file: {e}"))?;
        downloaded = downloaded
            .checked_add(n as u64)
            .ok_or_else(|| "Downloaded byte counter overflow.".to_string())?;

        if last_emit.elapsed() >= PROGRESS_EMIT_INTERVAL {
            let pct = total_bytes
                .filter(|&t| t > 0)
                .map(|t| ((downloaded.saturating_mul(100)) / t).min(100) as u8)
                .unwrap_or(0);
            on_progress(UpdateInstallState {
                state: "downloading".to_string(),
                target_version: Some(target_version.to_string()),
                progress_pct: pct,
                downloaded_bytes: downloaded,
                total_bytes,
                staged_path: None,
                message: format!("Downloading Vela {target_version}..."),
                error_message: None,
            });
            last_emit = Instant::now();
        }
    }

    part_file
        .flush()
        .map_err(|e| format!("Failed flushing update file: {e}"))?;
    drop(part_file);

    if downloaded == 0 {
        return Err("Downloaded update file is empty.".to_string());
    }
    if let Some(expected_len) = content_len
        && downloaded != expected_len
    {
        return Err(format!(
            "Incomplete download: expected {expected_len} bytes, received {downloaded} bytes."
        ));
    }
    if let Some(expected_size) = release.asset_size.filter(|&n| n > 0)
        && downloaded != expected_size
    {
        return Err(format!(
            "Download size mismatch: release lists {expected_size} bytes, received {downloaded} bytes."
        ));
    }

    if cancel_flag.load(AtomicOrdering::Relaxed) {
        return Err("Update download canceled.".to_string());
    }

    on_progress(UpdateInstallState {
        state: "verifying".to_string(),
        target_version: Some(target_version.to_string()),
        progress_pct: 100,
        downloaded_bytes: downloaded,
        total_bytes: Some(downloaded),
        staged_path: None,
        message: format!("Verifying SHA-256 checksum for Vela {target_version}..."),
        error_message: None,
    });

    verify_file_sha256(&part_path, &expected_sha)?;

    if cancel_flag.load(AtomicOrdering::Relaxed) {
        return Err("Update download canceled.".to_string());
    }

    fs::rename(&part_path, &final_path)
        .map_err(|e| format!("Failed finalizing verified update file: {e}"))?;
    guard.commit();

    Ok(final_path)
}

#[cfg(test)]
fn download_and_verify_update_inner<F>(
    data_dir: &Path,
    release: &UpdateCheckResult,
    cancel_flag: &AtomicBool,
    on_progress: F,
    allow_loopback: bool,
) -> Result<PathBuf, String>
where
    F: FnMut(UpdateInstallState),
{
    let origin = if allow_loopback {
        release
            .asset_url
            .as_deref()
            .and_then(|raw| parse_loopback_test_api_url(raw).ok())
            .and_then(|u| AllowedOrigin::from_url(&u))
    } else {
        None
    };
    download_and_verify_update_with_origin(
        data_dir,
        release,
        cancel_flag,
        on_progress,
        origin.as_ref(),
    )
}

/// Downloads the platform release asset and `SHA256SUMS.txt` into `<data_dir>/updates/<version>/`,
/// verifies size and streaming SHA-256 before committing, and deletes `.part` on any error/cancel.
pub fn download_and_verify_update<F>(
    data_dir: &Path,
    release: &UpdateCheckResult,
    cancel_flag: &AtomicBool,
    on_progress: F,
) -> Result<PathBuf, String>
where
    F: FnMut(UpdateInstallState),
{
    let origin = configured_loopback_origin();
    download_and_verify_update_with_origin(
        data_dir,
        release,
        cancel_flag,
        on_progress,
        origin.as_ref(),
    )
}

/// Resolves `.../Vela.app/Contents/MacOS/vela-browser` to `.../Vela.app`.
pub fn current_app_bundle_path(exe_path: &Path) -> Option<PathBuf> {
    let macos_dir = exe_path.parent()?;
    if macos_dir.file_name()?.to_str()? != "MacOS" {
        return None;
    }
    let contents_dir = macos_dir.parent()?;
    if contents_dir.file_name()?.to_str()? != "Contents" {
        return None;
    }
    let app_dir = contents_dir.parent()?;
    let app_name = app_dir.file_name()?.to_str()?;
    if app_name.len() > 4 && app_name.to_ascii_lowercase().ends_with(".app") {
        Some(app_dir.to_path_buf())
    } else {
        None
    }
}

fn collect_relaunch_flags(args: &[String]) -> (Option<String>, bool) {
    let mut data_dir: Option<String> = None;
    let mut no_single_instance = false;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--data-dir" => {
                if let Some(val) = args.get(i + 1)
                    && !val.trim().is_empty()
                {
                    data_dir = Some(val.clone());
                    i += 1;
                }
            }
            other if other.starts_with("--data-dir=") => {
                let val = &other["--data-dir=".len()..];
                if !val.trim().is_empty() {
                    data_dir = Some(val.to_string());
                }
            }
            "--no-single-instance" | "--new-instance" => {
                no_single_instance = true;
            }
            _ => {}
        }
        i += 1;
    }
    (data_dir, no_single_instance)
}

fn is_dir_writable(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let probe = dir.join(format!(".vela-write-probe-{}", uuid::Uuid::new_v4().simple()));
    match File::create(&probe) {
        Ok(f) => {
            drop(f);
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

#[cfg(any(target_os = "windows", test))]
fn find_file_named(root: &Path, target_name: &str, depth: usize) -> Option<PathBuf> {
    let entries = fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file()
            && entry
                .file_name()
                .to_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(target_name))
        {
            return Some(path);
        }
    }
    if depth == 0 {
        return None;
    }
    let entries = fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir()
            && let Some(found) = find_file_named(&path, target_name, depth - 1)
        {
            return Some(found);
        }
    }
    None
}

#[cfg(any(target_os = "windows", test))]
fn extract_and_verify_windows_zip(zip_path: &Path, stage_dir: &Path) -> Result<PathBuf, String> {
    let zip_bytes =
        fs::read(zip_path).map_err(|e| format!("Failed reading update archive: {e}"))?;
    crate::extensions::validate_zip_entry_paths(&zip_bytes)?;

    let extracted_dir = stage_dir.join("extracted");
    if extracted_dir.exists() {
        let _ = fs::remove_dir_all(&extracted_dir);
    }
    fs::create_dir_all(&extracted_dir)
        .map_err(|e| format!("Failed creating extraction directory: {e}"))?;

    let status = std::process::Command::new("tar")
        .arg("-xf")
        .arg(zip_path)
        .arg("-C")
        .arg(&extracted_dir)
        .status()
        .map_err(|e| format!("Failed running tar to extract update ZIP: {e}"))?;
    if !status.success() {
        return Err(format!("Failed extracting update ZIP (exit {status})."));
    }

    let exe_path = find_file_named(&extracted_dir, "vela-browser.exe", 2)
        .ok_or_else(|| "Update archive does not contain vela-browser.exe.".to_string())?;
    let mut f =
        File::open(&exe_path).map_err(|e| format!("Failed opening extracted executable: {e}"))?;
    let meta = f
        .metadata()
        .map_err(|e| format!("Failed reading extracted executable metadata: {e}"))?;
    if meta.len() < 2 {
        return Err("Extracted vela-browser.exe is empty or truncated.".to_string());
    }
    let mut magic = [0u8; 2];
    f.read_exact(&mut magic)
        .map_err(|e| format!("Failed reading extracted executable header: {e}"))?;
    if &magic != b"MZ" {
        return Err("Extracted vela-browser.exe is missing a valid PE (MZ) header.".to_string());
    }
    Ok(exe_path)
}

#[cfg(target_os = "linux")]
fn validate_tar_gz_entries(tar_gz_path: &Path) -> Result<(), String> {
    let list_out = std::process::Command::new("tar")
        .arg("-tzf")
        .arg(tar_gz_path)
        .output()
        .map_err(|e| format!("Failed inspecting update tar.gz: {e}"))?;
    if !list_out.status.success() {
        return Err("Failed listing entries in update tar.gz.".to_string());
    }
    let listing = String::from_utf8_lossy(&list_out.stdout);
    let mut saw_entry = false;
    for raw_line in listing.lines() {
        let entry = raw_line.trim_end_matches('\r');
        if entry.is_empty() {
            continue;
        }
        saw_entry = true;
        if entry.starts_with('/') || entry.starts_with('\\') || entry.contains('\0') {
            return Err(format!("Refused tar entry with unsafe path: {entry}"));
        }
        for seg in entry.split('/') {
            if seg == ".." {
                return Err(format!("Refused tar entry with path traversal: {entry}"));
            }
        }
    }
    if !saw_entry {
        return Err("Update tar.gz archive is empty.".to_string());
    }

    let verbose_out = std::process::Command::new("tar")
        .arg("-tvzf")
        .arg(tar_gz_path)
        .output()
        .map_err(|e| format!("Failed inspecting update tar.gz entry types: {e}"))?;
    if !verbose_out.status.success() {
        return Err("Failed reading entry types in update tar.gz.".to_string());
    }
    for line in String::from_utf8_lossy(&verbose_out.stdout).lines() {
        let Some(first) = line.chars().next() else {
            continue;
        };
        if !matches!(first, '-' | 'd') {
            return Err(format!(
                "Refused unexpected tar entry type '{first}' in update archive."
            ));
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
struct DmgMountGuard {
    mount_point: PathBuf,
    detached: bool,
}

#[cfg(target_os = "macos")]
impl DmgMountGuard {
    fn detach_now(&mut self) {
        if !self.detached {
            let _ = std::process::Command::new("hdiutil")
                .arg("detach")
                .arg(&self.mount_point)
                .arg("-force")
                .status();
            self.detached = true;
        }
    }
}

#[cfg(target_os = "macos")]
impl Drop for DmgMountGuard {
    fn drop(&mut self) {
        self.detach_now();
    }
}

/// Stages the verified release artifact, validates its contents, and either spawns a detached
/// helper to swap and relaunch the app (passing all values strictly via environment variables)
/// or opens a safe manual fallback when the install location is not writable.
pub fn stage_and_launch_update(
    data_dir: &Path,
    staged_asset: &Path,
    target_version: &str,
) -> Result<UpdateLaunchOutcome, String> {
    if !staged_asset.is_file() {
        return Err("Staged update file does not exist.".to_string());
    }
    let stage_dir = data_dir
        .join("updates")
        .join(sanitize_version_dir_name(target_version));
    fs::create_dir_all(&stage_dir)
        .map_err(|e| format!("Failed creating update stage directory: {e}"))?;

    let args: Vec<String> = std::env::args().collect();
    let (data_dir_arg, no_single_instance) = collect_relaunch_flags(&args);
    let current_exe = std::env::current_exe()
        .map_err(|e| format!("Failed locating current Vela executable: {e}"))?;

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let extracted_exe = extract_and_verify_windows_zip(staged_asset, &stage_dir)?;
        let parent_dir = current_exe
            .parent()
            .ok_or_else(|| "Current executable has no parent directory.".to_string())?;

        if is_dir_writable(parent_dir) {
            const PS_SCRIPT: &str = concat!(
                "$ErrorActionPreference = 'Stop'; ",
                "$procId = [int]$env:VELA_UPD_PID; ",
                "$src = $env:VELA_UPD_SRC; ",
                "$dst = $env:VELA_UPD_DST; ",
                "$stage = $env:VELA_UPD_STAGE; ",
                "$old = \"$dst.old\"; ",
                "for ($i = 0; $i -lt 60; $i++) { ",
                "  if (-not (Get-Process -Id $procId -ErrorAction SilentlyContinue)) { break }; ",
                "  Start-Sleep -Milliseconds 500 ",
                "}; ",
                "Start-Sleep -Milliseconds 300; ",
                "if (Test-Path -LiteralPath $old) { Remove-Item -LiteralPath $old -Force -ErrorAction SilentlyContinue }; ",
                "$swapped = $false; ",
                "for ($attempt = 0; $attempt -lt 6; $attempt++) { ",
                "  try { ",
                "    if (Test-Path -LiteralPath $dst) { Move-Item -LiteralPath $dst -Destination $old -Force }; ",
                "    Move-Item -LiteralPath $src -Destination $dst -Force; ",
                "    $swapped = $true; break ",
                "  } catch { ",
                "    if (-not (Test-Path -LiteralPath $dst) -and (Test-Path -LiteralPath $old)) { ",
                "      Move-Item -LiteralPath $old -Destination $dst -Force -ErrorAction SilentlyContinue ",
                "    }; ",
                "    Start-Sleep -Milliseconds 500 ",
                "  } ",
                "}; ",
                "if (-not $swapped) { exit 1 }; ",
                "$launchArgs = @(); ",
                "if ($env:VELA_UPD_DATA_DIR) { $launchArgs += '--data-dir'; $launchArgs += $env:VELA_UPD_DATA_DIR }; ",
                "if ($env:VELA_UPD_NO_SINGLE_INSTANCE -eq '1') { $launchArgs += '--no-single-instance' }; ",
                "if ($launchArgs.Count -gt 0) { Start-Process -FilePath $dst -ArgumentList $launchArgs } else { Start-Process -FilePath $dst }; ",
                "if (Test-Path -LiteralPath $old) { Remove-Item -LiteralPath $old -Force -ErrorAction SilentlyContinue }; ",
                "if ($stage -and (Test-Path -LiteralPath $stage)) { Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue }"
            );

            let mut cmd = std::process::Command::new("powershell.exe");
            cmd.args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                PS_SCRIPT,
            ])
            .env("VELA_UPD_PID", std::process::id().to_string())
            .env("VELA_UPD_SRC", &extracted_exe)
            .env("VELA_UPD_DST", &current_exe)
            .env("VELA_UPD_STAGE", &stage_dir)
            .env("VELA_UPD_DATA_DIR", data_dir_arg.as_deref().unwrap_or(""))
            .env(
                "VELA_UPD_NO_SINGLE_INSTANCE",
                if no_single_instance { "1" } else { "0" },
            )
            .creation_flags(CREATE_NO_WINDOW);

            cmd.spawn()
                .map_err(|e| format!("Failed launching update installer helper: {e}"))?;

            Ok(UpdateLaunchOutcome::Restarting {
                message: format!("Installing Vela {target_version} and restarting..."),
            })
        } else {
            let select_arg = format!("/select,{}", extracted_exe.display());
            let _ = std::process::Command::new("explorer.exe")
                .arg(select_arg)
                .spawn();
            Ok(UpdateLaunchOutcome::ManualFallback {
                path: extracted_exe,
                message: format!(
                    "Verified Vela {target_version} was extracted to a writable folder because the current install location is protected. Replace vela-browser.exe manually."
                ),
            })
        }
    }

    #[cfg(target_os = "macos")]
    {
        let mnt_dir = stage_dir.join("mnt");
        if mnt_dir.exists() {
            let _ = std::process::Command::new("hdiutil")
                .arg("detach")
                .arg(&mnt_dir)
                .arg("-force")
                .status();
            let _ = fs::remove_dir_all(&mnt_dir);
        }
        fs::create_dir_all(&mnt_dir)
            .map_err(|e| format!("Failed creating DMG mount point: {e}"))?;

        let attach_status = std::process::Command::new("hdiutil")
            .args(["attach", "-nobrowse", "-readonly", "-mountpoint"])
            .arg(&mnt_dir)
            .arg(staged_asset)
            .status()
            .map_err(|e| format!("Failed mounting update DMG: {e}"))?;
        if !attach_status.success() {
            return Err("Failed mounting verified update DMG.".to_string());
        }
        let mut mount_guard = DmgMountGuard {
            mount_point: mnt_dir.clone(),
            detached: false,
        };

        let mounted_app = mnt_dir.join("Vela.app");
        let mounted_bin = mounted_app.join("Contents").join("MacOS").join("vela-browser");
        if !mounted_bin.is_file() {
            return Err("Mounted DMG does not contain Vela.app/Contents/MacOS/vela-browser.".to_string());
        }

        let codesign_status = std::process::Command::new("codesign")
            .args(["--verify", "--deep", "--strict"])
            .arg(&mounted_app)
            .status()
            .map_err(|e| format!("Failed running codesign verification: {e}"))?;
        if !codesign_status.success() {
            return Err("Update Vela.app failed macOS codesign verification.".to_string());
        }

        let staged_app = stage_dir.join("Vela.app");
        if staged_app.exists() {
            let _ = fs::remove_dir_all(&staged_app);
        }
        let ditto_status = std::process::Command::new("ditto")
            .arg(&mounted_app)
            .arg(&staged_app)
            .status()
            .map_err(|e| format!("Failed copying Vela.app from DMG: {e}"))?;
        if !ditto_status.success() {
            return Err("Failed copying verified Vela.app out of DMG.".to_string());
        }
        mount_guard.detach_now();

        let bundle_opt = current_app_bundle_path(&current_exe);
        let can_auto_swap = bundle_opt
            .as_ref()
            .and_then(|b| b.parent().map(|p| is_dir_writable(p) && is_dir_writable(b)))
            .unwrap_or(false);

        if can_auto_swap && let Some(dst_app) = bundle_opt {
            const SH_SCRIPT: &str = concat!(
                "i=0; while [ $i -lt 60 ]; do kill -0 \"$VELA_UPD_PID\" 2>/dev/null || break; sleep 0.5; i=$((i+1)); done; ",
                "sleep 0.3; ",
                "prev=\"$VELA_UPD_DST.prev\"; ",
                "rm -rf \"$prev\"; ",
                "if [ -e \"$VELA_UPD_DST\" ]; then mv \"$VELA_UPD_DST\" \"$prev\" || exit 1; fi; ",
                "if ! mv \"$VELA_UPD_SRC\" \"$VELA_UPD_DST\"; then ",
                "  if [ ! -e \"$VELA_UPD_DST\" ] && [ -e \"$prev\" ]; then mv \"$prev\" \"$VELA_UPD_DST\"; fi; ",
                "  exit 1; ",
                "fi; ",
                "rm -rf \"$prev\"; ",
                "if [ -n \"$VELA_UPD_DATA_DIR\" ] && [ \"$VELA_UPD_NO_SINGLE_INSTANCE\" = \"1\" ]; then ",
                "  open -n \"$VELA_UPD_DST\" --args --data-dir \"$VELA_UPD_DATA_DIR\" --no-single-instance; ",
                "elif [ -n \"$VELA_UPD_DATA_DIR\" ]; then ",
                "  open -n \"$VELA_UPD_DST\" --args --data-dir \"$VELA_UPD_DATA_DIR\"; ",
                "elif [ \"$VELA_UPD_NO_SINGLE_INSTANCE\" = \"1\" ]; then ",
                "  open -n \"$VELA_UPD_DST\" --args --no-single-instance; ",
                "else ",
                "  open -n \"$VELA_UPD_DST\"; ",
                "fi; ",
                "rm -rf \"$VELA_UPD_STAGE\""
            );

            let mut cmd = std::process::Command::new("/bin/sh");
            cmd.args(["-c", SH_SCRIPT])
                .env("VELA_UPD_PID", std::process::id().to_string())
                .env("VELA_UPD_SRC", &staged_app)
                .env("VELA_UPD_DST", &dst_app)
                .env("VELA_UPD_STAGE", &stage_dir)
                .env("VELA_UPD_DATA_DIR", data_dir_arg.as_deref().unwrap_or(""))
                .env(
                    "VELA_UPD_NO_SINGLE_INSTANCE",
                    if no_single_instance { "1" } else { "0" },
                );
            cmd.spawn()
                .map_err(|e| format!("Failed launching macOS update helper: {e}"))?;

            Ok(UpdateLaunchOutcome::Restarting {
                message: format!("Installing Vela {target_version} and restarting..."),
            })
        } else {
            let _ = std::process::Command::new("open").arg(staged_asset).spawn();
            Ok(UpdateLaunchOutcome::ManualFallback {
                path: staged_asset.to_path_buf(),
                message: format!(
                    "Verified Vela {target_version} DMG opened. Drag Vela.app into Applications to finish updating."
                ),
            })
        }
    }

    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;

        validate_tar_gz_entries(staged_asset)?;
        let extracted_dir = stage_dir.join("extracted");
        if extracted_dir.exists() {
            let _ = fs::remove_dir_all(&extracted_dir);
        }
        fs::create_dir_all(&extracted_dir)
            .map_err(|e| format!("Failed creating extraction directory: {e}"))?;

        let status = std::process::Command::new("tar")
            .arg("-xzf")
            .arg(staged_asset)
            .arg("-C")
            .arg(&extracted_dir)
            .status()
            .map_err(|e| format!("Failed extracting update tar.gz: {e}"))?;
        if !status.success() {
            return Err(format!("Failed extracting update tar.gz (exit {status})."));
        }

        let extracted_bin = find_file_named_linux(&extracted_dir, "vela-browser", 2)
            .ok_or_else(|| "Update archive does not contain vela-browser.".to_string())?;
        let mut f = File::open(&extracted_bin)
            .map_err(|e| format!("Failed opening extracted binary: {e}"))?;
        let mut magic = [0u8; 4];
        f.read_exact(&mut magic)
            .map_err(|e| format!("Failed reading extracted binary header: {e}"))?;
        if &magic != b"\x7fELF" {
            return Err("Extracted vela-browser is missing a valid ELF header.".to_string());
        }
        let mut perms = fs::metadata(&extracted_bin)
            .map_err(|e| format!("Failed reading binary permissions: {e}"))?
            .permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&extracted_bin, perms)
            .map_err(|e| format!("Failed setting executable permission: {e}"))?;

        let parent_dir = current_exe
            .parent()
            .ok_or_else(|| "Current executable has no parent directory.".to_string())?;
        if is_dir_writable(parent_dir) {
            const SH_SCRIPT: &str = concat!(
                "i=0; while [ $i -lt 60 ]; do kill -0 \"$VELA_UPD_PID\" 2>/dev/null || break; sleep 0.5; i=$((i+1)); done; ",
                "sleep 0.3; ",
                "old=\"$VELA_UPD_DST.old\"; ",
                "rm -f \"$old\"; ",
                "if [ -e \"$VELA_UPD_DST\" ]; then mv \"$VELA_UPD_DST\" \"$old\" || exit 1; fi; ",
                "if ! mv \"$VELA_UPD_SRC\" \"$VELA_UPD_DST\"; then ",
                "  if [ ! -e \"$VELA_UPD_DST\" ] && [ -e \"$old\" ]; then mv \"$old\" \"$VELA_UPD_DST\"; fi; ",
                "  exit 1; ",
                "fi; ",
                "chmod 755 \"$VELA_UPD_DST\"; ",
                "rm -f \"$old\"; ",
                "rm -rf \"$VELA_UPD_STAGE\"; ",
                "if [ -n \"$VELA_UPD_DATA_DIR\" ] && [ \"$VELA_UPD_NO_SINGLE_INSTANCE\" = \"1\" ]; then ",
                "  exec \"$VELA_UPD_DST\" --data-dir \"$VELA_UPD_DATA_DIR\" --no-single-instance; ",
                "elif [ -n \"$VELA_UPD_DATA_DIR\" ]; then ",
                "  exec \"$VELA_UPD_DST\" --data-dir \"$VELA_UPD_DATA_DIR\"; ",
                "elif [ \"$VELA_UPD_NO_SINGLE_INSTANCE\" = \"1\" ]; then ",
                "  exec \"$VELA_UPD_DST\" --no-single-instance; ",
                "else ",
                "  exec \"$VELA_UPD_DST\"; ",
                "fi"
            );

            let mut cmd = std::process::Command::new("/bin/sh");
            cmd.args(["-c", SH_SCRIPT])
                .env("VELA_UPD_PID", std::process::id().to_string())
                .env("VELA_UPD_SRC", &extracted_bin)
                .env("VELA_UPD_DST", &current_exe)
                .env("VELA_UPD_STAGE", &stage_dir)
                .env("VELA_UPD_DATA_DIR", data_dir_arg.as_deref().unwrap_or(""))
                .env(
                    "VELA_UPD_NO_SINGLE_INSTANCE",
                    if no_single_instance { "1" } else { "0" },
                );
            cmd.spawn()
                .map_err(|e| format!("Failed launching Linux update helper: {e}"))?;

            Ok(UpdateLaunchOutcome::Restarting {
                message: format!("Installing Vela {target_version} and restarting..."),
            })
        } else {
            Ok(UpdateLaunchOutcome::ManualFallback {
                path: extracted_bin,
                message: format!(
                    "Verified Vela {target_version} was extracted to a writable folder because the current install location is protected. Replace vela-browser manually."
                ),
            })
        }
    }
}

#[cfg(target_os = "linux")]
fn find_file_named_linux(root: &Path, target_name: &str, depth: usize) -> Option<PathBuf> {
    let entries = fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file()
            && entry
                .file_name()
                .to_str()
                .is_some_and(|n| n == target_name)
        {
            return Some(path);
        }
    }
    if depth == 0 {
        return None;
    }
    let entries = fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir()
            && let Some(found) = find_file_named_linux(&path, target_name, depth - 1)
        {
            return Some(found);
        }
    }
    None
}

/// Ensures an address string resolves strictly to a loopback IP (used in tests and validation).
#[allow(dead_code)]
fn is_loopback_ip_str(host: &str) -> bool {
    let stripped = host.trim_start_matches('[').trim_end_matches(']');
    stripped
        .parse::<IpAddr>()
        .is_ok_and(|ip| match ip {
            IpAddr::V4(v4) => v4 == std::net::Ipv4Addr::LOCALHOST,
            IpAddr::V6(v6) => v6 == std::net::Ipv6Addr::LOCALHOST,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::thread;

    struct TestTempDir(PathBuf);
    impl TestTempDir {
        fn new(tag: &str) -> Self {
            let p = std::env::temp_dir().join(format!(
                "vela-upd-unit-{tag}-{}",
                uuid::Uuid::new_v4().simple()
            ));
            fs::create_dir_all(&p).unwrap();
            Self(p)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for TestTempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn sha256_hex(bytes: &[u8]) -> String {
        let digest = Sha256::digest(bytes);
        let mut s = String::with_capacity(64);
        for b in digest {
            s.push_str(&format!("{b:02x}"));
        }
        s
    }

    fn spawn_loopback_server(
        routes: Vec<(String, &'static str, Vec<u8>, bool)>,
    ) -> (u16, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let expected_reqs = routes.len();
        let handle = thread::spawn(move || {
            for _ in 0..expected_reqs {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut req_line = String::new();
                if reader.read_line(&mut req_line).is_err() {
                    continue;
                }
                loop {
                    let mut h = String::new();
                    if reader.read_line(&mut h).is_err() || h == "\r\n" || h == "\n" || h.is_empty()
                    {
                        break;
                    }
                }
                let path = req_line.split_whitespace().nth(1).unwrap_or("/");
                if let Some((_, status, body, slow_chunks)) =
                    routes.iter().find(|(p, _, _, _)| p == path)
                {
                    let hdr = format!(
                        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(hdr.as_bytes());
                    if *slow_chunks {
                        for chunk in body.chunks(8 * 1024) {
                            if stream.write_all(chunk).is_err() {
                                break;
                            }
                            let _ = stream.flush();
                            thread::sleep(Duration::from_millis(15));
                        }
                    } else {
                        let _ = stream.write_all(body);
                    }
                    let _ = stream.flush();
                } else {
                    let _ = stream.write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                }
            }
        });
        (port, handle)
    }

    #[test]
    fn validate_urls_and_loopback_origin_rules() {
        assert!(validate_release_download_url("https://github.com/eugmars825/vela-browser/releases/download/v0.2.0/vela.zip").is_ok());
        assert!(validate_release_download_url("https://api.github.com/repos/eugmars825/vela-browser/releases/latest").is_ok());
        assert!(validate_release_download_url("https://objects.githubusercontent.com/abc").is_ok());
        assert!(validate_release_download_url("https://release-assets.githubusercontent.com/abc").is_ok());
        assert!(validate_release_download_url("https://github-releases.githubusercontent.com/abc").is_ok());

        assert!(validate_release_download_url("http://github.com/eugmars825/vela-browser").is_err());
        assert!(validate_release_download_url("https://evil.com/vela.zip").is_err());
        assert!(validate_release_download_url("https://github.com.evil.com/vela.zip").is_err());
        assert!(validate_release_download_url("https://user:pass@github.com/vela.zip").is_err());
        assert!(validate_release_download_url("https://github.com:8443/vela.zip").is_err());

        // Loopback test endpoint validation
        assert!(parse_loopback_test_api_url("http://127.0.0.1:41234/latest").is_ok());
        assert!(parse_loopback_test_api_url("http://[::1]:41234/latest").is_ok());
        assert!(parse_loopback_test_api_url("http://localhost:41234/latest").is_err());
        assert!(parse_loopback_test_api_url("https://evil.example.com/latest").is_err());
        assert!(parse_loopback_test_api_url("http://127.0.0.2:41234/latest").is_err());
        assert!(parse_loopback_test_api_url("http://0.0.0.0:41234/latest").is_err());

        let origin = AllowedOrigin::from_url(
            &parse_loopback_test_api_url("http://127.0.0.1:41234/latest").unwrap(),
        )
        .unwrap();
        assert!(validate_url_with_origin("http://127.0.0.1:41234/asset.zip", Some(&origin)).is_ok());
        assert!(validate_url_with_origin("http://127.0.0.1:49999/asset.zip", Some(&origin)).is_err());
        assert!(validate_url_with_origin("http://[::1]:41234/asset.zip", Some(&origin)).is_err());
        assert!(validate_url_with_origin("http://evil.com:41234/asset.zip", Some(&origin)).is_err());
    }

    #[test]
    fn parse_sha256sums_and_verify_file() {
        let dir = TestTempDir::new("sha");
        let file = dir.path().join("pkg.zip");
        let data = b"hello verified update payload";
        fs::write(&file, data).unwrap();
        let good_hex = sha256_hex(data);
        let sums = format!(
            "# comment\n{}\n{good_hex}  vela-browser-0.2.0-windows-x64.zip\n{good_hex} *vela-browser-0.2.0-linux-x64.tar.gz\n",
            "0".repeat(64)
        );
        assert_eq!(
            parse_release_sha256sums(&sums, "vela-browser-0.2.0-windows-x64.zip").as_deref(),
            Some(good_hex.as_str())
        );
        assert_eq!(
            parse_release_sha256sums(&sums, "vela-browser-0.2.0-linux-x64.tar.gz").as_deref(),
            Some(good_hex.as_str())
        );
        assert!(parse_release_sha256sums(&sums, "missing.zip").is_none());

        assert!(verify_file_sha256(&file, &good_hex).is_ok());
        assert!(verify_file_sha256(&file, &"a".repeat(64)).is_err());
    }

    #[test]
    fn loopback_download_clean_tampered_cancel_and_missing_sum() {
        let payload = vec![0x42u8; 192 * 1024];
        let good_sha = sha256_hex(&payload);
        let asset_name = "vela-browser-0.2.0-windows-x64.zip";

        // (a) Clean download + progress + SHA-256 pass
        {
            let dir = TestTempDir::new("dl-ok");
            let sums = format!("{good_sha}  {asset_name}\n").into_bytes();
            let (port, srv) = spawn_loopback_server(vec![
                ("/SHA256SUMS.txt".into(), "200 OK", sums, false),
                (format!("/{asset_name}"), "200 OK", payload.clone(), false),
            ]);
            let release = UpdateCheckResult {
                status: "update_available".into(),
                current_version: "0.1.0".into(),
                latest_version: Some("v0.2.0".into()),
                release_url: format!("http://127.0.0.1:{port}/rel"),
                message: "Update".into(),
                asset_name: Some(asset_name.into()),
                asset_url: Some(format!("http://127.0.0.1:{port}/{asset_name}")),
                asset_size: Some(payload.len() as u64),
                checksums_url: Some(format!("http://127.0.0.1:{port}/SHA256SUMS.txt")),
                release_notes: None,
            };
            let cancel = AtomicBool::new(false);
            let mut states = Vec::new();
            let final_path =
                download_and_verify_update_inner(dir.path(), &release, &cancel, |s| states.push(s), true)
                    .unwrap();
            srv.join().unwrap();
            assert_eq!(fs::read(&final_path).unwrap(), payload);
            assert!(states.iter().any(|s| s.state == "downloading"));
            assert!(states.iter().any(|s| s.state == "verifying"));
            assert!(!final_path.with_extension("zip.part").exists());
        }

        // (b) Tampered bytes fail closed and delete .part
        {
            let dir = TestTempDir::new("dl-tamper");
            let mut bad_payload = payload.clone();
            bad_payload[10] ^= 0xFF;
            let sums = format!("{good_sha}  {asset_name}\n").into_bytes();
            let (port, srv) = spawn_loopback_server(vec![
                ("/SHA256SUMS.txt".into(), "200 OK", sums, false),
                (format!("/{asset_name}"), "200 OK", bad_payload, false),
            ]);
            let release = UpdateCheckResult {
                status: "update_available".into(),
                current_version: "0.1.0".into(),
                latest_version: Some("v0.2.0".into()),
                release_url: format!("http://127.0.0.1:{port}/rel"),
                message: "Update".into(),
                asset_name: Some(asset_name.into()),
                asset_url: Some(format!("http://127.0.0.1:{port}/{asset_name}")),
                asset_size: Some(payload.len() as u64),
                checksums_url: Some(format!("http://127.0.0.1:{port}/SHA256SUMS.txt")),
                release_notes: None,
            };
            let cancel = AtomicBool::new(false);
            let err = download_and_verify_update_inner(dir.path(), &release, &cancel, |_| {}, true)
                .unwrap_err();
            srv.join().unwrap();
            assert!(err.contains("SHA-256"), "unexpected error: {err}");
            let stage = dir.path().join("updates").join("v0.2.0");
            assert!(!stage.join(format!("{asset_name}.part")).exists());
            assert!(!stage.join(asset_name).exists());
        }

        // (c) Mid-stream cancel deletes .part
        {
            let dir = TestTempDir::new("dl-cancel");
            let sums = format!("{good_sha}  {asset_name}\n").into_bytes();
            let (port, srv) = spawn_loopback_server(vec![
                ("/SHA256SUMS.txt".into(), "200 OK", sums, false),
                (format!("/{asset_name}"), "200 OK", payload.clone(), true),
            ]);
            let release = UpdateCheckResult {
                status: "update_available".into(),
                current_version: "0.1.0".into(),
                latest_version: Some("v0.2.0".into()),
                release_url: format!("http://127.0.0.1:{port}/rel"),
                message: "Update".into(),
                asset_name: Some(asset_name.into()),
                asset_url: Some(format!("http://127.0.0.1:{port}/{asset_name}")),
                asset_size: Some(payload.len() as u64),
                checksums_url: Some(format!("http://127.0.0.1:{port}/SHA256SUMS.txt")),
                release_notes: None,
            };
            let cancel = Arc::new(AtomicBool::new(false));
            let cancel_worker = Arc::clone(&cancel);
            let dir_path = dir.path().to_path_buf();
            let worker = thread::spawn(move || {
                download_and_verify_update_inner(
                    &dir_path,
                    &release,
                    &cancel_worker,
                    |s| {
                        if s.state == "downloading" && s.downloaded_bytes > 0 {
                            cancel_worker.store(true, AtomicOrdering::Relaxed);
                        }
                    },
                    true,
                )
            });
            thread::sleep(Duration::from_millis(60));
            cancel.store(true, AtomicOrdering::Relaxed);
            let err = worker.join().unwrap().unwrap_err();
            let _ = srv.join();
            assert!(err.to_ascii_lowercase().contains("cancel"), "unexpected error: {err}");
            let stage = dir.path().join("updates").join("v0.2.0");
            assert!(!stage.join(format!("{asset_name}.part")).exists());
            assert!(!stage.join(asset_name).exists());
        }

        // (d) Missing SHA256SUMS.txt entry fails closed
        {
            let dir = TestTempDir::new("dl-missing-sum");
            let sums = format!("{good_sha}  other-file.tar.gz\n").into_bytes();
            let (port, srv) = spawn_loopback_server(vec![(
                "/SHA256SUMS.txt".into(),
                "200 OK",
                sums,
                false,
            )]);
            let release = UpdateCheckResult {
                status: "update_available".into(),
                current_version: "0.1.0".into(),
                latest_version: Some("v0.2.0".into()),
                release_url: format!("http://127.0.0.1:{port}/rel"),
                message: "Update".into(),
                asset_name: Some(asset_name.into()),
                asset_url: Some(format!("http://127.0.0.1:{port}/{asset_name}")),
                asset_size: Some(payload.len() as u64),
                checksums_url: Some(format!("http://127.0.0.1:{port}/SHA256SUMS.txt")),
                release_notes: None,
            };
            let cancel = AtomicBool::new(false);
            let err = download_and_verify_update_inner(dir.path(), &release, &cancel, |_| {}, true)
                .unwrap_err();
            srv.join().unwrap();
            assert!(err.contains("missing an entry"), "unexpected error: {err}");
        }
    }

    #[test]
    fn app_bundle_and_relaunch_flags() {
        assert_eq!(
            current_app_bundle_path(Path::new("/Applications/Vela.app/Contents/MacOS/vela-browser")),
            Some(PathBuf::from("/Applications/Vela.app"))
        );
        assert_eq!(
            current_app_bundle_path(Path::new("/usr/local/bin/vela-browser")),
            None
        );

        let args = vec![
            "vela-browser".to_string(),
            "--data-dir".to_string(),
            "C:\\Users\\Alice\\Vela Data".to_string(),
            "--no-single-instance".to_string(),
        ];
        assert_eq!(
            collect_relaunch_flags(&args),
            (Some("C:\\Users\\Alice\\Vela Data".to_string()), true)
        );
        let args_legacy = vec![
            "vela-browser".to_string(),
            "--data-dir=/tmp/vela".to_string(),
            "--new-instance".to_string(),
        ];
        assert_eq!(
            collect_relaunch_flags(&args_legacy),
            (Some("/tmp/vela".to_string()), true)
        );
    }

    fn build_stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for (name, data) in entries {
            let offset = out.len() as u32;
            let name_bytes = name.as_bytes();
            let size = data.len() as u32;
            // Local file header
            out.extend_from_slice(b"PK\x03\x04");
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // stored
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes()); // crc (unused by validator/bsdtar? wait bsdtar checks crc!)
            out.extend_from_slice(&size.to_le_bytes());
            out.extend_from_slice(&size.to_le_bytes());
            out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name_bytes);
            out.extend_from_slice(data);
            // Central directory header
            central.extend_from_slice(b"PK\x01\x02");
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&size.to_le_bytes());
            central.extend_from_slice(&size.to_le_bytes());
            central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&offset.to_le_bytes());
            central.extend_from_slice(name_bytes);
        }
        let cd_offset = out.len() as u32;
        let cd_size = central.len() as u32;
        out.extend_from_slice(&central);
        out.extend_from_slice(b"PK\x05\x06");
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut crc: u32 = 0xFFFF_FFFF;
        for &b in data {
            crc ^= b as u32;
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            }
        }
        !crc
    }

    fn build_valid_stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for (name, data) in entries {
            let offset = out.len() as u32;
            let name_bytes = name.as_bytes();
            let size = data.len() as u32;
            let crc = crc32(data);
            out.extend_from_slice(b"PK\x03\x04");
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&size.to_le_bytes());
            out.extend_from_slice(&size.to_le_bytes());
            out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name_bytes);
            out.extend_from_slice(data);

            central.extend_from_slice(b"PK\x01\x02");
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&size.to_le_bytes());
            central.extend_from_slice(&size.to_le_bytes());
            central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&offset.to_le_bytes());
            central.extend_from_slice(name_bytes);
        }
        let cd_offset = out.len() as u32;
        let cd_size = central.len() as u32;
        out.extend_from_slice(&central);
        out.extend_from_slice(b"PK\x05\x06");
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    #[test]
    fn windows_zip_extract_pe_check_and_traversal_reject() {
        let dir = TestTempDir::new("winzip");

        // Reject traversal entry
        let evil_zip = dir.path().join("evil.zip");
        fs::write(&evil_zip, build_stored_zip(&[("../evil.exe", b"MZfake")])).unwrap();
        assert!(extract_and_verify_windows_zip(&evil_zip, dir.path()).is_err());

        // Reject non-MZ binary
        let bad_pe_zip = dir.path().join("badpe.zip");
        fs::write(
            &bad_pe_zip,
            build_valid_stored_zip(&[("vela-browser.exe", b"NOTPE123")]),
        )
        .unwrap();
        let err = extract_and_verify_windows_zip(&bad_pe_zip, dir.path()).unwrap_err();
        assert!(err.contains("MZ"), "unexpected error: {err}");

        // Valid stored ZIP with PE magic passes extraction
        let ok_zip = dir.path().join("ok.zip");
        fs::write(
            &ok_zip,
            build_valid_stored_zip(&[("vela-browser-0.2.0/vela-browser.exe", b"MZfake-pe-bytes")]),
        )
        .unwrap();
        let extracted = extract_and_verify_windows_zip(&ok_zip, dir.path()).unwrap();
        assert_eq!(fs::read(&extracted).unwrap(), b"MZfake-pe-bytes");
    }
}

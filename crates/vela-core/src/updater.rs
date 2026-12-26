use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::process::Command;

const RELEASES_PAGE_URL: &str = "https://github.com/eugmars825/vela-browser/releases";
const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/eugmars825/vela-browser/releases/latest";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateCheckResult {
    pub status: String,
    pub current_version: String,
    pub latest_version: Option<String>,
    pub release_url: String,
    pub message: String,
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

pub fn parse_github_release_json(body: &str, current_version: &str) -> UpdateCheckResult {
    let parsed: Result<serde_json::Value, _> = serde_json::from_str(body);
    let Ok(val) = parsed else {
        return UpdateCheckResult {
            status: "offline_or_error".to_string(),
            current_version: current_version.to_string(),
            latest_version: None,
            release_url: RELEASES_PAGE_URL.to_string(),
            message: "Could not check GitHub Releases. Check network access.".to_string(),
        };
    };

    if let Some(tag) = val.get("tag_name").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
        let release_url = val
            .get("html_url")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(RELEASES_PAGE_URL)
            .to_string();
        return match compare_versions(tag, current_version) {
            Ordering::Greater => UpdateCheckResult {
                status: "update_available".to_string(),
                current_version: current_version.to_string(),
                latest_version: Some(tag.to_string()),
                release_url,
                message: format!("Update available: {tag} (current v{current_version})"),
            },
            Ordering::Equal | Ordering::Less => UpdateCheckResult {
                status: "up_to_date".to_string(),
                current_version: current_version.to_string(),
                latest_version: Some(tag.to_string()),
                release_url,
                message: format!("Up to date (v{current_version})"),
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
        };
    }

    UpdateCheckResult {
        status: "offline_or_error".to_string(),
        current_version: current_version.to_string(),
        latest_version: None,
        release_url: RELEASES_PAGE_URL.to_string(),
        message: "Could not check GitHub Releases. Check network access.".to_string(),
    }
}

/// Opt-in release check against GitHub Releases using curl. Zero background telemetry.
pub fn check_latest_release(current_version: &str) -> UpdateCheckResult {
    let ua = format!("User-Agent: VelaBrowser/{current_version}");
    let out = Command::new("curl")
        .args([
            "-sSL",
            "--max-time",
            "10",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            &ua,
            LATEST_RELEASE_API,
        ])
        .output();
    match out {
        Ok(res) if res.status.success() => {
            let body = String::from_utf8_lossy(&res.stdout);
            parse_github_release_json(&body, current_version)
        }
        _ => UpdateCheckResult {
            status: "offline_or_error".to_string(),
            current_version: current_version.to_string(),
            latest_version: None,
            release_url: RELEASES_PAGE_URL.to_string(),
            message: "Could not check GitHub Releases. Check network access.".to_string(),
        },
    }
}

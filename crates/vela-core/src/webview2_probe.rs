use std::path::{Path, PathBuf};

/// Parses a dotted numeric version string such as `"159.0.4402.72"`.
/// Returns `None` if fewer than 2 numeric segments exist or any segment is non-numeric.
pub fn parse_dotted_version(name: &str) -> Option<Vec<u32>> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut parts = Vec::new();
    for seg in trimmed.split('.') {
        if seg.is_empty() || !seg.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        parts.push(seg.parse::<u32>().ok()?);
    }
    if parts.len() < 2 {
        return None;
    }
    Some(parts)
}

/// Returns `true` when `dir` contains both `msedgewebview2.exe` and a valid
/// architecture-specific `EmbeddedBrowserWebView.dll`.
pub fn is_healthy_webview2_dir(dir: &Path) -> bool {
    if !dir.join("msedgewebview2.exe").is_file() {
        return false;
    }
    const DLL_REL_PATHS: &[&str] = &[
        "EBWebView/x64/EmbeddedBrowserWebView.dll",
        "EBWebView/arm64/EmbeddedBrowserWebView.dll",
        "EBWebView/x86/EmbeddedBrowserWebView.dll",
    ];
    DLL_REL_PATHS.iter().any(|rel| dir.join(rel).is_file())
}

/// Selects a healthy WebView2 version subfolder inside `app_dir`.
///
/// If `preferred_version` points to a healthy subfolder, that folder is returned.
/// Otherwise scans sibling dotted-version directories, keeps only healthy ones,
/// and returns the highest version folder found (or `None` if none are healthy).
pub fn select_healthy_webview2_folder(
    app_dir: &Path,
    preferred_version: Option<&str>,
) -> Option<PathBuf> {
    if let Some(pref) = preferred_version.map(str::trim).filter(|s| !s.is_empty()) {
        let candidate = app_dir.join(pref);
        if is_healthy_webview2_dir(&candidate) {
            return Some(candidate);
        }
    }
    let Ok(entries) = std::fs::read_dir(app_dir) else {
        return None;
    };
    let mut candidates: Vec<(Vec<u32>, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some(ver) = parse_dotted_version(name) else {
            continue;
        };
        if is_healthy_webview2_dir(&path) {
            candidates.push((ver, path));
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    candidates.into_iter().next().map(|(_, p)| p)
}

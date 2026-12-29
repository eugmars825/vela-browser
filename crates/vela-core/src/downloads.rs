//! Staged download file handling shared by every platform.
//!
//! Every engine download is written to `<final>.download` first. The final path
//! only appears on disk after a successful, verified, non-empty rename, so no
//! reader (polling, RAM governor, the user in Finder or Explorer) can ever see
//! a truncated file under the real name.

use crate::models::DownloadEntry;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Suffix appended to every in-flight download.
pub const STAGING_SUFFIX: &str = ".download";

/// Maximum number of `name (n).ext` candidates tried before a timestamp fallback.
pub const MAX_COLLISION_INDEX: u32 = 99;

/// Result of a verified, finalized download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinalizedDownload {
    pub path: PathBuf,
    pub size_bytes: u64,
}

/// `<final_dest>.download`
pub fn staging_path_for(final_dest: &Path) -> PathBuf {
    let mut s = final_dest.as_os_str().to_os_string();
    s.push(STAGING_SUFFIX);
    PathBuf::from(s)
}

/// True when the file name ends with the staging suffix and has a real name before it.
pub fn is_staging_path(p: &Path) -> bool {
    p.file_name()
        .map(|n| n.to_string_lossy())
        .and_then(|n| n.strip_suffix(STAGING_SUFFIX).map(|b| !b.is_empty()))
        .unwrap_or(false)
}

/// Strips the staging suffix from the file name. `None` when `p` is not a staging path.
pub fn final_path_from_staging(p: &Path) -> Option<PathBuf> {
    let name = p.file_name()?.to_string_lossy().to_string();
    let base = name.strip_suffix(STAGING_SUFFIX)?;
    if base.is_empty() {
        return None;
    }
    Some(p.with_file_name(base))
}

fn path_occupied(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

/// A destination is taken when either the final file or its staging file exists.
fn destination_taken(p: &Path) -> bool {
    path_occupied(p) || path_occupied(&staging_path_for(p))
}

fn split_name(fname: &str) -> (String, String) {
    let p = Path::new(fname);
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "download".to_string());
    let ext = p
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    (stem, ext)
}

fn unique_suffix() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default()
}

fn collision_candidate(dir: &Path, fname: &str, taken: impl Fn(&Path) -> bool) -> PathBuf {
    let (stem, ext) = split_name(fname);
    for n in 1..=MAX_COLLISION_INDEX {
        let cand = dir.join(format!("{stem} ({n}){ext}"));
        if !taken(&cand) {
            return cand;
        }
    }
    dir.join(format!("{stem} ({}){ext}", unique_suffix()))
}

/// Returns `dir/fname`, or `dir/stem (n).ext` for the first `n` in `1..=99`
/// where neither the candidate nor its `.download` staging file exists.
pub fn next_available_download_path(dir: &Path, fname: &str) -> PathBuf {
    let fname = if fname.trim().is_empty() { "download" } else { fname };
    let first = dir.join(fname);
    if !destination_taken(&first) {
        return first;
    }
    collision_candidate(dir, fname, destination_taken)
}

/// Removes a partial download. Only files carrying the staging suffix are ever
/// deleted, so a user file can never be removed by mistake. Returns true when a
/// file was removed.
pub fn discard_partial_download(p: &Path) -> bool {
    if !is_staging_path(p) {
        return false;
    }
    match fs::symlink_metadata(p) {
        Ok(m) if m.is_file() => fs::remove_file(p).is_ok(),
        _ => false,
    }
}

fn move_file(src: &Path, dst: &Path) -> std::io::Result<()> {
    match fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(_) => {
            // Cross-device or locked rename: fall back to copy + remove.
            if let Err(e) = fs::copy(src, dst) {
                let _ = fs::remove_file(dst);
                return Err(e);
            }
            let _ = fs::remove_file(src);
            Ok(())
        }
    }
}

/// Expected body size from response headers, trusted only for an uncompressed body.
/// A non-identity `Content-Encoding` (gzip, br, ...) makes `Content-Length` describe the
/// encoded bytes, so it is ignored. Returns `Some(n)` only for a parseable `n > 0`.
pub fn parse_expected_content_length(content_length: Option<&str>, content_encoding: Option<&str>) -> Option<u64> {
    if let Some(enc) = content_encoding.map(str::trim)
        && !enc.is_empty()
        && !enc.eq_ignore_ascii_case("identity")
    {
        return None;
    }
    content_length?.trim().parse::<u64>().ok().filter(|&n| n > 0)
}

/// Finalizes a staged download.
///
/// - `success == false`: the partial staging file is deleted.
/// - `success == true`: the staging file must be a regular, non-empty file and, when
///   `expected_bytes` is known (uncompressed `Content-Length`), exactly that size. It is
///   renamed to its final name (or `name (n).ext` when that name is taken), and the result
///   is verified on disk. A missing, empty, short or unmovable file is deleted and reported
///   as an error.
///
/// A non-staging `src` is only verified, never renamed or deleted.
pub fn finalize_staged_download(
    src: &Path,
    success: bool,
    expected_bytes: Option<u64>,
) -> Result<FinalizedDownload, String> {
    if !success {
        discard_partial_download(src);
        return Err("download did not complete".to_string());
    }
    let meta = match fs::metadata(src) {
        Ok(m) => m,
        Err(e) => return Err(format!("downloaded file missing: {e}")),
    };
    if !meta.is_file() || meta.len() == 0 {
        discard_partial_download(src);
        return Err("downloaded file is empty".to_string());
    }
    if let Some(expected) = expected_bytes
        && meta.len() != expected
    {
        discard_partial_download(src);
        return Err(format!("incomplete download: got {} of {} bytes", meta.len(), expected));
    }
    let Some(target) = final_path_from_staging(src) else {
        return Ok(FinalizedDownload { path: src.to_path_buf(), size_bytes: meta.len() });
    };
    let dst = if path_occupied(&target) {
        let dir = target.parent().map(Path::to_path_buf).unwrap_or_default();
        let fname = target
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "download".to_string());
        collision_candidate(&dir, &fname, destination_taken)
    } else {
        target
    };
    if let Err(e) = move_file(src, &dst) {
        discard_partial_download(src);
        return Err(format!("could not move download into place: {e}"));
    }
    match fs::metadata(&dst) {
        Ok(m) if m.is_file() && m.len() > 0 && expected_bytes.is_none_or(|e| m.len() == e) => {
            Ok(FinalizedDownload { path: dst, size_bytes: m.len() })
        }
        _ => {
            // `dst` did not exist before the move, so it is ours to remove.
            if fs::symlink_metadata(&dst).is_ok_and(|m| m.is_file()) {
                let _ = fs::remove_file(&dst);
            }
            Err("downloaded file failed verification".to_string())
        }
    }
}

/// Tab ids that own an in-flight download. The RAM governor must never
/// suspend or hibernate these tabs, or the engine would abort the transfer.
pub fn active_download_tab_ids(downloads: &[DownloadEntry]) -> HashSet<String> {
    downloads
        .iter()
        .filter(|d| d.status == "downloading")
        .filter_map(|d| d.tab_id.clone())
        .filter(|id| !id.is_empty())
        .collect()
}

/// Caps the history at `max` entries by dropping the oldest finished entries.
/// In-flight downloads are never dropped, so their completion can still be matched.
pub fn trim_download_history(downloads: &mut Vec<DownloadEntry>, max: usize) {
    while downloads.len() > max {
        match downloads.iter().rposition(|d| d.status != "downloading") {
            Some(i) => {
                downloads.remove(i);
            }
            None => break,
        }
    }
}

/// How long a canceled save prompt waits for the engine's matching failure callback.
/// WebView2 never reports one for a canceled start, so stale records must expire.
pub const PENDING_CANCEL_TTL_MS: i64 = 30_000;

/// A download the user canceled in the "Save Download As" prompt before it started.
/// macOS WKDownload still reports it as a failed completion with no path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingDownloadCancel {
    pub url: String,
    pub at_ms: i64,
}

/// Consumes the pending cancel that a failed, path-less completion belongs to.
/// Returns true when the completion is the echo of a canceled prompt and must not touch
/// any download entry or file. Expired records are dropped on every call.
pub fn take_pending_cancel(
    pending: &mut Vec<PendingDownloadCancel>,
    url: &str,
    path: Option<&str>,
    success: bool,
    now_ms: i64,
) -> bool {
    pending.retain(|c| now_ms.saturating_sub(c.at_ms) <= PENDING_CANCEL_TTL_MS);
    if success || path.is_some_and(|p| !p.is_empty()) {
        return false;
    }
    match pending.iter().position(|c| c.url == url) {
        Some(i) => {
            pending.remove(i);
            true
        }
        None => false,
    }
}

/// Finds the in-flight entry a completion belongs to: exact staging path first (concurrent
/// downloads never collide), then URL, then, only when the engine reported no path (macOS)
/// and exactly one download is in flight, that entry (covers redirects such as
/// github.com -> codeload.github.com). Callers must check [`take_pending_cancel`] first.
pub fn match_download_entry(downloads: &[DownloadEntry], url: &str, path: Option<&str>) -> Option<usize> {
    let path = path.filter(|p| !p.is_empty());
    let in_flight: Vec<usize> = downloads
        .iter()
        .enumerate()
        .filter(|(_, d)| d.status == "downloading")
        .map(|(i, _)| i)
        .collect();
    if let Some(p) = path
        && let Some(i) = in_flight
            .iter()
            .copied()
            .find(|&i| downloads[i].path == p || Path::new(&downloads[i].path) == Path::new(p))
    {
        return Some(i);
    }
    if let Some(i) = in_flight.iter().copied().find(|&i| downloads[i].url == url) {
        return Some(i);
    }
    if path.is_none() && in_flight.len() == 1 {
        return Some(in_flight[0]);
    }
    None
}

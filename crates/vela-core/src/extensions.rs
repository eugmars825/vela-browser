use crate::models::{ExtensionEntry, UserScriptExtension};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;
use uuid::Uuid;

pub fn install_chrome_unpacked(src_dir: &Path, data_dir: &Path) -> Result<ExtensionEntry, String> {
    if !src_dir.is_dir() {
        return Err(format!("Extension folder not found: {}", src_dir.display()));
    }
    let manifest_path = src_dir.join("manifest.json");
    if !manifest_path.is_file() {
        return Err("Missing manifest.json in unpacked extension folder.".to_string());
    }
    let text = std::fs::read_to_string(&manifest_path)
        .map_err(|e| format!("Failed reading manifest.json: {e}"))?;
    let val: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| format!("Invalid manifest.json: {e}"))?;
    let raw_name = val.get("name").and_then(|v| v.as_str()).unwrap_or("Chrome Extension");
    let name = if raw_name.starts_with("__MSG_") {
        src_dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Chrome Extension".to_string())
    } else {
        raw_name.to_string()
    };
    let version = val
        .get("version")
        .and_then(|v| v.as_str())
        .unwrap_or("1.0.0")
        .to_string();

    let id = format!("ext-{}", Uuid::new_v4().simple());
    let dst_dir = data_dir.join("extensions").join("chrome").join(&id);
    copy_dir_recursive(src_dir, &dst_dir)
        .map_err(|e| format!("Failed copying extension files: {e}"))?;

    Ok(ExtensionEntry {
        id,
        name,
        version,
        browser_engine: "chrome".to_string(),
        source_browser: "User Installed".to_string(),
        enabled: true,
        store_url: None,
        install_path: Some(dst_dir.to_string_lossy().to_string()),
        kind: "chrome_unpacked".to_string(),
    })
}

/// Strips CRX2 or CRX3 wrapper header to expose the raw ZIP payload.
pub fn parse_crx_to_zip(bytes: &[u8]) -> Result<&[u8], String> {
    if bytes.starts_with(b"PK\x03\x04") {
        return Ok(bytes);
    }
    if bytes.len() < 12 || &bytes[0..4] != b"Cr24" {
        return Err("Invalid CRX/ZIP package header.".to_string());
    }
    let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    let offset = match version {
        3 => {
            let hdr_len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
            12usize.checked_add(hdr_len).ok_or("CRX3 header overflow")?
        }
        2 => {
            if bytes.len() < 16 {
                return Err("Truncated CRX2 header.".to_string());
            }
            let pk_len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
            let sig_len = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
            16usize
                .checked_add(pk_len)
                .and_then(|v| v.checked_add(sig_len))
                .ok_or("CRX2 header overflow")?
        }
        _ => return Err(format!("Unsupported CRX version: {version}")),
    };
    if offset + 4 > bytes.len() {
        return Err("Truncated CRX archive payload.".to_string());
    }
    let zip = &bytes[offset..];
    if !zip.starts_with(b"PK\x03\x04") {
        return Err("CRX payload does not start with a valid ZIP signature.".to_string());
    }
    Ok(zip)
}

pub fn extract_chrome_store_id(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.len() == 32 && trimmed.bytes().all(|b| (b'a'..=b'p').contains(&b)) {
        return Some(trimmed.to_string());
    }
    for seg in trimmed.split(&['/', '?', '&', '=', '#'][..]) {
        if seg.len() == 32 && seg.bytes().all(|b| (b'a'..=b'p').contains(&b)) {
            return Some(seg.to_string());
        }
    }
    None
}

pub fn extract_amo_slug(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(pos) = trimmed.find("/addon/") {
        let rest = &trimmed[pos + 7..];
        let slug = rest.split(&['/', '?', '#'][..]).next().unwrap_or("");
        if !slug.is_empty()
            && slug
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Some(slug.to_string());
        }
        return None;
    }
    if !trimmed.contains('/')
        && !trimmed.contains(':')
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Some(trimmed.to_string());
    }
    None
}

fn read_u16_le(bytes: &[u8], offset: usize) -> Option<u16> {
    let end = offset.checked_add(2)?;
    let slice = bytes.get(offset..end)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    let slice = bytes.get(offset..end)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn validate_entry_path(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("Refused unsafe extension archive containing empty entry path.".to_string());
    }
    if name.contains('\0') {
        return Err("Refused unsafe extension archive containing NUL byte in path.".to_string());
    }
    if name.contains(':') {
        return Err(format!("Refused unsafe extension archive path with colon: {name}"));
    }
    if name.starts_with('/') || name.starts_with('\\') {
        return Err(format!("Refused unsafe extension archive absolute path: {name}"));
    }
    for comp in name.split(&['/', '\\'][..]) {
        if comp == ".." {
            return Err(format!("Refused unsafe extension archive traversal path: {name}"));
        }
    }
    Ok(())
}

fn find_zip_eocd(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < 22 {
        return None;
    }
    let min_pos = bytes.len().saturating_sub(22 + 65535);
    let mut pos = bytes.len() - 22;
    loop {
        if &bytes[pos..pos + 4] == b"PK\x05\x06" {
            let comment_len = read_u16_le(bytes, pos + 20)? as usize;
            if pos.checked_add(22).and_then(|v| v.checked_add(comment_len)) == Some(bytes.len()) {
                return Some(pos);
            }
        }
        if pos == min_pos {
            break;
        }
        pos -= 1;
    }
    None
}

/// Parses ZIP entry filenames and rejects empty archives, malformed bounds, invalid UTF-8,
/// absolute paths, drive/ADS colons, NUL bytes, and parent directory traversal segments.
pub fn validate_zip_entry_paths(zip_bytes: &[u8]) -> Result<Vec<String>, String> {
    let mut entries = Vec::new();
    if let Some(eocd_pos) = find_zip_eocd(zip_bytes) {
        let total_entries = read_u16_le(zip_bytes, eocd_pos + 10)
            .ok_or("Truncated ZIP central directory count.")? as usize;
        let cd_size = read_u32_le(zip_bytes, eocd_pos + 12)
            .ok_or("Truncated ZIP central directory size.")? as usize;
        let cd_offset = read_u32_le(zip_bytes, eocd_pos + 16)
            .ok_or("Truncated ZIP central directory offset.")? as usize;
        if total_entries == 0xFFFF || cd_size == 0xFFFF_FFFF || cd_offset == 0xFFFF_FFFF {
            return Err("Unsupported ZIP64 extension archive.".to_string());
        }
        let cd_end = cd_offset
            .checked_add(cd_size)
            .ok_or("ZIP central directory bounds overflow.")?;
        if cd_end > eocd_pos {
            return Err("Malformed ZIP central directory bounds.".to_string());
        }
        let mut pos = cd_offset;
        for _ in 0..total_entries {
            let hdr_end = pos
                .checked_add(46)
                .ok_or("ZIP central directory header overflow.")?;
            if hdr_end > cd_end || zip_bytes.get(pos..pos + 4) != Some(b"PK\x01\x02") {
                return Err("Malformed ZIP central directory record.".to_string());
            }
            let name_len = read_u16_le(zip_bytes, pos + 28)
                .ok_or("Truncated ZIP entry name length.")? as usize;
            let extra_len = read_u16_le(zip_bytes, pos + 30)
                .ok_or("Truncated ZIP entry extra length.")? as usize;
            let comment_len = read_u16_le(zip_bytes, pos + 32)
                .ok_or("Truncated ZIP entry comment length.")? as usize;
            let name_start = hdr_end;
            let name_end = name_start
                .checked_add(name_len)
                .ok_or("ZIP entry name bounds overflow.")?;
            let next_pos = name_end
                .checked_add(extra_len)
                .and_then(|v| v.checked_add(comment_len))
                .ok_or("ZIP entry record bounds overflow.")?;
            if next_pos > cd_end {
                return Err("ZIP entry exceeds central directory bounds.".to_string());
            }
            let raw_name = zip_bytes
                .get(name_start..name_end)
                .ok_or("ZIP entry name out of bounds.")?;
            let name = std::str::from_utf8(raw_name)
                .map_err(|_| "Refused extension archive with invalid UTF-8 entry name.".to_string())?;
            validate_entry_path(name)?;
            entries.push(name.to_string());
            pos = next_pos;
        }
    } else {
        let mut pos = 0usize;
        while pos < zip_bytes.len() {
            let sig = zip_bytes.get(pos..pos.checked_add(4).unwrap_or(zip_bytes.len()));
            if sig == Some(b"PK\x01\x02") {
                break;
            }
            if sig != Some(b"PK\x03\x04") {
                if entries.is_empty() {
                    return Err("Invalid or corrupt ZIP archive header.".to_string());
                }
                return Err("Corrupt trailing data in ZIP archive without central directory.".to_string());
            }
            let hdr_end = pos
                .checked_add(30)
                .ok_or("ZIP local file header overflow.")?;
            if hdr_end > zip_bytes.len() {
                return Err("Truncated ZIP local file header.".to_string());
            }
            let gp_flags = read_u16_le(zip_bytes, pos + 6)
                .ok_or("Truncated ZIP local file flags.")?;
            let comp_size = read_u32_le(zip_bytes, pos + 18)
                .ok_or("Truncated ZIP local file size.")? as usize;
            let name_len = read_u16_le(zip_bytes, pos + 26)
                .ok_or("Truncated ZIP local file name length.")? as usize;
            let extra_len = read_u16_le(zip_bytes, pos + 28)
                .ok_or("Truncated ZIP local file extra length.")? as usize;
            let name_start = hdr_end;
            let name_end = name_start
                .checked_add(name_len)
                .ok_or("ZIP local file name bounds overflow.")?;
            let data_start = name_end
                .checked_add(extra_len)
                .ok_or("ZIP local file extra bounds overflow.")?;
            if data_start > zip_bytes.len() {
                return Err("ZIP local file header exceeds archive bounds.".to_string());
            }
            let raw_name = zip_bytes
                .get(name_start..name_end)
                .ok_or("ZIP local file name out of bounds.")?;
            let name = std::str::from_utf8(raw_name)
                .map_err(|_| "Refused extension archive with invalid UTF-8 entry name.".to_string())?;
            validate_entry_path(name)?;
            entries.push(name.to_string());
            if gp_flags & 0x0008 != 0 {
                return Err("Refused ZIP without central directory using streaming data descriptors.".to_string());
            }
            pos = data_start
                .checked_add(comp_size)
                .ok_or("ZIP local file payload bounds overflow.")?;
            if pos > zip_bytes.len() {
                return Err("Truncated ZIP local file payload.".to_string());
            }
        }
    }

    if entries.is_empty() {
        return Err("Refused empty or invalid extension ZIP archive.".to_string());
    }
    Ok(entries)
}

pub fn install_chrome_crx_bytes(
    crx_or_zip: &[u8],
    store_url: Option<String>,
    data_dir: &Path,
) -> Result<ExtensionEntry, String> {
    let zip_bytes = parse_crx_to_zip(crx_or_zip)?;
    validate_zip_entry_paths(zip_bytes)?;
    let id = format!("ext-{}", Uuid::new_v4().simple());
    let dst_dir = data_dir.join("extensions").join("chrome").join(&id);
    std::fs::create_dir_all(&dst_dir).map_err(|e| e.to_string())?;
    let tmp_zip = data_dir.join("extensions").join(format!("{id}.zip"));
    std::fs::write(&tmp_zip, zip_bytes).map_err(|e| e.to_string())?;

    // Defense-in-depth archive listing check via tar; fail closed on error or unsafe entry.
    let list_out = Command::new("tar")
        .args(["-tf", &tmp_zip.to_string_lossy()])
        .output();
    match list_out {
        Ok(out) if out.status.success() => {
            let listing = String::from_utf8_lossy(&out.stdout);
            for line in listing.lines() {
                let entry = line.trim_end_matches('\r');
                if !entry.is_empty()
                    && let Err(msg) = validate_entry_path(entry)
                {
                    let _ = std::fs::remove_file(&tmp_zip);
                    let _ = std::fs::remove_dir_all(&dst_dir);
                    return Err(msg);
                }
            }
        }
        _ => {
            let _ = std::fs::remove_file(&tmp_zip);
            let _ = std::fs::remove_dir_all(&dst_dir);
            return Err("Failed inspecting extension archive contents before extraction.".to_string());
        }
    }

    let extracted = Command::new("tar")
        .args([
            "-xf",
            &tmp_zip.to_string_lossy(),
            "-C",
            &dst_dir.to_string_lossy(),
        ])
        .status()
        .is_ok_and(|s| s.success());
    let extracted = if extracted {
        true
    } else {
        #[cfg(unix)]
        {
            Command::new("unzip")
                .args([
                    "-q",
                    "-o",
                    &tmp_zip.to_string_lossy(),
                    "-d",
                    &dst_dir.to_string_lossy(),
                ])
                .status()
                .is_ok_and(|s| s.success())
        }
        #[cfg(windows)]
        {
            false
        }
    };
    let _ = std::fs::remove_file(&tmp_zip);
    if !extracted {
        let _ = std::fs::remove_dir_all(&dst_dir);
        return Err("Failed extracting Chrome extension package.".to_string());
    }

    let manifest_path = dst_dir.join("manifest.json");
    if !manifest_path.is_file() {
        let _ = std::fs::remove_dir_all(&dst_dir);
        return Err("Extracted package is missing manifest.json.".to_string());
    }
    let text = std::fs::read_to_string(&manifest_path).map_err(|e| e.to_string())?;
    let val: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let raw_name = val.get("name").and_then(|v| v.as_str()).unwrap_or("Chrome Extension");
    let name = if raw_name.starts_with("__MSG_") {
        store_url
            .as_deref()
            .and_then(extract_chrome_store_id)
            .unwrap_or_else(|| "Store Extension".to_string())
    } else {
        raw_name.to_string()
    };
    let version = val
        .get("version")
        .and_then(|v| v.as_str())
        .unwrap_or("1.0.0")
        .to_string();

    Ok(ExtensionEntry {
        id,
        name,
        version,
        browser_engine: "chrome".to_string(),
        source_browser: "Chrome Web Store".to_string(),
        enabled: true,
        store_url,
        install_path: Some(dst_dir.to_string_lossy().to_string()),
        kind: "chrome_unpacked".to_string(),
    })
}

pub fn install_from_chrome_store(url_or_id: &str, data_dir: &Path) -> Result<ExtensionEntry, String> {
    let ext_id = extract_chrome_store_id(url_or_id)
        .ok_or("Invalid Chrome Web Store URL or 32-character extension ID.")?;
    let dl_url = format!(
        "https://clients2.google.com/service/update2/crx?response=redirect&prodversion=131.0.0.0&acceptformat=crx2,crx3&x=id%3D{ext_id}%26uc"
    );
    let ext_dir = data_dir.join("extensions");
    std::fs::create_dir_all(&ext_dir).map_err(|e| e.to_string())?;
    let tmp_crx = ext_dir.join(format!("dl-{ext_id}.crx"));
    let st = Command::new("curl")
        .args([
            "-fsSL",
            "--max-time",
            "25",
            "--max-filesize",
            "50000000",
            "-o",
            &tmp_crx.to_string_lossy(),
            &dl_url,
        ])
        .status()
        .map_err(|e| format!("Failed launching curl: {e}"))?;
    if !st.success() {
        let _ = std::fs::remove_file(&tmp_crx);
        return Err(format!("Could not download Chrome extension '{ext_id}'. Check network access."));
    }
    let bytes = std::fs::read(&tmp_crx).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&tmp_crx);
    let store_url = format!("https://chromewebstore.google.com/detail/{ext_id}");
    install_chrome_crx_bytes(&bytes, Some(store_url), data_dir)
}

pub fn install_from_firefox_amo(url_or_slug: &str, data_dir: &Path) -> Result<ExtensionEntry, String> {
    let slug = extract_amo_slug(url_or_slug)
        .ok_or("Invalid Firefox Add-ons URL or add-on slug.")?;
    let api_url = format!("https://addons.mozilla.org/api/v5/addons/addon/{slug}/");
    let out = Command::new("curl")
        .args(["-fsSL", "--max-time", "15", &api_url])
        .output()
        .map_err(|e| format!("Failed launching curl: {e}"))?;
    if !out.status.success() {
        return Err(format!("Firefox Add-on '{slug}' not found on addons.mozilla.org."));
    }
    let meta: serde_json::Value = serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("Invalid AMO metadata response: {e}"))?;
    let name = meta
        .get("name")
        .and_then(|v| {
            v.as_str()
                .or_else(|| v.get("en-US").and_then(|x| x.as_str()))
                .or_else(|| v.as_object().and_then(|m| m.values().next()).and_then(|x| x.as_str()))
        })
        .unwrap_or(&slug)
        .to_string();
    let version = meta
        .pointer("/current_version/version")
        .and_then(|v| v.as_str())
        .unwrap_or("latest")
        .to_string();
    let file_url = meta
        .pointer("/current_version/file/url")
        .and_then(|v| v.as_str())
        .ok_or("AMO metadata missing downloadable .xpi URL.")?;
    let expected_sha256 = meta
        .pointer("/current_version/file/hash")
        .and_then(|v| v.as_str())
        .and_then(|h| h.strip_prefix("sha256:"));

    let dst_dir = data_dir.join("profiles").join("firefox-core").join("extensions");
    std::fs::create_dir_all(&dst_dir).map_err(|e| e.to_string())?;
    let dst_path = dst_dir.join(format!("{slug}.xpi"));
    let dl = Command::new("curl")
        .args([
            "-fsSL",
            "--max-time",
            "25",
            "--max-filesize",
            "50000000",
            "-o",
            &dst_path.to_string_lossy(),
            file_url,
        ])
        .status()
        .map_err(|e| format!("Failed downloading .xpi: {e}"))?;
    if !dl.success() {
        let _ = std::fs::remove_file(&dst_path);
        return Err(format!("Failed downloading .xpi for '{slug}'."));
    }

    if let Some(expected_hex) = expected_sha256 {
        let bytes = std::fs::read(&dst_path).map_err(|e| e.to_string())?;
        let digest = Sha256::digest(&bytes);
        let actual_hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        if !actual_hex.eq_ignore_ascii_case(expected_hex) {
            let _ = std::fs::remove_file(&dst_path);
            return Err("Downloaded .xpi failed SHA-256 verification.".to_string());
        }
    }

    Ok(ExtensionEntry {
        id: format!("xpi-{}", Uuid::new_v4().simple()),
        name,
        version,
        browser_engine: "firefox".to_string(),
        source_browser: "Firefox Add-ons".to_string(),
        enabled: true,
        store_url: Some(format!("https://addons.mozilla.org/en-US/firefox/addon/{slug}/")),
        install_path: Some(dst_path.to_string_lossy().to_string()),
        kind: "firefox_xpi".to_string(),
    })
}

pub fn install_firefox_xpi(src_file: &Path, data_dir: &Path) -> Result<ExtensionEntry, String> {
    if !src_file.is_file() {
        return Err(format!("XPI file not found: {}", src_file.display()));
    }
    let ext = src_file
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext != "xpi" {
        return Err("Expected a .xpi Firefox add-on archive.".to_string());
    }
    let file_name = src_file
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| format!("addon-{}.xpi", Uuid::new_v4().simple()));
    let stem = src_file
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Firefox Add-on".to_string());

    let dst_dir = data_dir.join("profiles").join("firefox-core").join("extensions");
    std::fs::create_dir_all(&dst_dir)
        .map_err(|e| format!("Failed creating Firefox extensions directory: {e}"))?;
    let dst_path: PathBuf = dst_dir.join(&file_name);
    std::fs::copy(src_file, &dst_path)
        .map_err(|e| format!("Failed copying .xpi add-on: {e}"))?;

    Ok(ExtensionEntry {
        id: format!("xpi-{}", Uuid::new_v4().simple()),
        name: stem,
        version: "local".to_string(),
        browser_engine: "firefox".to_string(),
        source_browser: "User Installed".to_string(),
        enabled: true,
        store_url: None,
        install_path: Some(dst_path.to_string_lossy().to_string()),
        kind: "firefox_xpi".to_string(),
    })
}

pub fn match_userscript_url(pattern: &str, target_url: &str) -> bool {
    let p = pattern.trim().to_ascii_lowercase();
    let u = target_url.trim().to_ascii_lowercase();
    if p.is_empty() || p == "*" || p == "<all_urls>" {
        return true;
    }
    if let Some(suffix) = p.strip_prefix("*.") {
        if let Ok(parsed) = url::Url::parse(&u)
            && let Some(host) = parsed.host_str()
        {
            return host == suffix || host.ends_with(&format!(".{suffix}"));
        }
        return u.contains(suffix);
    }
    u.contains(&p)
}

pub fn build_userscript_injection(scripts: &[UserScriptExtension]) -> String {
    let active: Vec<&UserScriptExtension> = scripts.iter().filter(|s| s.enabled).collect();
    if active.is_empty() {
        return String::new();
    }
    let mut out = String::from("(function(){\nconst href = location.href.toLowerCase();\nconst host = (location.hostname || '').toLowerCase();\nconst match = (pat) => {\n  const p = (pat || '').trim().toLowerCase();\n  if (!p || p === '*' || p === '<all_urls>') return true;\n  if (p.startsWith('*.')) { const s = p.slice(2); return host === s || host.endsWith('.' + s); }\n  return href.includes(p);\n};\n");
    for s in active {
        let pat_json = serde_json::to_string(&s.match_pattern).unwrap_or_else(|_| "\"*\"".to_string());
        let css_json = serde_json::to_string(&s.css_code).unwrap_or_else(|_| "\"\"".to_string());
        out.push_str(&format!("if (match({pat_json})) {{\n"));
        if !s.css_code.trim().is_empty() {
            out.push_str(&format!(
                "  try {{ const st = document.createElement('style'); st.textContent = {css_json}; (document.head || document.documentElement).appendChild(st); }} catch {{}}\n"
            ));
        }
        if !s.js_code.trim().is_empty() {
            out.push_str(&format!("  try {{ {} }} catch (e) {{ console.warn('Vela script error', e); }}\n", s.js_code));
        }
        out.push_str("}\n");
    }
    out.push_str("})();");
    out
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let dst_path = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &dst_path)?;
        } else {
            std::fs::copy(entry.path(), dst_path)?;
        }
    }
    Ok(())
}

use crate::models::{Bookmark, PortableCookie, VaultLoginSecret};
use chrono::Utc;
use uuid::Uuid;

/// Parses Netscape `bookmarks.html` exports (supported by Chrome, Edge, Brave, Firefox, Safari, Arc).
pub fn parse_bookmarks_html(content: &str, source: &str) -> Vec<Bookmark> {
    let mut out = Vec::new();
    let mut folder_stack: Vec<String> = Vec::new();
    let now = Utc::now().timestamp_millis();

    for line in content.lines() {
        let t = line.trim();
        let tl = t.to_ascii_lowercase();
        if tl.contains("<h3") {
            if let Some(title) = extract_tag_text(t, "h3") {
                folder_stack.push(html_unescape(&title));
            }
        } else if tl.starts_with("</dl>") {
            folder_stack.pop();
        } else if tl.contains("<a ")
            && let Some(href) = extract_attr(t, "href")
        {
            let title = extract_tag_text(t, "a").unwrap_or_else(|| href.clone());
            out.push(Bookmark {
                id: Uuid::new_v4().to_string(),
                title: html_unescape(&title),
                url: html_unescape(&href),
                folder_path: folder_stack.join("/"),
                space_id: None,
                created_ms: now,
                source_browser: Some(source.to_string()),
            });
        }
    }
    out
}

/// Parses browser password CSV exports (`name,url,username,password`).
pub fn parse_passwords_csv(content: &str, source: &str) -> Vec<VaultLoginSecret> {
    let mut out = Vec::new();
    let now = Utc::now().timestamp_millis();
    let mut lines = content.lines();
    let Some(header_line) = lines.next() else {
        return out;
    };
    let headers: Vec<String> = split_csv_row(header_line)
        .into_iter()
        .map(|h| h.trim().to_ascii_lowercase())
        .collect();
    let url_idx = headers.iter().position(|h| h == "url" || h == "origin" || h == "website");
    let user_idx = headers.iter().position(|h| h == "username" || h == "user" || h == "login");
    let pass_idx = headers.iter().position(|h| h == "password" || h == "pass");
    let (Some(ui), Some(li), Some(pi)) = (url_idx, user_idx, pass_idx) else {
        return out;
    };
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        let cols = split_csv_row(line);
        let url = cols.get(ui).cloned().unwrap_or_default();
        let user = cols.get(li).cloned().unwrap_or_default();
        let pass = cols.get(pi).cloned().unwrap_or_default();
        if url.is_empty() || pass.is_empty() {
            continue;
        }
        out.push(VaultLoginSecret {
            id: Uuid::new_v4().to_string(),
            origin_url: url,
            username: user,
            password: pass,
            created_ms: now,
            source_browser: Some(source.to_string()),
        });
    }
    out
}

/// Parses Netscape `cookies.txt` exports (tab-separated 7 columns).
pub fn parse_cookies_txt(content: &str) -> Vec<PortableCookie> {
    let mut out = Vec::new();
    for line in content.lines() {
        let mut t = line.trim();
        if t.is_empty() {
            continue;
        }
        let is_http_only = if let Some(rest) = t.strip_prefix("#HttpOnly_") {
            t = rest;
            true
        } else if t.starts_with('#') {
            continue;
        } else {
            false
        };
        let parts: Vec<&str> = t.split('\t').collect();
        if parts.len() < 7 {
            continue;
        }
        let exp = parts[4].parse::<i64>().ok().filter(|&v| v > 0);
        out.push(PortableCookie {
            domain: parts[0].to_string(),
            path: parts[2].to_string(),
            is_secure: parts[3].eq_ignore_ascii_case("TRUE"),
            expires_unix: exp,
            name: parts[5].to_string(),
            value: parts[6].to_string(),
            is_http_only,
            same_site: "lax".to_string(),
        });
    }
    out
}

fn extract_attr(line: &str, attr: &str) -> Option<String> {
    let lower = line.to_ascii_lowercase();
    let needle = format!("{attr}=\"");
    let start = lower.find(&needle)? + needle.len();
    let end = line[start..].find('"')?;
    Some(line[start..start + end].to_string())
}

fn extract_tag_text(line: &str, tag: &str) -> Option<String> {
    let lower = line.to_ascii_lowercase();
    let open = lower.find(&format!("<{tag}"))?;
    let after_gt = line[open..].find('>')? + open + 1;
    let close = lower[after_gt..].find(&format!("</{tag}>"))? + after_gt;
    Some(line[after_gt..close].trim().to_string())
}

fn html_unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

fn split_csv_row(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                if in_quotes && chars.peek() == Some(&'"') {
                    cur.push('"');
                    let _ = chars.next();
                } else {
                    in_quotes = !in_quotes;
                }
            }
            ',' if !in_quotes => {
                out.push(cur.clone());
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    out.push(cur);
    out
}

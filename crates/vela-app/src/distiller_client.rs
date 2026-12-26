use serde_json::{Value, json};

pub(crate) fn run_external_distiller(
    provider: &str,
    endpoint: &str,
    model: &str,
    api_key: Option<&str>,
    title: &str,
    url: &str,
    excerpt: &str,
    mode: &str,
) -> Option<String> {
    let prompt = if mode == "actions" {
        format!("Extract 3-5 concrete action items as '- [ ] ' markdown checkboxes and 2 brief takeaways from this page.\nTitle: {title}\nURL: {url}\n\n{excerpt}")
    } else {
        format!("Summarize this page into '## Key Takeaways' (3-5 concise bullets) and '## Action Items' ('- [ ] ' checkboxes).\nTitle: {title}\nURL: {url}\n\n{excerpt}")
    };
    let clean_ep = endpoint.trim();
    if !(clean_ep.starts_with("http://") || clean_ep.starts_with("https://")) {
        return None;
    }
    let body = if provider == "ollama" {
        json!({
            "model": if model.is_empty() { "llama3.2" } else { model },
            "stream": false,
            "messages": [{ "role": "user", "content": prompt }],
        })
    } else {
        json!({
            "model": if model.is_empty() { "gpt-4o-mini" } else { model },
            "messages": [{ "role": "user", "content": prompt }],
            "temperature": 0.2,
        })
    };
    let mut cmd = std::process::Command::new("curl");
    cmd.args(["-sS", "--max-time", "25", "-X", "POST", clean_ep, "-H", "Content-Type: application/json"]);
    if let Some(k) = api_key
        && !k.trim().is_empty()
    {
        cmd.args(["-H", &format!("Authorization: Bearer {}", k.trim())]);
    }
    cmd.args(["-d", &body.to_string()]);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let v: Value = serde_json::from_slice(&out.stdout).ok()?;
    let txt = v
        .pointer("/message/content")
        .or_else(|| v.pointer("/choices/0/message/content"))
        .and_then(|x| x.as_str())?
        .trim()
        .to_string();
    if txt.is_empty() {
        None
    } else {
        Some(format!("Source: {url}\n\n{txt}\n"))
    }
}

use std::collections::HashSet;

const STOPWORDS: &[&str] = &[
    "the", "and", "for", "with", "that", "this", "from", "are", "was", "were", "have", "has",
    "had", "not", "but", "you", "your", "can", "will", "into", "about", "more", "than", "then",
    "they", "their", "them", "been", "being", "also", "just", "like", "over", "such", "when",
    "where", "which", "what", "how", "who", "all", "any", "each", "our", "out", "use", "using",
];

fn normalize_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn split_sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = normalize_ws(line);
        if trimmed.len() < 28 {
            continue;
        }
        let mut buf = String::new();
        for ch in trimmed.chars() {
            buf.push(ch);
            if matches!(ch, '.' | '!' | '?') && buf.len() >= 38 {
                let s = normalize_ws(&buf);
                if s.len() >= 32 {
                    out.push(s);
                }
                buf.clear();
            }
        }
        let rem = normalize_ws(&buf);
        if rem.len() >= 38 {
            out.push(rem);
        }
    }
    out
}

fn title_keywords(title: &str) -> HashSet<String> {
    let stop: HashSet<&str> = STOPWORDS.iter().copied().collect();
    title
        .to_ascii_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 3 && !stop.contains(w))
        .map(|w| w.to_string())
        .collect()
}

fn score_sentence(s: &str, idx: usize, kw: &HashSet<String>) -> i32 {
    let len = s.len() as i32;
    let mut score = 0;
    if (45..=220).contains(&len) {
        score += 18;
    } else if len <= 300 {
        score += 8;
    }
    if idx < 3 {
        score += 6;
    }
    if s.chars().any(|c| c.is_ascii_digit()) {
        score += 8;
    }
    let lower = s.to_ascii_lowercase();
    for term in [
        "important",
        "must",
        "should",
        "recommend",
        "result",
        "because",
        "however",
        "key",
        "summary",
        "supports",
        "allows",
        "includes",
        "default",
        "step",
        "note",
        "verify",
    ] {
        if lower.contains(term) {
            score += 5;
        }
    }
    for word in lower.split(|c: char| !c.is_alphanumeric()) {
        if kw.contains(word) {
            score += 7;
        }
    }
    if lower.contains("cookie") || lower.contains("privacy policy") || lower.contains("subscribe") {
        score -= 20;
    }
    score
}

/// Zero-network extractive distiller converting a webpage excerpt into structured
/// markdown takeaways and interactive `- [ ]` action items for Encrypted Notes.
pub fn distill_text_offline(title: &str, url: &str, excerpt: &str, mode: &str) -> String {
    let clean_title = if title.trim().is_empty() {
        "Captured Page"
    } else {
        title.trim()
    };
    let clean_url = url.trim();
    let kw = title_keywords(clean_title);

    let sentences = split_sentences(excerpt);
    let mut seen = HashSet::new();
    let mut ranked: Vec<(i32, usize, String)> = Vec::new();
    for (idx, s) in sentences.into_iter().enumerate() {
        let key = s.to_ascii_lowercase().chars().take(64).collect::<String>();
        if !seen.insert(key) {
            continue;
        }
        let sc = score_sentence(&s, idx, &kw);
        let clipped = if s.len() > 240 {
            format!("{}...", s.chars().take(237).collect::<String>().trim_end())
        } else {
            s
        };
        ranked.push((sc, idx, clipped));
    }

    ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let take_n = if mode == "actions" { 4 } else { 5 };
    let mut top: Vec<(usize, String)> = ranked
        .iter()
        .take(take_n)
        .map(|(_, idx, text)| (*idx, text.clone()))
        .collect();
    top.sort_by_key(|(idx, _)| *idx);

    let mut out = String::new();
    if !clean_url.is_empty() {
        out.push_str(&format!("Source: {clean_url}\n\n"));
    }

    out.push_str("## Key Takeaways\n");
    if top.is_empty() {
        let fallback = normalize_ws(excerpt);
        if fallback.is_empty() {
            out.push_str("- No readable body text found on this page.\n");
        } else {
            let short = fallback.chars().take(220).collect::<String>();
            out.push_str(&format!("- {short}\n"));
        }
    } else {
        for (_, line) in &top {
            out.push_str(&format!("- {line}\n"));
        }
    }

    out.push_str("\n## Action Items\n");
    let action_candidates: Vec<String> = ranked
        .iter()
        .map(|(_, _, t)| t.clone())
        .filter(|t| {
            let l = t.to_ascii_lowercase();
            l.contains("should ")
                || l.contains("must ")
                || l.contains("need to ")
                || l.contains("run ")
                || l.contains("check ")
                || l.contains("install ")
                || l.contains("update ")
                || l.contains("configure ")
                || l.contains("review ")
        })
        .take(3)
        .collect();

    if action_candidates.is_empty() {
        out.push_str(&format!("- [ ] Review key points from {clean_title}\n"));
        out.push_str("- [ ] Follow up or archive tab\n");
    } else {
        for a in action_candidates {
            let item = a.chars().take(120).collect::<String>();
            out.push_str(&format!("- [ ] {item}\n"));
        }
    }

    out
}

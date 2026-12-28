use url::Url;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginOutcomeObservation {
    pub submitted_url: String,
    pub current_url: String,
    pub has_visible_password_input: bool,
    pub visible_error_text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginOutcomeVerdict {
    Success,
    Failed,
    Uncertain,
}

const FAILURE_PHRASES: &[&str] = &[
    "invalid",
    "incorrect",
    "wrong password",
    "wrong username",
    "login failed",
    "sign in failed",
    "authentication failed",
    "try again",
    "not recognized",
    "doesn't match",
    "does not match",
    "unable to sign in",
    "bad credentials",
    "account not found",
    "unauthorized",
    "denied",
    "locked",
];

fn path_looks_like_auth(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    p.contains("login")
        || p.contains("signin")
        || p.contains("sign-in")
        || p.contains("/auth")
        || p.contains("authenticate")
}

fn normalized_path_and_query(raw: &str) -> (String, String) {
    if let Ok(u) = Url::parse(raw) {
        let q = u.query().unwrap_or("").to_ascii_lowercase();
        (u.path().to_ascii_lowercase(), q)
    } else {
        (raw.trim().to_ascii_lowercase(), String::new())
    }
}

/// Evaluates whether a submitted login attempt succeeded before offering to save
/// credentials in Vela Vault.
pub fn evaluate_login_outcome(obs: &LoginOutcomeObservation) -> LoginOutcomeVerdict {
    let err_lower = obs.visible_error_text.trim().to_ascii_lowercase();
    if !err_lower.is_empty() && FAILURE_PHRASES.iter().any(|p| err_lower.contains(p)) {
        return LoginOutcomeVerdict::Failed;
    }

    let (sub_path, sub_q) = normalized_path_and_query(&obs.submitted_url);
    let (cur_path, cur_q) = normalized_path_and_query(&obs.current_url);
    let url_changed = cur_path != sub_path || cur_q != sub_q;

    if obs.has_visible_password_input {
        if !url_changed || path_looks_like_auth(&cur_path) {
            return LoginOutcomeVerdict::Failed;
        }
        return LoginOutcomeVerdict::Uncertain;
    }

    if path_looks_like_auth(&cur_path) {
        return LoginOutcomeVerdict::Uncertain;
    }

    LoginOutcomeVerdict::Success
}

use crate::models::SitePrefs;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::RwLock;
use url::Url;

pub const BLOCKED_DOMAINS: &[&str] = &[
    // Ad networks & exchanges
    "doubleclick.net", "googlesyndication.com", "googleadservices.com", "googletagservices.com",
    "googletagmanager.com", "adservice.google.com", "pagead2.googlesyndication.com", "adnxs.com",
    "adsrvr.org", "adform.net", "adroll.com", "advertising.com", "amazon-adsystem.com",
    "criteo.com", "criteo.net", "pubmatic.com", "rubiconproject.com", "openx.net", "casalemedia.com",
    "indexww.com", "contextweb.com", "sovrn.com", "lijit.com", "sharethrough.com", "triplelift.com",
    "33across.com", "media.net", "taboola.com", "outbrain.com", "revcontent.com", "mgid.com",
    "zergnet.com", "bidswitch.net", "smartadserver.com", "yieldmo.com", "gumgum.com", "teads.tv",
    "moatads.com", "iasds01.com", "integralads.com", "doubleverify.com", "flashtalking.com",
    "serving-sys.com", "mathtag.com", "turn.com", "rlcdn.com", "demdex.net", "bluekai.com",
    "krxd.net", "lotame.com", "crwdcntrl.net", "exelator.com", "eyeota.net", "tapad.com",
    "liveintent.com", "pippio.com", "bidr.io", "spotxchange.com", "springserve.com", "tremorhub.com",
    "stickyadstv.com", "freewheel.tv", "adcolony.com", "unityads.unity3d.com", "applovin.com",
    "vungle.com", "ironsrc.com", "inmobi.com", "chartboost.com", "mopub.com", "fyber.com",
    "popads.net", "popcash.net", "propellerads.com", "exoclick.com", "juicyads.com", "trafficjunky.net",
    "adsterra.com", "hilltopads.net", "clickadu.com", "adcash.com", "richads.com", "pushground.com",
    "carbonads.net", "buysellads.com", "bsa.optimize.com", "ads.yahoo.com", "gemini.yahoo.com",
    "ad.mail.ru", "an.yandex.ru", "ads.twitter.com", "ads-api.twitter.com", "ads.linkedin.com",
    "ads.tiktok.com", "business-api.tiktok.com", "analytics.tiktok.com", "ads.pinterest.com",
    "ads.reddit.com", "alb.reddit.com", "events.redditmedia.com", "pixel.reddit.com",
    "ads.snapchat.com", "sc-static.net", "tr.snapchat.com", "ads.youtube.com",
    // Analytics, telemetry & session replay
    "google-analytics.com", "analytics.google.com", "ssl.google-analytics.com", "stats.g.doubleclick.net",
    "connect.facebook.net", "pixel.facebook.com", "an.facebook.com", "graph.instagram.com",
    "bat.bing.com", "c.bing.com", "clarity.ms", "hotjar.com", "static.hotjar.com", "fullstory.com",
    "rs.fullstory.com", "mouseflow.com", "crazyegg.com", "luckyorange.com", "smartlook.com",
    "inspectlet.com", "logrocket.com", "lr-ingest.io", "heapanalytics.com", "cdn.heapanalytics.com",
    "mixpanel.com", "api.mixpanel.com", "api-js.mixpanel.com", "amplitude.com", "api2.amplitude.com",
    "segment.io", "segment.com", "api.segment.io", "cdn.segment.com", "kissmetrics.com",
    "quantserve.com", "quantcount.com", "scorecardresearch.com", "sb.scorecardresearch.com",
    "chartbeat.com", "chartbeat.net", "static.chartbeat.com", "newrelic.com", "js-agent.newrelic.com",
    "bam.nr-data.net", "bam-cell.nr-data.net", "browser-intake-datadoghq.com", "sentry-cdn.com",
    "bugsnag.com", "notify.bugsnag.com", "rollbar.com", "app.link", "branch.io", "api.branch.io",
    "adjust.com", "appsflyer.com", "kochava.com", "singular.net", "tenjin.io", "onelink.me",
    "omniture.com", "2o7.net", "omtrdc.net", "everesttech.net", "optimizely.com", "logx.optimizely.com",
    "vwo.com", "dev.visualwebsiteoptimizer.com", "kameleoon.eu", "ab-tasty.com", "abtasty.com",
    "snowplowanalytics.com", "collector.snowplow.io", "piwik.pro", "statcounter.com",
    "histats.com", "clicky.com", "getclicky.com", "woopra.com", "intercom.io", "api-iam.intercom.io",
    "tealiumiq.com", "tags.tiqcdn.com", "ensighten.com", "nexus.ensighten.com", "mparticle.com",
    "braze.com", "sdk.iad-01.braze.com", "onesignal.com", "clevertap.com", "moengage.com",
    "urbanairship.com", "localytics.com", "leanplum.com", "swrve.com", "parsely.com",
    "pixel.parsely.com", "skimresources.com", "viglink.com", "redirect.viglink.com",
    "adobedtm.com", "assets.adobedtm.com", "dpm.demdex.net", "edge.adobedc.net",
    "mc.yandex.ru", "metrica.yandex.com", "pixel.wp.com", "stats.wp.com", "sb.voicefive.com",
    "t.co", "static.ads-twitter.com", "analytics.twitter.com", "px.ads.linkedin.com",
    "snap.licdn.com", "ct.pinterest.com", "trk.pinterest.com", "events.mapbox.com",
    "telemetry.mozilla.org", "incoming.telemetry.mozilla.org", "events.data.microsoft.com",
    "vortex.data.microsoft.com", "watson.telemetry.microsoft.com", "metrics.icloud.com",
    "xp.apple.com", "iad.apple.com", "advertising.apple.com", "admarvel.com", "admixer.net",
    "adblade.com", "adzerk.net", "e.serverbid.com", "prebid.org", "ib.adnxs.com", "secure.adnxs.com",
    "sync.taboola.com", "trc.taboola.com", "widgets.outbrain.com", "log.outbrain.com",
    "match.adsrvr.org", "insight.adsrvr.org", "sync.crwdcntrl.net", "id5-sync.com", "uidapi.com",
    "agkn.com", "adsymptotic.com", "company-target.com", "6sc.co", "marketo.net", "munchkin.marketo.net",
    "pardot.com", "pi.pardot.com", "hs-analytics.net", "hs-scripts.com", "track.hubspot.com",
    "forms.hsforms.com", "eloqua.com", "en25.com", "bounceexchange.com", "bouncex.net",
    "justuno.com", "privy.com", "klaviyo.com", "a.klaviyo.com", "cquotient.com", "dynamicyield.com",
    "monetate.net", "evergage.com", "igodigital.com", "salesforce-scrt.com", "krxd.net",
    "fingerprintjs.com", "fpjs.io", "openfpcdn.io", "perimeterx.net", "px-cdn.net",
    "casalemedia.com", "htlb.casalemedia.com", "fastlane.rubiconproject.com", "pixel.rubiconproject.com",
    "hbopenbid.pubmatic.com", "ads.pubmatic.com", "gads.pubmatic.com", "gum.criteo.com",
    "static.criteo.net", "dis.criteo.com", "bidder.criteo.com", "us-u.openx.net", "rtb.openx.net",
    "tpc.googlesyndication.com", "fundingchoicesmessages.google.com", "ep1.adtrafficquality.google",
    "ep2.adtrafficquality.google", "csi.gstatic.com", "securepubads.g.doubleclick.net",
    "pubads.g.doubleclick.net", "cm.g.doubleclick.net", "static.doubleclick.net",
];

pub struct TrackerBlocker {
    domains: HashSet<&'static str>,
    dynamic_domains: RwLock<HashSet<String>>,
    allowlist: RwLock<HashSet<String>>,
    blocked_by_site: RwLock<HashMap<String, Vec<String>>>,
    enabled: AtomicBool,
    blocked_count: AtomicU64,
}

impl Default for TrackerBlocker {
    fn default() -> Self {
        Self::new(true)
    }
}

impl TrackerBlocker {
    pub fn new(enabled: bool) -> Self {
        let mut domains = HashSet::with_capacity(BLOCKED_DOMAINS.len());
        for d in BLOCKED_DOMAINS {
            domains.insert(*d);
        }
        Self {
            domains,
            dynamic_domains: RwLock::new(HashSet::new()),
            allowlist: RwLock::new(HashSet::new()),
            blocked_by_site: RwLock::new(HashMap::new()),
            enabled: AtomicBool::new(enabled),
            blocked_count: AtomicU64::new(0),
        }
    }

    pub fn load_filter_dir(&self, filters_dir: &Path) -> usize {
        if !filters_dir.is_dir() {
            return self.domain_count();
        }
        let mut parsed_all = HashSet::new();
        if let Ok(entries) = std::fs::read_dir(filters_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file()
                    && p.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("txt"))
                    && let Ok(text) = std::fs::read_to_string(&p)
                {
                    for d in parse_abp_filter_domains(&text) {
                        parsed_all.insert(d);
                    }
                }
            }
        }
        if let Ok(mut g) = self.dynamic_domains.write() {
            *g = parsed_all;
        }
        self.domain_count()
    }

    pub fn update_filter_lists(filters_dir: &Path) -> Result<usize, String> {
        std::fs::create_dir_all(filters_dir).map_err(|e| e.to_string())?;
        let tmp_path = filters_dir.join("easylist_domains.tmp");
        let dst_path = filters_dir.join("easylist_domains.txt");
        let urls = [
            "https://pgl.yoyo.org/adservers/serverlist.php?hostformat=hosts&showintro=0&mimetype=plaintext",
            "https://easylist.to/easylist/easylist.txt",
        ];
        let mut last_err = "Failed downloading filter lists".to_string();
        for u in urls {
            let status = Command::new("curl")
                .args([
                    "-fsSL",
                    "--max-time",
                    "15",
                    "--max-filesize",
                    "8000000",
                    "-o",
                    &tmp_path.to_string_lossy(),
                    u,
                ])
                .status();
            if let Ok(st) = status
                && st.success()
                && let Ok(text) = std::fs::read_to_string(&tmp_path)
            {
                let domains = parse_abp_filter_domains(&text);
                if domains.len() > 100 {
                    let normalized: String = domains.iter().map(|d| format!("||{d}^\n")).collect();
                    std::fs::write(&dst_path, normalized).map_err(|e| e.to_string())?;
                    let _ = std::fs::remove_file(&tmp_path);
                    return Ok(domains.len());
                }
                last_err = format!("Filter list from {u} contained too few valid domains");
            } else {
                last_err = format!("curl failed for {u}");
            }
        }
        let _ = std::fs::remove_file(&tmp_path);
        Err(last_err)
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn blocked_count(&self) -> u64 {
        self.blocked_count.load(Ordering::Relaxed)
    }

    pub fn record_blocked_for_site(&self, page_host: &str, tracker_host: &str) {
        let ph = normalize_host(page_host);
        let th = normalize_host(tracker_host);
        if ph.is_empty() || th.is_empty() {
            return;
        }
        if let Ok(mut g) = self.blocked_by_site.write() {
            if g.len() >= 100 && !g.contains_key(&ph) {
                return;
            }
            let list = g.entry(ph).or_default();
            if list.len() < 40 && !list.contains(&th) {
                list.push(th);
            }
        }
    }

    pub fn blocked_hosts_snapshot(&self) -> HashMap<String, Vec<String>> {
        self.blocked_by_site
            .read()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn allowlist(&self) -> Vec<String> {
        let mut list: Vec<String> = self
            .allowlist
            .read()
            .map(|g| g.iter().cloned().collect())
            .unwrap_or_default();
        list.sort();
        list
    }

    pub fn set_allowlist(&self, hosts: Vec<String>) {
        if let Ok(mut g) = self.allowlist.write() {
            g.clear();
            for h in hosts {
                let norm = normalize_host(&h);
                if !norm.is_empty() {
                    g.insert(norm);
                }
            }
        }
    }

    pub fn toggle_allowlist(&self, host: &str) -> bool {
        let norm = normalize_host(host);
        if norm.is_empty() {
            return false;
        }
        if let Ok(mut g) = self.allowlist.write() {
            if g.contains(&norm) {
                g.remove(&norm);
                return false;
            } else {
                g.insert(norm);
                return true;
            }
        }
        false
    }

    pub fn is_host_allowlisted(&self, host: &str) -> bool {
        let norm = normalize_host(host);
        if let Ok(g) = self.allowlist.read() {
            let mut cur = norm.as_str();
            loop {
                if g.contains(cur) {
                    return true;
                }
                match cur.find('.') {
                    Some(pos) => cur = &cur[pos + 1..],
                    None => break,
                }
            }
        }
        false
    }

    pub fn should_block(&self, request_url: &str, page_url: Option<&str>) -> bool {
        if !self.is_enabled() {
            return false;
        }
        let Ok(parsed) = Url::parse(request_url) else {
            return false;
        };
        if !matches!(parsed.scheme(), "http" | "https") {
            return false;
        }
        let Some(host) = parsed.host_str() else {
            return false;
        };
        if let Some(pu) = page_url
            && let Ok(p) = Url::parse(pu)
            && let Some(ph) = p.host_str()
            && self.is_host_allowlisted(ph)
        {
            return false;
        }
        let norm = normalize_host(host);
        if self.is_host_allowlisted(&norm) {
            return false;
        }
        let dyn_guard = self.dynamic_domains.read().ok();
        let mut cur = norm.as_str();
        loop {
            if self.domains.contains(cur) || dyn_guard.as_ref().is_some_and(|g| g.contains(cur)) {
                self.blocked_count.fetch_add(1, Ordering::Relaxed);
                if let Some(pu) = page_url {
                    self.record_blocked_for_site(pu, cur);
                }
                return true;
            }
            match cur.find('.') {
                Some(pos) => cur = &cur[pos + 1..],
                None => break,
            }
        }
        false
    }

    pub fn block_script_snippet(&self) -> String {
        let mut seen: HashSet<String> = HashSet::with_capacity(BLOCKED_DOMAINS.len() + 400);
        let mut list: Vec<String> = Vec::with_capacity(BLOCKED_DOMAINS.len() + 400);
        for &d in BLOCKED_DOMAINS {
            let owned = d.to_string();
            if seen.insert(owned.clone()) {
                list.push(owned);
            }
        }
        if let Ok(g) = self.dynamic_domains.read() {
            let mut dyn_added = 0usize;
            for d in g.iter() {
                if dyn_added >= 400 {
                    break;
                }
                if seen.insert(d.clone()) {
                    list.push(d.clone());
                    dyn_added += 1;
                }
            }
        }
        let json = serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_string());
        format!(
            r#"(function(){{
  if (window.__velaCompatMode) return;
  const blocked = new Set({json});
  const match = (u) => {{
    try {{
      let cur = new URL(u, location.href).hostname.toLowerCase();
      while (true) {{
        if (blocked.has(cur)) return true;
        const dot = cur.indexOf('.');
        if (dot < 0) return false;
        cur = cur.slice(dot + 1);
      }}
    }} catch {{ return false; }}
  }};
  const report = (u) => {{
    try {{
      const th = new URL(u, location.href).hostname.toLowerCase();
      if (window.ipc && typeof window.ipc.postMessage === 'function') {{
        window.ipc.postMessage(JSON.stringify({{ vela_internal: 'tracker_blocked', page_host: location.hostname, tracker_host: th }}));
      }}
    }} catch {{}}
  }};
  const origFetch = window.fetch;
  if (origFetch) {{
    window.fetch = function(input, init) {{
      const url = typeof input === 'string' ? input : (input && input.url) || '';
      if (!window.__velaCompatMode && match(url)) {{ report(url); return Promise.reject(new TypeError('Blocked by Vela Shield')); }}
      return origFetch.call(this, input, init);
    }};
  }}
  if (window.XMLHttpRequest && XMLHttpRequest.prototype) {{
    const origOpen = XMLHttpRequest.prototype.open;
    const origSend = XMLHttpRequest.prototype.send;
    XMLHttpRequest.prototype.open = function(method, url, ...rest) {{
      if (!window.__velaCompatMode && match(String(url))) {{
        report(String(url));
        this.__velaBlocked = true;
        return origOpen.call(this, method, 'about:blank', ...rest);
      }}
      this.__velaBlocked = false;
      return origOpen.call(this, method, url, ...rest);
    }};
    XMLHttpRequest.prototype.send = function(...args) {{
      if (this.__velaBlocked) {{
        this.dispatchEvent(new Event('error'));
        return;
      }}
      return origSend.apply(this, args);
    }};
  }}
  if (navigator.sendBeacon) {{
    const origBeacon = navigator.sendBeacon.bind(navigator);
    navigator.sendBeacon = (url, data) => {{
      if (!window.__velaCompatMode && match(String(url))) {{ report(String(url)); return true; }}
      return origBeacon(url, data);
    }};
  }}
}})();"#,
        )
    }

    /// Safe cookie-banner auto-reject snippet. Only clicks explicit reject/decline/necessary-only
    /// controls inside consent dialogs, never Accept buttons.
    pub fn cookie_autoconsent_snippet(&self, enabled: bool) -> String {
        if !enabled {
            return String::new();
        }
        r#"(function(){
  if (window.__velaCompatMode || window.__velaCookieRejectInstalled) return;
  window.__velaCookieRejectInstalled = true;
  const selectors = [
    '#onetrust-reject-all-handler',
    '#CybotCookiebotDialogBodyButtonDecline',
    '#didomi-notice-disagree-button',
    '.qc-cmp2-summary-buttons button[mode="secondary"]',
    '.cm-btn-decline',
    'button.js-reject-cookies',
    '[data-testid="reject-all-button"]',
    'button[aria-label*="reject all" i]',
    'button[aria-label*="decline all" i]'
  ];
  const tryReject = () => {
    if (window.__velaCompatMode) return true;
    for (const sel of selectors) {
      const el = document.querySelector(sel);
      if (el && el.offsetParent !== null) {
        try { el.click(); return true; } catch {}
      }
    }
    const dialogs = document.querySelectorAll('[role="dialog"], [id*="cookie" i], [class*="cookie" i], [id*="consent" i], [class*="consent" i]');
    const re = /^(reject all|decline all|reject|decline|only necessary|necessary only|continue without accepting|deny)$/i;
    for (const dlg of dialogs) {
      if (!dlg || dlg.offsetParent === null) continue;
      for (const btn of dlg.querySelectorAll('button, [role="button"]')) {
        const txt = (btn.innerText || btn.textContent || '').trim();
        if (re.test(txt) && btn.offsetParent !== null) {
          try { btn.click(); return true; } catch {}
        }
      }
    }
    return false;
  };
  let attempts = 0;
  const run = () => {
    if (tryReject() || ++attempts >= 12) return;
    setTimeout(run, 650);
  };
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', () => setTimeout(run, 300), { once: true });
  } else {
    setTimeout(run, 300);
  }
})();"#.to_string()
    }

    pub fn site_prefs_injection_snippet(prefs: &SitePrefs) -> String {
        let mut out = String::new();
        if prefs.compat_mode {
            out.push_str("window.__velaCompatMode = true;\n");
        }
        if prefs.zoom_pct != 100 && (50..=200).contains(&prefs.zoom_pct) {
            out.push_str(&format!(
                "try {{ (document.documentElement || document.body).style.zoom = '{}%'; }} catch {{}}\n",
                prefs.zoom_pct
            ));
        }
        if !prefs.compat_mode {
            if prefs.dark_page {
                out.push_str(
                    "try { const s = document.getElementById('vela-dark-page') || document.createElement('style'); s.id = 'vela-dark-page'; s.textContent = 'html{filter:invert(0.92) hue-rotate(180deg);background:#111!important;}img,video,picture,canvas,iframe{filter:invert(1) hue-rotate(180deg)!important;}'; (document.head || document.documentElement).appendChild(s); } catch {}\n",
                );
            }
            let zaps: Vec<String> = prefs
                .zapped_selectors
                .iter()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty() && s.len() <= 240)
                .map(|s| format!("{s} {{ display: none !important; }}"))
                .collect();
            if !zaps.is_empty() {
                let css_json = serde_json::to_string(&zaps.join("\n")).unwrap_or_else(|_| "\"\"".to_string());
                out.push_str(&format!(
                    "try {{ const s = document.getElementById('vela-zaps') || document.createElement('style'); s.id = 'vela-zaps'; s.textContent = {css_json}; (document.head || document.documentElement).appendChild(s); }} catch {{}}\n"
                ));
            }
            let mut boost_parts: Vec<String> = Vec::new();
            match prefs.font_override.trim() {
                "sans" => boost_parts.push("body, p, article, main, li { font-family: system-ui, -apple-system, \"Segoe UI\", sans-serif !important; }".to_string()),
                "serif" => boost_parts.push("body, p, article, main, li { font-family: Georgia, \"Times New Roman\", serif !important; }".to_string()),
                "mono" => boost_parts.push("body, p, article, main, li, code { font-family: ui-monospace, \"Cascadia Code\", Consolas, monospace !important; }".to_string()),
                "dyslexic" => boost_parts.push("body, p, article, main, li { font-family: Verdana, Arial, sans-serif !important; letter-spacing: 0.04em !important; word-spacing: 0.12em !important; line-height: 1.75 !important; }".to_string()),
                _ => {}
            }
            match prefs.page_tint.trim() {
                "warm" => boost_parts.push("html { filter: sepia(0.18) brightness(0.97) !important; }".to_string()),
                "dim" => boost_parts.push("html { filter: brightness(0.84) contrast(0.96) !important; }".to_string()),
                "high-contrast" => boost_parts.push("html { filter: contrast(1.22) !important; }".to_string()),
                _ => {}
            }
            let custom = prefs.custom_css.trim();
            if !custom.is_empty() {
                let capped = if custom.len() > 8192 { &custom[..8192] } else { custom };
                boost_parts.push(capped.to_string());
            }
            if !boost_parts.is_empty() {
                let boost_json = serde_json::to_string(&boost_parts.join("\n")).unwrap_or_else(|_| "\"\"".to_string());
                out.push_str(&format!(
                    "try {{ const s = document.getElementById('vela-boost') || document.createElement('style'); s.id = 'vela-boost'; s.textContent = {boost_json}; (document.head || document.documentElement).appendChild(s); }} catch {{}}\n"
                ));
            } else {
                out.push_str("try { const s = document.getElementById('vela-boost'); if (s) s.remove(); } catch {}\n");
            }
        }
        out
    }

    pub fn domain_count(&self) -> usize {
        let extra = self.dynamic_domains.read().map(|g| g.len()).unwrap_or(0);
        self.domains.len() + extra
    }
}

/// Parses Adblock Plus / EasyList domain rules (`||example.com^`) and hosts-file entries
/// (`0.0.0.0 ads.example.com`) into clean lowercase hostnames.
pub fn parse_abp_filter_domains(text: &str) -> Vec<String> {
    let mut out = HashSet::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('!') || line.starts_with('#') || line.starts_with("@@") {
            continue;
        }
        let candidate = if let Some(rest) = line.strip_prefix("||") {
            rest.split(&['^', '/', '$', '*', '?'][..]).next().unwrap_or("")
        } else if let Some(rest) = line.strip_prefix("0.0.0.0 ").or_else(|| line.strip_prefix("127.0.0.1 ")) {
            rest.split('#').next().unwrap_or("").split_whitespace().next().unwrap_or("")
        } else {
            continue;
        };
        let host = candidate.trim().trim_end_matches('.').to_ascii_lowercase();
        if is_valid_filter_domain(&host) {
            out.insert(host);
        }
    }
    let mut vec: Vec<String> = out.into_iter().collect();
    vec.sort();
    vec
}

fn is_valid_filter_domain(host: &str) -> bool {
    if host.len() < 4 || host.len() > 253 || !host.contains('.') {
        return false;
    }
    if matches!(host, "localhost" | "localhost.localdomain" | "local" | "broadcasthost") {
        return false;
    }
    host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        && !host.starts_with('.')
        && !host.starts_with('-')
        && !host.ends_with('-')
}

pub fn normalize_host(raw: &str) -> String {
    let trimmed = raw.trim().to_ascii_lowercase();
    if let Ok(u) = Url::parse(&trimmed)
        && let Some(h) = u.host_str()
    {
        return h.trim_start_matches("www.").to_string();
    }
    trimmed
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .trim_start_matches("www.")
        .to_string()
}

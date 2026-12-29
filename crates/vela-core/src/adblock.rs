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

/// First line of every shield script. Platform code replaces the registered
/// document-start script carrying this marker whenever the shield state changes.
pub const SHIELD_SCRIPT_MARKER: &str = "/* __VELA_SHIELD_V2__ */";

pub struct TrackerBlocker {
    domains: HashSet<&'static str>,
    dynamic_domains: RwLock<HashSet<String>>,
    custom_domains: RwLock<HashSet<String>>,
    custom_cosmetic: RwLock<Vec<(String, String)>>,
    allowlist: RwLock<HashSet<String>>,
    blocked_by_site: RwLock<HashMap<String, Vec<String>>>,
    cached_script: RwLock<Option<String>>,
    enabled: AtomicBool,
    strict: AtomicBool,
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
            custom_domains: RwLock::new(HashSet::new()),
            custom_cosmetic: RwLock::new(Vec::new()),
            allowlist: RwLock::new(HashSet::new()),
            blocked_by_site: RwLock::new(HashMap::new()),
            cached_script: RwLock::new(None),
            enabled: AtomicBool::new(enabled),
            strict: AtomicBool::new(false),
            blocked_count: AtomicU64::new(0),
        }
    }

    pub fn load_custom_rules(&self, raw: &str) -> usize {
        let mut doms = HashSet::new();
        let mut cosmetics = Vec::new();
        for raw_line in raw.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('!') || line.starts_with('#') && !line.starts_with("##") || line.starts_with("@@") {
                continue;
            }
            if let Some((domains_part, sel)) = line.split_once("##") {
                let selector = sel.trim();
                if !selector.is_empty() && selector.len() <= 240 && !selector.contains('{') && !selector.contains('}') {
                    let dom_list = domains_part.trim();
                    if dom_list.is_empty() {
                        cosmetics.push((String::new(), selector.to_string()));
                    } else {
                        for d in dom_list.split(',') {
                            let norm = normalize_host(d);
                            if !norm.is_empty() {
                                cosmetics.push((norm, selector.to_string()));
                            }
                        }
                    }
                }
                continue;
            }
            let parsed = parse_abp_filter_domains(line);
            if !parsed.is_empty() {
                for d in parsed {
                    doms.insert(d);
                }
                continue;
            }
            let plain = normalize_host(line);
            if is_valid_filter_domain(&plain) {
                doms.insert(plain);
            }
        }
        let count = doms.len() + cosmetics.len();
        if let Ok(mut g) = self.custom_domains.write() {
            *g = doms;
        }
        if let Ok(mut g) = self.custom_cosmetic.write() {
            *g = cosmetics;
        }
        if let Ok(mut c) = self.cached_script.write() {
            *c = None;
        }
        count
    }

    pub fn cosmetic_css_for_host(&self, host: &str) -> String {
        let norm = normalize_host(host);
        let Ok(g) = self.custom_cosmetic.read() else {
            return String::new();
        };
        let mut rules = Vec::new();
        for (dom, sel) in g.iter() {
            if dom.is_empty() || norm == *dom || norm.ends_with(&format!(".{dom}")) {
                rules.push(format!("{sel} {{ display: none !important; }}"));
            }
        }
        rules.join("\n")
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
                    let is_easylist_file = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.eq_ignore_ascii_case("easylist_domains.txt"));
                    if is_easylist_file && !text.starts_with("! vela-filters-v2") {
                        // Drop poisoned v0.3.3 filter file that converted path rules
                        // (e.g. ||wikipedia.org/beacon/) into whole-domain blocks.
                        let _ = std::fs::remove_file(&p);
                        continue;
                    }
                    for d in parse_abp_filter_domains(&text) {
                        parsed_all.insert(d);
                    }
                }
            }
        }
        if let Ok(mut g) = self.dynamic_domains.write() {
            *g = parsed_all;
        }
        if let Ok(mut c) = self.cached_script.write() {
            *c = None;
        }
        self.domain_count()
    }

    pub fn update_filter_lists(filters_dir: &Path) -> Result<usize, String> {
        Self::update_filter_lists_with_extras(filters_dir, &[])
    }

    pub fn update_filter_lists_with_extras(filters_dir: &Path, extra_urls: &[String]) -> Result<usize, String> {
        std::fs::create_dir_all(filters_dir).map_err(|e| e.to_string())?;
        let tmp_path = filters_dir.join("easylist_domains.tmp");
        let dst_path = filters_dir.join("easylist_domains.txt");
        let mut urls: Vec<String> = vec![
            "https://pgl.yoyo.org/adservers/serverlist.php?hostformat=hosts&showintro=0&mimetype=plaintext".to_string(),
            "https://easylist.to/easylist/easylist.txt".to_string(),
            "https://easylist.to/easylist/easyprivacy.txt".to_string(),
        ];
        for extra in extra_urls {
            let trimmed = extra.trim();
            if trimmed.starts_with("https://") && !urls.iter().any(|u| u == trimmed) {
                urls.push(trimmed.to_string());
            }
        }
        let mut merged = HashSet::new();
        let mut last_err = "Failed downloading filter lists".to_string();
        for u in &urls {
            let status = Command::new("curl")
                .args([
                    "-fsSL",
                    "--max-time",
                    "20",
                    "--max-filesize",
                    "12000000",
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
                if !domains.is_empty() {
                    for d in domains {
                        merged.insert(d);
                    }
                } else {
                    last_err = format!("Filter list from {u} contained no valid domains");
                }
            } else {
                last_err = format!("curl failed for {u}");
            }
        }
        let _ = std::fs::remove_file(&tmp_path);
        if merged.len() > 100 {
            let mut sorted: Vec<String> = merged.into_iter().collect();
            sorted.sort();
            let mut normalized = String::with_capacity(sorted.len() * 20 + 24);
            normalized.push_str("! vela-filters-v2\n");
            for d in &sorted {
                normalized.push_str("||");
                normalized.push_str(d);
                normalized.push_str("^\n");
            }
            std::fs::write(&dst_path, normalized).map_err(|e| e.to_string())?;
            return Ok(sorted.len());
        }
        Err(last_err)
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn is_strict(&self) -> bool {
        self.strict.load(Ordering::Relaxed)
    }

    pub fn set_strict(&self, strict: bool) {
        self.strict.store(strict, Ordering::Relaxed);
        if let Ok(mut c) = self.cached_script.write() {
            *c = None;
        }
    }

    pub fn record_js_block(&self, page_host: &str, tracker_host: &str) {
        self.blocked_count.fetch_add(1, Ordering::Relaxed);
        self.record_blocked_for_site(page_host, tracker_host);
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
        let cust_guard = self.custom_domains.read().ok();
        let mut cur = norm.as_str();
        loop {
            if self.domains.contains(cur)
                || cust_guard.as_ref().is_some_and(|g| g.contains(cur))
                || dyn_guard.as_ref().is_some_and(|g| g.contains(cur))
            {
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
        if self.is_strict()
            && let Some(pu) = page_url
            && is_third_party_tracker(&parsed, &norm, pu)
        {
            self.blocked_count.fetch_add(1, Ordering::Relaxed);
            self.record_blocked_for_site(pu, &norm);
            return true;
        }
        false
    }

    /// Document-start shield script for the given state, tagged with [`SHIELD_SCRIPT_MARKER`]
    /// so platforms can find and replace it. An inactive shield gets the bare marker: no
    /// hooks, no globals and no storage, so there is nothing for a page to read or forge.
    pub fn shield_script_for_state(&self, shield_active: bool) -> String {
        self.shield_script_with_context(shield_active, &[], None)
    }

    /// Same as [`Self::shield_script_for_state`], with page context baked into the closure:
    /// - `exact_paused_hosts` (for example compat-mode hosts) and the allowlist (matched with
    ///   parent domains) are checked against `location.hostname` before any hook is
    ///   installed, so a script left over from a previous page never blocks on a paused host.
    /// - `cosmetic` is `(host, css)`; the CSS is applied only when the document host is `host`.
    ///
    /// All state lives in closure constants; nothing is read from or written to the page.
    pub fn shield_script_with_context(
        &self,
        shield_active: bool,
        exact_paused_hosts: &[String],
        cosmetic: Option<(&str, &str)>,
    ) -> String {
        if !shield_active {
            return format!("{SHIELD_SCRIPT_MARKER}\n");
        }
        let tree_json = serde_json::to_string(&self.allowlist()).unwrap_or_else(|_| "[]".to_string());
        let mut exact: Vec<String> = exact_paused_hosts
            .iter()
            .map(|h| normalize_host(h))
            .filter(|h| !h.is_empty())
            .collect();
        exact.sort();
        exact.dedup();
        let exact_json = serde_json::to_string(&exact).unwrap_or_else(|_| "[]".to_string());
        let cosmetic_js = match cosmetic {
            Some((host, css)) if !css.is_empty() => {
                let host_json = serde_json::to_string(&normalize_host(host)).unwrap_or_else(|_| "\"\"".to_string());
                let css_json = serde_json::to_string(css).unwrap_or_else(|_| "\"\"".to_string());
                format!(
                    "  if (docHost === {host_json}) {{\n    try {{ const cs = document.getElementById('vela-cosmetic') || document.createElement('style'); cs.id = 'vela-cosmetic'; cs.textContent = {css_json}; (document.head || document.documentElement).appendChild(cs); }} catch {{}}\n  }}\n"
                )
            }
            _ => String::new(),
        };
        format!(
            "{SHIELD_SCRIPT_MARKER}\n(function(){{\n  const pausedTree = new Set({tree_json});\n  const pausedExact = new Set({exact_json});\n  const docHost = String(location.hostname || '').toLowerCase().replace(/^www\\./, '');\n  if (pausedExact.has(docHost)) return;\n  for (let cur = docHost; cur; ) {{\n    if (pausedTree.has(cur)) return;\n    const dot = cur.indexOf('.');\n    if (dot < 0) break;\n    cur = cur.slice(dot + 1);\n  }}\n{}\n{cosmetic_js}}})();\n",
            self.block_script_snippet()
        )
    }

    /// Request-interception hooks (fetch, XHR, sendBeacon, script/iframe src) wrapped in a
    /// private IIFE closure. Only ever injected while the shield is active.
    pub fn block_script_snippet(&self) -> String {
        if let Ok(c) = self.cached_script.read()
            && let Some(ref existing) = *c
        {
            return existing.clone();
        }
        let mut seen: HashSet<String> = HashSet::with_capacity(BLOCKED_DOMAINS.len() + 4000);
        let mut list: Vec<String> = Vec::with_capacity(BLOCKED_DOMAINS.len() + 4000);
        for &d in BLOCKED_DOMAINS {
            let owned = d.to_string();
            if seen.insert(owned.clone()) {
                list.push(owned);
            }
        }
        if let Ok(g) = self.custom_domains.read() {
            let mut cust: Vec<&String> = g.iter().collect();
            cust.sort();
            for d in cust {
                if seen.insert(d.clone()) {
                    list.push(d.clone());
                }
            }
        }
        if let Ok(g) = self.dynamic_domains.read() {
            let mut dyns: Vec<&String> = g.iter().collect();
            dyns.sort();
            let mut dyn_added = 0usize;
            for d in dyns {
                if dyn_added >= 4000 {
                    break;
                }
                if seen.insert(d.clone()) {
                    list.push(d.clone());
                    dyn_added += 1;
                }
            }
        }
        let json = serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_string());
        let strict_js = if self.is_strict() { "true" } else { "false" };
        let built = format!(
            r#"(function(){{
  // Private closure: no globals, no storage. Pages cannot read, detect or forge shield
  // state. Vela registers this script only while the shield is active for the page.
  const blockedXhr = new WeakSet();
  const blocked = new Set({json});
  const strict = {strict_js};
  const strictSub = /^(analytics|metrics|telemetry|pixel|track|tracker|beacon|events|stats|collect|ads)\./;
  const strictPath = /\/(collect|beacon|pixel|telemetry|analytics\.js|gtag\/)/i;
  const rootOf = (h) => {{
    const p = h.split('.');
    return p.length >= 2 ? p.slice(-2).join('.') : h;
  }};
  const match = (u) => {{
    try {{
      const parsed = new URL(u, location.href);
      if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') return false;
      const host = parsed.hostname.toLowerCase();
      let cur = host;
      while (true) {{
        if (blocked.has(cur)) return true;
        const dot = cur.indexOf('.');
        if (dot < 0) break;
        cur = cur.slice(dot + 1);
      }}
      if (strict && host && location.hostname && rootOf(host) !== rootOf(location.hostname.toLowerCase())) {{
        if (strictSub.test(host) || strictPath.test(parsed.pathname)) return true;
      }}
      return false;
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
      if (match(url)) {{ report(url); return Promise.resolve(new Response('', {{ status: 204, statusText: 'No Content' }})); }}
      return origFetch.call(this, input, init);
    }};
  }}
  if (window.XMLHttpRequest && XMLHttpRequest.prototype) {{
    const origOpen = XMLHttpRequest.prototype.open;
    const origSend = XMLHttpRequest.prototype.send;
    XMLHttpRequest.prototype.open = function(method, url, ...rest) {{
      if (match(String(url))) {{
        report(String(url));
        blockedXhr.add(this);
        return origOpen.call(this, method, 'about:blank', ...rest);
      }}
      blockedXhr.delete(this);
      return origOpen.call(this, method, url, ...rest);
    }};
    XMLHttpRequest.prototype.send = function(...args) {{
      if (blockedXhr.has(this)) {{
        this.dispatchEvent(new Event('error'));
        return;
      }}
      return origSend.apply(this, args);
    }};
  }}
  if (navigator.sendBeacon) {{
    const origBeacon = navigator.sendBeacon.bind(navigator);
    navigator.sendBeacon = (url, data) => {{
      if (match(String(url))) {{ report(String(url)); return true; }}
      return origBeacon(url, data);
    }};
  }}
  const guardSrc = (proto) => {{
    if (!proto) return;
    const desc = Object.getOwnPropertyDescriptor(proto, 'src');
    if (desc && desc.set && desc.configurable) {{
      Object.defineProperty(proto, 'src', {{
        configurable: true,
        enumerable: desc.enumerable,
        get() {{ return desc.get ? desc.get.call(this) : ''; }},
        set(val) {{
          if (val && match(String(val))) {{
            report(String(val));
            return;
          }}
          desc.set.call(this, val);
        }}
      }});
    }}
  }};
  try {{ guardSrc(window.HTMLScriptElement && HTMLScriptElement.prototype); }} catch {{}}
  try {{ guardSrc(window.HTMLIFrameElement && HTMLIFrameElement.prototype); }} catch {{}}
  const origSetAttr = Element.prototype.setAttribute;
  Element.prototype.setAttribute = function(name, value) {{
    if (typeof name === 'string' && name.toLowerCase() === 'src' && (this.tagName === 'SCRIPT' || this.tagName === 'IFRAME') && value && match(String(value))) {{
      report(String(value));
      return;
    }}
    return origSetAttr.call(this, name, value);
  }};
}})();"#,
        );
        if let Ok(mut c) = self.cached_script.write() {
            *c = Some(built.clone());
        }
        built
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
        let custom = self.custom_domains.read().map(|g| g.len()).unwrap_or(0);
        let cosmetic = self.custom_cosmetic.read().map(|g| g.len()).unwrap_or(0);
        self.domains.len() + extra + custom + cosmetic
    }

    /// Exports deduplicated pure-domain blocking rules as WebKit Content Blocker JSON chunks
    /// (`WKContentRuleListStore`). Built-in and custom domains are placed first so chunk 0
    /// always covers major ad and tracker networks.
    pub fn export_wk_content_rule_list_chunks(
        &self,
        chunk_size: usize,
        strict: bool,
    ) -> Vec<(String, usize)> {
        let cap = chunk_size.max(100);
        let mut seen: HashSet<String> = HashSet::new();
        let mut ordered: Vec<String> = Vec::new();
        for &d in BLOCKED_DOMAINS {
            let norm = normalize_host(d);
            if is_valid_filter_domain(&norm) && seen.insert(norm.clone()) {
                ordered.push(norm);
            }
        }
        if let Ok(g) = self.custom_domains.read() {
            let mut cust: Vec<&String> = g.iter().collect();
            cust.sort();
            for d in cust {
                if is_valid_filter_domain(d) && seen.insert(d.clone()) {
                    ordered.push(d.clone());
                }
            }
        }
        if let Ok(g) = self.dynamic_domains.read() {
            let mut dyns: Vec<&String> = g.iter().collect();
            dyns.sort();
            for d in dyns {
                if is_valid_filter_domain(d) && seen.insert(d.clone()) {
                    ordered.push(d.clone());
                }
            }
        }

        let mut chunks = Vec::new();
        let mut i = 0usize;
        while i < ordered.len() {
            let end = (i + cap).min(ordered.len());
            let mut arr = String::with_capacity((end - i) * 110 + 512);
            arr.push('[');
            let mut count = 0usize;
            for dom in &ordered[i..end] {
                if count > 0 {
                    arr.push(',');
                }
                let esc = dom.replace('.', "\\\\.");
                arr.push_str("{\"trigger\":{\"url-filter\":\"^https?://([^/]+\\\\.)?");
                arr.push_str(&esc);
                arr.push_str("[:/]\",\"load-type\":[\"third-party\"]},\"action\":{\"type\":\"block\"}}");
                count += 1;
            }
            if i == 0 && strict {
                if count > 0 {
                    arr.push(',');
                }
                arr.push_str("{\"trigger\":{\"url-filter\":\"^https?://(analytics|metrics|telemetry|pixel|track|tracker|beacon|events|stats|collect|ads)\\\\.\",\"load-type\":[\"third-party\"]},\"action\":{\"type\":\"block\"}}");
                arr.push(',');
                arr.push_str("{\"trigger\":{\"url-filter\":\"/(collect|beacon|pixel|telemetry|analytics\\\\.js|gtag/)\",\"load-type\":[\"third-party\"]},\"action\":{\"type\":\"block\"}}");
                count += 2;
            }
            arr.push(']');
            chunks.push((arr, count));
            i = end;
        }
        chunks
    }
}

/// Converts a `mailto:` URI into a webmail compose URL for supported providers.
/// Returns `None` for `"system"` or invalid URLs so the OS handler runs instead.
pub fn build_mailto_web_url(handler: &str, mailto_url: &str) -> Option<String> {
    let trimmed = mailto_url.trim();
    if handler == "system" || !trimmed.to_ascii_lowercase().starts_with("mailto:") {
        return None;
    }
    let rest = &trimmed[7..];
    let (to_part, query_part) = rest.split_once('?').unwrap_or((rest, ""));
    let mut subject = String::new();
    let mut body = String::new();
    let mut cc = String::new();
    let mut bcc = String::new();
    if !query_part.is_empty()
        && let Ok(parsed) = Url::parse(&format!("https://x.invalid/?{query_part}"))
    {
        for (k, v) in parsed.query_pairs() {
            match k.to_ascii_lowercase().as_str() {
                "subject" => subject = v.into_owned(),
                "body" => body = v.into_owned(),
                "cc" => cc = v.into_owned(),
                "bcc" => bcc = v.into_owned(),
                _ => {}
            }
        }
    }
    let enc = |s: &str| -> String {
        s.bytes()
            .flat_map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => vec![b as char],
                b' ' => vec!['+'],
                _ => format!("%{b:02X}").chars().collect(),
            })
            .collect()
    };
    let to_clean = to_part.trim();
    match handler {
        "gmail" => Some(format!(
            "https://mail.google.com/mail/?view=cm&fs=1&to={}&su={}&body={}&cc={}&bcc={}",
            enc(to_clean), enc(&subject), enc(&body), enc(&cc), enc(&bcc)
        )),
        "outlook" => Some(format!(
            "https://outlook.office.com/mail/deeplink/compose?to={}&subject={}&body={}&cc={}&bcc={}",
            enc(to_clean), enc(&subject), enc(&body), enc(&cc), enc(&bcc)
        )),
        "fastmail" => Some(format!(
            "https://app.fastmail.com/mail/compose?to={}&subject={}&body={}&cc={}&bcc={}",
            enc(to_clean), enc(&subject), enc(&body), enc(&cc), enc(&bcc)
        )),
        "proton" => Some(format!(
            "https://mail.proton.me/u/0/inbox#compose?to={}&subject={}&body={}",
            enc(to_clean), enc(&subject), enc(&body)
        )),
        _ => None,
    }
}

/// Returns `true` only when a navigation URL represents a committable main-frame document.
/// Rejects blank/subframe pseudo-URLs (`about:srcdoc`, `javascript:`, or `about:blank` over HTTP/HTTPS).
pub fn is_committable_main_frame_url(prev_url: &str, next_url: &str) -> bool {
    let next = next_url.trim();
    if next.is_empty() {
        return false;
    }
    let next_lower = next.to_ascii_lowercase();
    if next_lower.starts_with("about:srcdoc") || next_lower.starts_with("javascript:") {
        return false;
    }
    let prev_is_http = {
        let p = prev_url.trim().to_ascii_lowercase();
        p.starts_with("http://") || p.starts_with("https://")
    };
    !(prev_is_http && next_lower == "about:blank")
}

/// Parses Adblock Plus / EasyList PURE whole-domain rules (`||example.com^`) and hosts-file entries
/// (`0.0.0.0 ads.example.com`) into clean lowercase hostnames.
///
/// Path-scoped, wildcard, query, or modifier-restricted rules such as `||wikipedia.org/beacon/`
/// or `||github.com/_private/browser/stats` are intentionally rejected so they can never be
/// widened into whole-domain blocks.
pub fn parse_abp_filter_domains(text: &str) -> Vec<String> {
    const REJECT_OPTS: &[&str] = &[
        "domain=",
        "csp=",
        "redirect=",
        "removeparam=",
        "badfilter",
        "popup",
        "document",
        "generichide",
        "elemhide",
    ];
    let mut out = HashSet::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('!') || line.starts_with('#') || line.starts_with("@@") {
            continue;
        }
        let candidate = if let Some(rest) = line.strip_prefix("||") {
            let (rule_part, opts_part) = rest.split_once('$').unwrap_or((rest, ""));
            let opts_lower = opts_part.to_ascii_lowercase();
            if REJECT_OPTS.iter().any(|bad| opts_lower.contains(bad)) {
                continue;
            }
            if rule_part.contains(['/', '*', '?', '=', ':']) {
                continue;
            }
            let Some(domain_only) = rule_part.strip_suffix('^') else {
                continue;
            };
            domain_only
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

fn registrable_root(host: &str) -> String {
    let parts: Vec<&str> = host.split('.').collect();
    if parts.len() >= 2 {
        format!("{}.{}", parts[parts.len() - 2], parts[parts.len() - 1])
    } else {
        host.to_string()
    }
}

fn is_third_party_tracker(parsed: &Url, req_host: &str, page_url: &str) -> bool {
    let page_host = normalize_host(page_url);
    if req_host.is_empty() || page_host.is_empty() {
        return false;
    }
    if registrable_root(req_host) == registrable_root(&page_host) {
        return false;
    }
    const SUB_PREFIXES: &[&str] = &[
        "analytics.", "metrics.", "telemetry.", "pixel.", "track.",
        "tracker.", "beacon.", "events.", "stats.", "collect.", "ads.",
    ];
    if SUB_PREFIXES.iter().any(|p| req_host.starts_with(p)) {
        return true;
    }
    let path = parsed.path().to_ascii_lowercase();
    const PATH_TOKENS: &[&str] = &[
        "/collect", "/beacon", "/pixel", "/telemetry", "/analytics.js", "/gtag/",
    ];
    PATH_TOKENS.iter().any(|t| path.contains(t))
}

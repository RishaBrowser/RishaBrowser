//! Decides what a page may load, and hides what is left of its ads.
//! Ads and trackers are two engines on purpose: a site can be allowed to show ads,
//! but tracking protection has no per-site switch at all, only the one in the settings.

use adblock::{
    Engine, FilterSet,
    lists::ParseOptions,
    request::Request,
    resources::{PermissionMask, Resource},
};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use serde_json::{Value, json};
use std::collections::HashSet;

const SOURCES: &str = include_str!("../lists/sources.txt");
const CONTENT_JS: &str = include_str!("content.js");
const PIXEL: &[u8] = b"GIF89a\x01\0\x01\0\x80\0\0\0\0\0\0\0\0!\xf9\x04\x01\0\0\0\0,\0\0\0\0\x01\0\x01\0\0\x02\x02D\x01\0;";

pub struct Shield {
    ads: Engine,
    trackers: Engine,
    pub ads_on: bool,
    pub trackers_on: bool,
    /// Hosts that may show ads.
    pub allowed: HashSet<String>,
}

#[derive(Debug, PartialEq)]
pub enum Verdict {
    Allow,
    /// The same address without its tracking parameters.
    Rewrite(String),
    /// Answered with a harmless stand-in, so the page sees a normal successful load.
    Stub { mime: String, body: Vec<u8>, tracker: bool },
}

/// What a page needs injected, and what its later questions about generic rules depend on.
pub struct PageRules {
    pub script: String,
    #[cfg_attr(not(windows), allow(dead_code))] // WebKit has these rules in its own lists
    pub generic: bool,
    #[cfg_attr(not(windows), allow(dead_code))]
    pub exceptions: HashSet<String>,
}

impl Shield {
    pub fn new(ads: &[u8], trackers: &[u8], resources: &str) -> Result<Self, String> {
        let load = |data: &[u8]| {
            let mut engine = Engine::new_with_filter_set(FilterSet::new(false));
            engine.deserialize(data).map_err(|e| format!("{e:?}"))?;
            Ok::<_, String>(engine)
        };
        Self::with_engines(load(ads)?, load(trackers)?, resources)
    }

    fn with_engines(mut ads: Engine, mut trackers: Engine, resources: &str) -> Result<Self, String> {
        let resources: Vec<Resource> = serde_json::from_str(resources).map_err(|e| e.to_string())?;
        ads.use_resources(resources.clone());
        trackers.use_resources(resources);
        Ok(Self { ads, trackers, ads_on: true, trackers_on: true, allowed: HashSet::new() })
    }

    /// Swaps in newer lists and keeps the user's choices.
    pub fn take_lists(&mut self, fresh: Shield) {
        (self.ads, self.trackers) = (fresh.ads, fresh.trackers);
    }

    pub fn blocks_ads_on(&self, page: &str) -> bool {
        self.ads_on && !crate::store::host(page).is_some_and(|h| self.allowed.contains(&h))
    }

    /// `kind` is a request type as filter lists name them: script, image, xhr, sub_frame, document...
    pub fn check(&self, url: &str, page: &str, kind: &str) -> Verdict {
        let Ok(request) = Request::new(url, page, kind, "get") else {
            return Verdict::Allow;
        };
        // Exceptions are always collected: uBlock's fixes for EasyPrivacy live in the ads engine.
        let ads = self.ads.check_network_request_subset(&request, false, true);
        let trackers = self.trackers.check_network_request_subset(&request, false, true);
        let ad = self.blocks_ads_on(page) && ads.filter.is_some();
        let tracker = self.trackers_on && trackers.filter.is_some();
        let important = ad && ads.important || tracker && trackers.important;
        let excepted = ads.exception.is_some() || trackers.exception.is_some();

        // Plain domain rules also match a page the user opens on purpose, which must stay possible.
        if kind != "document" && (important || (ad || tracker) && !excepted) {
            let redirect = ads.redirect.or(trackers.redirect);
            let (mime, body) = redirect.as_deref().and_then(decode).unwrap_or_else(|| stub(kind));
            return Verdict::Stub { mime, body, tracker: tracker && !ad };
        }
        match trackers.rewritten_url.or(ads.rewritten_url) {
            Some(url) if self.trackers_on => Verdict::Rewrite(url),
            _ => Verdict::Allow,
        }
    }

    /// Everything to inject into the document at `url`, which is shown inside `page`.
    pub fn page_rules(&self, url: &str, page: &str) -> PageRules {
        let ads_on = self.blocks_ads_on(page);
        let (mut css, mut procedural, mut scripts) = (vec![], vec![], String::new());
        let (mut exceptions, mut generic) = (HashSet::new(), ads_on);
        for (engine, on) in [(&self.ads, ads_on), (&self.trackers, self.trackers_on)] {
            if !on {
                continue;
            }
            let found = engine.url_cosmetic_resources(url);
            css.extend(found.hide_selectors.iter().map(|s| format!("{s}{{display:none!important}}")));
            procedural.extend(found.procedural_actions.iter().filter_map(|p| serde_json::from_str::<Value>(p).ok()));
            // Each engine declares its own helpers, so each gets its own scope.
            if !found.injected_script.is_empty() {
                scripts += &format!("(() => {{ const scriptletGlobals = {{}};\n{}\n}})();\n", found.injected_script);
            }
            exceptions.extend(found.exceptions);
            generic &= !found.generichide;
        }
        let rules = json!({
            "host": crate::store::host(url).unwrap_or_default(),
            "css": css, "procedural": procedural, "generic": generic, "gpc": self.trackers_on,
        });
        let script = format!("({CONTENT_JS})({rules}, () => {{ {scripts} }});");
        PageRules { script, generic, exceptions }
    }

    /// Rules for class names and ids seen on a page. Bait elements that sites plant to detect blockers
    /// are empty or parked off-screen, so those are left visible.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn generic_css(&self, rules: &PageRules, classes: &[String], ids: &[String]) -> Vec<String> {
        if !rules.generic {
            return vec![];
        }
        self.ads
            .hidden_class_id_selectors(classes, ids, &rules.exceptions)
            .iter()
            .map(|s| format!(":is({s}):not(:empty,[style*=\"-99\"],[style*=\"-100\"]){{display:none!important}}"))
            .collect()
    }
}

fn decode(data_url: &str) -> Option<(String, Vec<u8>)> {
    let (mime, body) = data_url.strip_prefix("data:")?.split_once(";base64,")?;
    Some((mime.into(), BASE64_STANDARD.decode(body).ok()?))
}

fn stub(kind: &str) -> (String, Vec<u8>) {
    let (mime, body): (_, &[u8]) = match kind {
        "script" => ("application/javascript", b""),
        "image" => ("image/gif", PIXEL),
        "stylesheet" => ("text/css", b""),
        "sub_frame" => ("text/html", b""),
        _ => ("text/plain", b""),
    };
    (mime.into(), body.into())
}

/// Compiled lists by file name.
pub type Files = Vec<(&'static str, Vec<u8>)>;

/// Downloads every list through `get` and compiles them for [`Shield::new`]. WebKit does its own blocking
/// and gets the same lists as JSON rules.
pub fn build(get: impl Fn(&str) -> Result<String, String>, webkit: bool) -> Result<Files, String> {
    let mut groups = [vec![], vec![]];
    for line in SOURCES.lines() {
        let [group, _, url] = line.split(' ').collect::<Vec<_>>()[..] else { continue };
        // Only uBlock's own lists may use the powerful "trusted" scriptlets.
        let trusted = url.starts_with("https://ublockorigin.github.io/");
        groups[(group == "trackers") as usize].push((load(url, &get, 0)?, trusted));
    }
    let [ads, trackers] = groups;
    let mut files = vec![];
    if webkit {
        files.push(("ads.json", webkit_rules(&ads)?));
        files.push(("trackers.json", webkit_rules(&trackers)?));
    }
    files.push(("ads.dat", compile(ads).serialize()));
    files.push(("trackers.dat", compile(trackers).serialize()));
    Ok(files)
}

fn webkit_rules(lists: &[(String, bool)]) -> Result<Vec<u8>, String> {
    // Only sets made for debugging keep the original rules, which the conversion needs.
    let mut set = FilterSet::new(true);
    for (text, _) in lists {
        set.add_filter_list(text.clone(), ParseOptions::default());
    }
    let (mut rules, _) = set.into_content_blocking().map_err(|_| "conversion failed")?;
    // WebKit refuses a list with more rules than this. Exceptions come last and have to stay.
    let extra = rules.len().saturating_sub(150_000);
    rules.drain(..extra);
    serde_json::to_vec(&rules).map_err(|e| e.to_string())
}

fn load(url: &str, get: &impl Fn(&str) -> Result<String, String>, depth: u8) -> Result<String, String> {
    let text = get(url)?;
    // A login page or an empty answer must never replace a working list.
    if text.len() < 200 || text.trim_start().starts_with('<') {
        return Err(format!("{url} is not a filter list"));
    }
    let mut out = String::with_capacity(text.len());
    for line in applicable(&text) {
        match line.strip_prefix("!#include ") {
            Some(name) if depth < 3 => {
                let (folder, _) = url.rsplit_once('/').unwrap_or_default();
                out += &load(&format!("{folder}/{}", name.trim()), get, depth + 1)?;
            }
            _ => out += line,
        }
        out.push('\n');
    }
    Ok(out)
}

/// Drops the parts of a uBlock list that are meant for other browsers (`!#if` blocks).
fn applicable(text: &str) -> impl Iterator<Item = &str> {
    let known = |name: &str| matches!(name, "ext_ublock" | "env_chromium" | "true");
    let holds = move |condition: &str| {
        condition.split("||").any(|part| {
            part.split("&&").all(|term| {
                let term = term.trim().trim_matches(['(', ')']);
                term.strip_prefix('!').map_or_else(|| known(term), |t| !known(t))
            })
        })
    };
    let mut open: Vec<bool> = vec![];
    text.lines().filter(move |line| {
        if let Some(condition) = line.strip_prefix("!#if ") {
            open.push(holds(condition));
        } else if line.starts_with("!#else") {
            open.last_mut().map(|on| *on = !*on);
        } else if line.starts_with("!#endif") {
            open.pop();
        } else {
            return open.iter().all(|on| *on);
        }
        false
    })
}

fn compile(lists: Vec<(String, bool)>) -> Engine {
    let mut set = FilterSet::new(false);
    for (text, trusted) in lists {
        let permissions = PermissionMask::from_bits(trusted as u8);
        set.add_filter_list(text, ParseOptions { permissions, ..Default::default() });
    }
    Engine::new_with_filter_set(set)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "https://news.test/";

    fn shield(ads: &str, trackers: &str) -> Shield {
        let js = |code: &str| BASE64_STANDARD.encode(code);
        let resources = json!([
            {"name": "noop.js", "aliases": ["noopjs"], "kind": {"mime": "application/javascript"}, "content": js("(function(){})()")},
            {"name": "set-constant.js", "aliases": ["set.js"], "kind": {"mime": "application/javascript"}, "content": js("function setConstant(a, b) {}")},
            {"name": "trusted-x.js", "aliases": [], "kind": {"mime": "application/javascript"}, "content": js("function trustedX(a) {}"), "permission": 1},
        ]);
        let one = |text: &str, trusted| compile(vec![(text.into(), trusted)]);
        Shield::with_engines(one(ads, true), one(trackers, false), &resources.to_string()).unwrap()
    }

    fn blocked(verdict: Verdict) -> bool {
        matches!(verdict, Verdict::Stub { .. })
    }

    #[test]
    fn allowing_ads_on_a_site_keeps_trackers_blocked() {
        let mut s = shield("||ads.test^", "||spy.test^");
        let ad = |s: &Shield| blocked(s.check("https://ads.test/a.js", PAGE, "script"));
        let spy = |s: &Shield| blocked(s.check("https://spy.test/t.js", PAGE, "script"));
        assert!(ad(&s) && spy(&s));
        s.allowed.insert("news.test".into());
        assert!(!ad(&s) && spy(&s));
        s.ads_on = false;
        s.allowed.clear();
        assert!(!ad(&s) && spy(&s));
        s.trackers_on = false;
        assert!(!spy(&s));
    }

    #[test]
    fn blocked_requests_look_like_successful_ones() {
        let s = shield("||ads.test^$script,redirect=noopjs\n||pix.test^", "");
        let Verdict::Stub { mime, body, .. } = s.check("https://ads.test/a.js", PAGE, "script") else { panic!() };
        assert_eq!((mime.as_str(), &body[..]), ("application/javascript", &b"(function(){})()"[..]));
        let Verdict::Stub { mime, body, .. } = s.check("https://pix.test/p.png", PAGE, "image") else { panic!() };
        assert_eq!((mime.as_str(), &body[..]), ("image/gif", PIXEL));
    }

    #[test]
    fn fixes_in_one_list_apply_to_the_other() {
        let s = shield("@@||spy.test/needed.js", "||spy.test^");
        assert!(!blocked(s.check("https://spy.test/needed.js", PAGE, "script")));
        assert!(blocked(s.check("https://spy.test/other.js", PAGE, "script")));
    }

    #[test]
    fn opening_a_listed_site_yourself_still_works() {
        let s = shield("||ads.test^", "");
        assert!(!blocked(s.check("https://ads.test/", "https://ads.test/", "document")));
        assert!(blocked(s.check("https://ads.test/", PAGE, "sub_frame")));
    }

    #[test]
    fn tracking_parameters_are_removed() {
        let s = shield("", "*$removeparam=utm_source");
        let clean = s.check("https://news.test/a?id=1&utm_source=x", PAGE, "document");
        assert_eq!(clean, Verdict::Rewrite("https://news.test/a?id=1".into()));
    }

    #[test]
    fn scriptlets_run_and_trusted_ones_only_for_trusted_lists() {
        let ads = "news.test##+js(set, adblock, false)\nnews.test##+js(trusted-x, 1)\nnews.test##.box:has-text(Ad)";
        let script = shield(ads, "news.test##+js(trusted-x, 2)").page_rules(PAGE, PAGE).script;
        assert!(script.contains(r#"setConstant("adblock", "false")"#));
        assert!(script.contains(r#"trustedX("1")"#) && !script.contains(r#"trustedX("2")"#));
        assert!(script.contains(r#""type":"has-text""#));
    }

    #[test]
    fn generic_rules_spare_bait_elements() {
        let s = shield("##.ad-box\nnews.test#@#.ok-ad\n##.ok-ad", "");
        let css = s.generic_css(&s.page_rules(PAGE, PAGE), &["ad-box".into(), "ok-ad".into()], &[]);
        assert_eq!(css.len(), 1);
        assert!(css[0].starts_with(":is(.ad-box):not(:empty,"));
    }

    #[test]
    fn lists_for_other_browsers_are_dropped_and_parts_are_joined() {
        let pad = "! ".repeat(120);
        let main = format!("{pad}\na\n!#if env_firefox\nb\n!#else\nc\n!#endif\n!#if !env_mobile && ext_ublock\nd\n!#endif\n!#include part.txt");
        let part = format!("{pad}\ne");
        let get = |url: &str| match url {
            "https://x.test/f/main.txt" => Ok(main.clone()),
            "https://x.test/f/part.txt" => Ok(part.clone()),
            _ => Err(url.to_string()),
        };
        let text = load("https://x.test/f/main.txt", &get, 0).unwrap();
        assert_eq!(text.lines().filter(|l| l.len() == 1).collect::<String>(), "acde");
        assert!(load("https://x.test/portal", &|_| Ok(format!("<html>{pad}")), 0).is_err());
    }

    #[test]
    fn baked_lists_work_on_real_addresses() {
        let read = |f: &str| std::fs::read(format!("lists/{f}")).unwrap();
        let started = std::time::Instant::now();
        let s = Shield::new(&read("ads.dat"), &read("trackers.dat"), &String::from_utf8(read("resources.json")).unwrap()).unwrap();
        println!("load {:?}", started.elapsed());
        let all = [
            ("https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js", "script", true),
            ("https://securepubads.g.doubleclick.net/tag/js/gpt.js", "script", true),
            ("https://www.google-analytics.com/analytics.js", "script", true),
            ("https://www.googletagmanager.com/gtm.js?id=GTM-X", "script", true),
            ("https://connect.facebook.net/en_US/fbevents.js", "script", true),
            ("https://static.hotjar.com/c/hotjar-1.js", "script", true),
            ("https://news.test/app.js", "script", false),
            ("https://cdn.jsdelivr.net/npm/vue@3/dist/vue.global.js", "script", false),
            ("https://fonts.googleapis.com/css2?family=Cairo", "stylesheet", false),
        ];
        for (url, kind, expected) in all {
            let started = std::time::Instant::now();
            let verdict = s.check(url, PAGE, kind);
            let size = if let Verdict::Stub { body, .. } = &verdict { body.len() } else { 0 };
            println!("{:>8?} blocked={} stand-in {size} bytes {url}", started.elapsed(), blocked(verdict));
            assert_eq!(blocked(s.check(url, PAGE, kind)), expected, "{url}");
        }
        for url in ["https://www.youtube.com/watch?v=x", "https://news.test/", "https://www.aljazeera.net/"] {
            let started = std::time::Instant::now();
            let rules = s.page_rules(url, url);
            println!("{:>8?} page script {} KB, {} hide rules {url}", started.elapsed(), rules.script.len() / 1024, rules.script.matches("{display:none!important}").count());
        }
        assert!(s.page_rules("https://www.youtube.com/", "https://www.youtube.com/").script.contains("scriptletGlobals"));
        let clean = s.check("https://news.test/a?id=1&fbclid=abc", PAGE, "document");
        println!("fbclid: {clean:?}");
    }
}

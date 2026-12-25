//! What macOS and Linux share. WebKit does not ask us about single requests, so it gets the lists as
//! compiled rules instead, and page scripts are registered per host as navigations come by.

use crate::{
    PageEvent,
    platform::{self, Handle, Manager, Rules},
    shield::Shield,
    store::host,
};
use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::HashSet,
    fs,
    path::Path,
    rc::Rc,
};
use wry::WebView;

/// Ads first, trackers second, as everywhere.
const LISTS: [(&str, &str); 2] =
    [("ads.json", include_str!("../lists/ads.json")), ("trackers.json", include_str!("../lists/trackers.json"))];

#[derive(Default)]
struct Loaded {
    rules: [Option<Rules>; 2],
    pending: usize,
    /// Pages that were opened before the rules were ready.
    waiting: Vec<Box<dyn FnOnce()>>,
}

thread_local!(static LOADED: RefCell<Loaded> = RefCell::default());

/// Compiles the saved lists, or the built-in ones. Pages wait for this before their first load.
pub fn prepare(data: &Path, report: impl Fn(String) + Clone + 'static) {
    LOADED.with_borrow_mut(|l| l.pending += LISTS.len());
    for (i, (name, built_in)) in LISTS.into_iter().enumerate() {
        let saved = fs::read_to_string(data.join(name)).ok();
        let report = report.clone();
        let folder = data.join("rules");
        let _ = fs::create_dir_all(&folder);
        platform::compile(&folder, name, saved.as_deref().unwrap_or(built_in), move |result| {
            let waiting = LOADED.with_borrow_mut(|l| {
                match result {
                    Ok(rules) => l.rules[i] = Some(rules),
                    Err(e) => report(e.to_string()),
                }
                l.pending -= 1;
                if l.pending == 0 { std::mem::take(&mut l.waiting) } else { vec![] }
            });
            waiting.into_iter().for_each(|load| load());
        });
    }
}

pub struct Page {
    shield: Rc<RefCell<Shield>>,
    send: Rc<dyn Fn(PageEvent)>,
    manager: OnceCell<Manager>,
    url: RefCell<String>,
    /// Hosts whose scripts are registered.
    hosts: RefCell<HashSet<String>>,
    /// Which of the two lists are attached.
    attached: Cell<[bool; 2]>,
}

impl Page {
    pub fn new(shield: Rc<RefCell<Shield>>, send: Rc<dyn Fn(PageEvent)>) -> Self {
        Self {
            shield,
            send,
            manager: OnceCell::new(),
            url: RefCell::default(),
            hosts: RefCell::default(),
            attached: Cell::default(),
        }
    }

    pub fn url(&self) -> String {
        self.url.borrow().clone()
    }

    /// WebKit itself only lets clicks open windows.
    pub fn popup_wanted(&self) -> bool {
        true
    }

    pub fn attach(self: &Rc<Self>, view: &WebView) {
        let _ = self.manager.set(platform::manager(view));
        platform::fullscreen(view, self.send.clone());
    }

    pub fn start(self: &Rc<Self>, view: &WebView, url: &str) {
        self.navigating(url);
        let (page, handle, url): (_, Handle, _) = (self.clone(), platform::handle(view), url.to_string());
        let load = move || {
            page.committed(&url);
            platform::load(&handle, &url);
        };
        let ready = LOADED.with_borrow(|l| l.pending == 0);
        if ready { load() } else { LOADED.with_borrow_mut(|l| l.waiting.push(Box::new(load))) }
    }

    /// Called for the page and for its frames alike, before the document exists.
    pub fn navigating(&self, url: &str) {
        let (Some(manager), Some(name)) = (self.manager.get(), host(url)) else { return };
        let mut hosts = self.hosts.borrow_mut();
        if hosts.contains(&name) {
            return;
        }
        // Scripts cannot be removed one by one, so start over before they pile up.
        if hosts.len() >= 16 {
            platform::clear_scripts(manager);
            hosts.clear();
        }
        platform::add_script(manager, &self.shield.borrow().page_rules(url, url).script);
        hosts.insert(name);
    }

    /// The page itself is now at `url`: attach the lists that apply there.
    pub fn committed(&self, url: &str) {
        *self.url.borrow_mut() = url.into();
        let Some(manager) = self.manager.get() else { return };
        let shield = self.shield.borrow();
        let wanted = [shield.blocks_ads_on(url), shield.trackers_on];
        let mut attached = self.attached.get();
        LOADED.with_borrow(|l| {
            for i in 0..LISTS.len() {
                if let Some(rules) = l.rules[i].as_ref().filter(|_| wanted[i] != attached[i]) {
                    if wanted[i] { platform::add_rules(manager, rules) } else { platform::remove_rules(manager, rules) }
                    attached[i] = wanted[i];
                }
            }
        });
        self.attached.set(attached);
    }
}

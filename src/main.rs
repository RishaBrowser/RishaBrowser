#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Risha, a light browser on top of the system's own web engine.
//! One small web view draws the whole interface, built-in pages included; every open site gets its own.

mod extensions;
mod import;
#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(target_os = "linux", path = "linux.rs")]
mod platform;
mod shield;
mod store;
mod update;
#[cfg(not(windows))]
mod webkit;

use base64::{Engine as _, prelude::BASE64_STANDARD};
use extensions::Extension;
use serde_json::{Value, json};
use shield::{Shield, Verdict};
use std::{
    cell::RefCell,
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use store::{Link, Store};
use tao::{
    event::{Event as Tao, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    window::{Fullscreen, Icon, ResizeDirection, Theme, Window, WindowBuilder},
};
use wry::{
    NewWindowResponse, PageLoadEvent, Rect, WebContext, WebView, WebViewBuilder,
    dpi::{LogicalPosition, LogicalSize},
};

/// The trial build keeps everything in memory and deletes the engine's folder when it closes.
const TRIAL: bool = cfg!(feature = "trial");
/// Height of tabs plus toolbar in ui/index.html.
const HEADER: f64 = 86.0;
/// How long a tab stays hidden before its page is frozen.
const SLEEP_AFTER: Duration = Duration::from_secs(30);
/// A page tidies up for a few seconds once it is frozen; handing back its memory before that would be in vain.
const RELEASE_AFTER: Duration = Duration::from_secs(8);
/// How long until its page is let go altogether, to be loaded again when the tab is next opened.
const DROP_AFTER: Duration = Duration::from_secs(5 * 60);
/// Reloading would lose the place in a video, or what was typed into a frame.
const BUSY: &str = "document.activeElement?.tagName === 'IFRAME' || document.activeElement?.isContentEditable === true
    || [...document.querySelectorAll('video, audio')].some(m => m.currentTime > 0 && !m.ended && !m.muted)";
const LISTS_AGE: i64 = 2 * 24 * 3600;
const THEMES: [&str; 6] = ["smoke", "pearl", "silver", "champagne", "sage", "rose"];
/// In the order of ui/lang.js, which holds every text: from here only keys are sent.
const LANGS: [&str; 5] = ["ar", "en", "es", "fr", "zh"];
const ENGINES: [(&str, &str); 4] = [
    ("duckduckgo", "https://duckduckgo.com/"),
    ("google", "https://www.google.com/search"),
    ("brave", "https://search.brave.com/search"),
    ("bing", "https://www.bing.com/search"),
];

pub enum Event {
    Ui(String),
    Page(u32, PageEvent),
    Key(Shortcut),
    /// An address from another program, or empty to just come to the front.
    Open(String),
    Lists(Result<shield::Files, String>),
    /// The engine's answer about an extension: its id, or why it was refused.
    Extension(String, Result<String, String>),
    Popup(PopupEvent),
    #[cfg(not(windows))]
    Toast(String),
}

/// From the small window that an extension opens under the toolbar.
pub enum PopupEvent {
    Size(f64, f64),
    Open(String),
    Close,
}

pub enum PageEvent {
    /// A new document starts loading.
    Started(String),
    /// The address changed, with or without a new document.
    Url(String),
    Finished,
    Title(String),
    Icon(String),
    History { back: bool, forward: bool },
    Blocked { url: String, tracker: bool },
    Navigate(String),
    NewTab(String),
    Fullscreen(bool),
    /// Something here would not survive a reload.
    Busy,
    Key(Shortcut),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shortcut {
    NewTab,
    CloseTab,
    Reopen,
    Next,
    Previous,
    /// Counted from zero; 8 means the last tab, as in other browsers.
    Tab(usize),
    Address,
    Reload,
    Back,
    Forward,
    Bookmark,
}

struct Tab {
    id: u32,
    /// Name of a built-in page, empty for a site.
    page: &'static str,
    url: String,
    title: String,
    icon: String,
    loading: bool,
    back: bool,
    forward: bool,
    ads: u32,
    trackers: u32,
    logins: Vec<String>,
    view: Option<WebView>,
    /// When to consider freezing the page; `None` while visible or already frozen.
    sleep_at: Option<Instant>,
    release_at: Option<Instant>,
    /// When to consider letting go of the page; `None` while visible, already gone or not worth another look.
    drop_at: Option<Instant>,
    busy: bool,
}

struct Browser {
    tabs: Vec<Tab>,
    active: u32,
    next_id: u32,
    closed: Vec<String>,
    drawer: f64,
    fullscreen: bool,
    /// Blocked since the last save, by host and whether it is a tracker.
    blocked: HashMap<(String, bool), u32>,
    profiles: Vec<import::Profile>,
    extensions: Vec<Extension>,
    /// Picked but not confirmed yet.
    staged: Option<Extension>,
    /// Gives access to the engine's extensions while the settings are open, see `keeper`.
    keeper: Option<WebView>,
    popup: Option<WebView>,
    popup_watched: bool,
    store: Store,
    shield: Rc<RefCell<Shield>>,
    proxy: EventLoopProxy<Event>,
    ui: WebView,
    context: WebContext,
    window: Window,
    data: PathBuf,
    ready: bool,
    pending: Vec<String>,
    /// When the interface should next be told about changes.
    push_at: Option<Instant>,
    pushed: Instant,
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64
}

/// Turns what was typed into an address: a real one if it looks like one, a search otherwise.
fn address(text: &str, engine: &str) -> String {
    let text = text.trim();
    if let Ok(url) = url::Url::parse(text)
        && matches!(url.scheme(), "http" | "https" | "file")
    {
        return url.into();
    }
    let host = text.split(['/', ':', '?', '#']).next().unwrap_or_default();
    let local = host == "localhost" || host.parse::<std::net::Ipv4Addr>().is_ok();
    let dotted = host.contains('.') && !host.starts_with('.') && !host.ends_with('.');
    if !text.contains(char::is_whitespace) && !text.contains('@') && (local || dotted) {
        let scheme = if local { "http" } else { "https" };
        if let Ok(url) = url::Url::parse(&format!("{scheme}://{text}")) {
            return url.into();
        }
    }
    let base = ENGINES.iter().find(|(id, _)| *id == engine).unwrap_or(&ENGINES[0]).1;
    url::Url::parse_with_params(base, [("q", text)]).expect("engine address").into()
}

/// Addresses handed over by the system: links, or a local page opened from the file manager.
fn openable(argument: &str) -> Option<String> {
    if let Ok(url) = url::Url::parse(argument)
        && matches!(url.scheme(), "http" | "https" | "file")
    {
        return Some(url.into());
    }
    let path = Path::new(argument);
    path.is_file().then(|| url::Url::from_file_path(path.canonicalize().ok()?).ok().map(String::from))?
}

fn window_icon(theme: &str) -> Option<Icon> {
    let pixels: &[u8] = match theme {
        "pearl" => include_bytes!("../assets/pearl.rgba"),
        "silver" => include_bytes!("../assets/silver.rgba"),
        "champagne" => include_bytes!("../assets/champagne.rgba"),
        "sage" => include_bytes!("../assets/sage.rgba"),
        "rose" => include_bytes!("../assets/rose.rgba"),
        _ => include_bytes!("../assets/smoke.rgba"),
    };
    Icon::from_rgba(pixels.to_vec(), 64, 64).ok()
}

fn load_shield(data: &Path) -> Shield {
    const RESOURCES: &str = include_str!("../lists/resources.json");
    let saved = || {
        let read = |name| fs::read(data.join(name)).ok();
        Shield::new(&read("ads.dat")?, &read("trackers.dat")?, RESOURCES).ok()
    };
    (!TRIAL).then(saved).flatten().unwrap_or_else(|| {
        Shield::new(include_bytes!("../lists/ads.dat"), include_bytes!("../lists/trackers.dat"), RESOURCES)
            .expect("built-in lists")
    })
}

impl Browser {
    fn index(&self, id: u32) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    fn tab(&mut self) -> &mut Tab {
        let i = self.index(self.active).expect("active tab");
        &mut self.tabs[i]
    }

    fn setting(&self, key: &str, default: &str) -> String {
        self.store.get(key).unwrap_or_else(|| default.into())
    }

    /// Asks for an interface update soon; bursts of changes are sent together.
    fn changed(&mut self) {
        if self.push_at.is_none() {
            self.push_at = Some((self.pushed + Duration::from_millis(50)).max(Instant::now()));
        }
    }

    fn tell(&self, message: Value) {
        let _ = self.ui.evaluate_script(&format!("risha({message})"));
    }

    /// Shows a text of ui/lang.js at `key`: its name and what to fill in, where a list is another text.
    fn note(&self, key: &str, text: Value) {
        self.tell(json!({ "note": { key: text } }));
    }

    fn save_blocked(&mut self) {
        if !self.blocked.is_empty() {
            let _ = self.store.add_blocked(self.blocked.drain());
        }
    }

    fn push(&mut self) {
        self.push_at = None;
        self.pushed = Instant::now();
        if !self.ready {
            return;
        }
        // WebKit blocks on its own and does not report what it blocked.
        let counts = cfg!(windows);
        let stats = (counts && self.tab().page == "new").then(|| {
            self.save_blocked();
            self.store.stats().ok()
        });
        let tab = self.tab();
        let (url, logins) = (tab.url.clone(), tab.logins.clone());
        let (built_in, imports) = (!tab.page.is_empty(), matches!(tab.page, "welcome" | "settings"));
        let shield = self.shield.borrow();
        let state = json!({ "state": {
            "tabs": self.tabs.iter().map(|t| json!({
                "id": t.id, "page": t.page, "url": t.url, "title": t.title, "icon": t.icon, "loading": t.loading,
                "back": t.back, "forward": t.forward, "ads": t.ads, "trackers": t.trackers,
            })).collect::<Vec<_>>(),
            "active": self.active,
            "theme": self.setting("theme", THEMES[0]),
            "engine": self.setting("engine", ENGINES[0].0),
            "ads": shield.ads_on,
            "trackers": shield.trackers_on,
            "site_ads": store::host(&url).is_some_and(|h| shield.allowed.contains(&h)),
            "bookmarked": !built_in && self.store.is_bookmarked(&url),
            "logins": logins,
            "links": if built_in { self.store.bookmarks(8).unwrap_or_default() } else { vec![] },
            "counts": counts,
            "stats": stats,
            "lang": self.setting("lang", ""),
            "sounds": self.setting("sounds", "on") == "on",
            "volume": self.setting("volume", "50").parse::<u8>().unwrap_or(50),
            // With their pictures they are too big to send along with every change.
            "profiles": if imports { &self.profiles[..] } else { &[] },
            "extensions": self.extensions,
            "staged": self.staged,
            "lists": self.setting("lists", "0").parse::<i64>().unwrap_or(0),
            "trial": TRIAL,
            "maximized": self.window.is_maximized(),
            "os": if cfg!(windows) { "win" } else if cfg!(target_os = "macos") { "mac" } else { "linux" },
        }});
        drop(shield);
        self.tell(state);
    }

    fn layout(&mut self) {
        let size = self.window.inner_size().to_logical::<f64>(self.window.scale_factor());
        let rect = |y: f64, height: f64| Rect {
            position: LogicalPosition::new(0.0, y).into(),
            size: LogicalSize::new(size.width, height.max(1.0)).into(),
        };
        self.popup = None;
        if self.tab().page != "settings" {
            self.keeper = None;
        }
        let top = if self.fullscreen { 0.0 } else { HEADER };
        let drawer = self.drawer;
        let tab = self.tab();
        let ui_height = if tab.page.is_empty() { HEADER + drawer } else { size.height };
        if let Some(view) = &tab.view {
            let _ = view.set_bounds(rect(top, size.height - top));
        }
        let _ = self.ui.set_visible(!self.fullscreen);
        let _ = self.ui.set_bounds(rect(0.0, ui_height.min(size.height)));
    }

    fn open(&mut self, page: &'static str, url: Option<String>) {
        self.next_id += 1;
        self.tabs.push(Tab {
            id: self.next_id,
            page,
            url: String::new(),
            title: String::new(),
            icon: String::new(),
            loading: false,
            back: false,
            forward: false,
            ads: 0,
            trackers: 0,
            logins: vec![],
            view: None,
            sleep_at: None,
            release_at: None,
            drop_at: None,
            busy: false,
        });
        self.select(self.next_id);
        match url {
            Some(url) => self.go(url),
            None if page == "new" => self.focus_address(),
            None => {}
        }
    }

    fn focus_address(&mut self) {
        let _ = self.ui.focus();
        self.push();
        self.tell(json!({ "focus": true }));
    }

    fn select(&mut self, id: u32) {
        if self.index(id).is_none() {
            return;
        }
        if id != self.active
            && let Some(i) = self.index(self.active)
            && let Some(view) = &self.tabs[i].view
        {
            let _ = view.set_visible(false);
            platform::idle(view);
            let (proxy, left) = (self.proxy.clone(), self.active);
            let _ = view.evaluate_script_with_callback(BUSY, move |busy| {
                if busy == "true" {
                    let _ = proxy.send_event(Event::Page(left, PageEvent::Busy));
                }
            });
            self.tabs[i].sleep_at = Some(Instant::now() + SLEEP_AFTER);
            // Only on Windows can a page that is still playing be told apart.
            self.tabs[i].drop_at = cfg!(windows).then(|| Instant::now() + DROP_AFTER);
        }
        self.active = id;
        self.drawer = 0.0;
        (self.tab().sleep_at, self.tab().release_at, self.tab().drop_at) = (None, None, None);
        self.layout();
        if let Some(view) = &self.tab().view {
            platform::wake(view);
            let _ = view.set_visible(true);
            let _ = view.focus();
        } else if self.tab().page.is_empty() && !self.tab().url.is_empty() {
            let url = self.tab().url.clone();
            self.go(url);
        }
        self.find_profiles();
        self.changed();
    }

    /// Other browsers are only looked for on the pages that offer to import from them.
    fn find_profiles(&mut self) {
        if self.profiles.is_empty() && matches!(self.tab().page, "welcome" | "settings") {
            self.profiles = import::detect();
        }
    }

    fn close(&mut self, id: u32, flow: &mut ControlFlow) {
        let Some(i) = self.index(id) else { return };
        if self.tabs.len() == 1 {
            *flow = ControlFlow::Exit;
            return;
        }
        if id == self.active {
            let neighbour = if i + 1 < self.tabs.len() { i + 1 } else { i - 1 };
            self.select(self.tabs[neighbour].id);
        }
        let tab = self.tabs.remove(i);
        if let Some(view) = &tab.view {
            platform::closed(view);
        }
        if tab.page.is_empty() {
            self.closed.push(tab.url);
        }
        self.changed();
    }

    /// Loads an address in the active tab, creating its web view on first use.
    fn go(&mut self, url: String) {
        let url = match self.shield.borrow().check(&url, &url, "document") {
            Verdict::Rewrite(clean) => clean,
            _ => url,
        };
        let id = self.active;
        let fresh = self.tab().view.is_none();
        if fresh {
            match self.web_view(id, &url) {
                Ok(view) => self.tab().view = Some(view),
                Err(e) => return self.tell(json!({ "toast": e.to_string() })),
            }
        }
        let tab = self.tab();
        tab.page = "";
        tab.loading = true;
        tab.url = url.clone();
        if let Some(view) = &tab.view {
            if fresh {
                platform::wake(view);
            } else {
                let _ = view.load_url(&url);
            }
            let _ = view.focus();
        }
        self.layout();
        self.changed();
    }

    fn web_view(&mut self, id: u32, url: &str) -> wry::Result<WebView> {
        let proxy = self.proxy.clone();
        let send: Rc<dyn Fn(PageEvent)> = Rc::new(move |e| drop(proxy.send_event(Event::Page(id, e))));
        let page = Rc::new(platform::Page::new(self.shield.clone(), send.clone()));
        let (navigating, opener, shield) = (page.clone(), page.clone(), self.shield.clone());
        let (title, load, popup) = (send.clone(), send.clone(), send);
        let committed = page.clone();
        let private = self.private();
        let builder = WebViewBuilder::new_with_web_context(&mut self.context)
            .with_incognito(private)
            .with_back_forward_navigation_gestures(true)
            .with_hotkeys_zoom(true)
            .with_navigation_handler(move |url| {
                navigating.navigating(&url);
                true
            })
            .with_document_title_changed_handler(move |text| title(PageEvent::Title(text)))
            .with_on_page_load_handler(move |event, url| {
                load(match event {
                    PageLoadEvent::Started => {
                        committed.committed(&url);
                        PageEvent::Started(url)
                    }
                    PageLoadEvent::Finished => PageEvent::Finished,
                })
            })
            .with_new_window_req_handler(move |url, features| {
                let listed = matches!(shield.borrow().check(&url, &opener.url(), "sub_frame"), Verdict::Stub { .. });
                if !opener.popup_wanted() || listed {
                    popup(PageEvent::Blocked { url, tracker: false });
                    return NewWindowResponse::Deny;
                }
                // Sized popups are sign-in windows and the like, which need the link to their opener.
                if features.size.is_some() {
                    return NewWindowResponse::Allow;
                }
                popup(PageEvent::NewTab(url));
                NewWindowResponse::Deny
            });
        let view = platform::build(builder, &self.window, Some(&self.ui), url)?;
        page.attach(&view);
        platform::raise(&self.ui);
        page.start(&view, url);
        Ok(view)
    }

    /// Private pages leave nothing behind even after a crash, but extensions do not run in them on Windows.
    /// Once the trial has one, new tabs use the engine folder, which is deleted on exit like everything else.
    fn private(&self) -> bool {
        TRIAL && !(cfg!(windows) && !self.extensions.is_empty())
    }

    /// On Windows only a web view of the sites' profile can manage extensions, and there may be none open.
    fn keeper(&mut self) -> Result<&WebView, String> {
        if cfg!(not(windows)) {
            return Ok(&self.ui);
        }
        if self.keeper.is_none() {
            let builder = WebViewBuilder::new_with_web_context(&mut self.context).with_visible(false).with_focused(false);
            let view = platform::build(builder, &self.window, Some(&self.ui), "").map_err(|e| e.to_string())?;
            self.keeper = Some(view);
        }
        Ok(self.keeper.as_ref().expect("just made"))
    }

    fn extensions_dir(&self) -> PathBuf {
        self.data.join("extensions")
    }

    fn save_extensions(&mut self) {
        let _ = self.store.set("extensions", &json!(self.extensions).to_string());
    }

    fn stage_extension(&mut self, source: &Path) {
        match extensions::stage(source, &self.extensions_dir()) {
            Ok(extension) => {
                self.staged = Some(extension);
                self.note("extensions", json!(null));
            }
            Err(e) => {
                self.staged = None;
                self.note("extensions", json!(["ext_failed", [e]]));
            }
        }
    }

    fn add_extension(&mut self) {
        let Some(extension) = self.staged.take() else { return };
        self.extensions.retain(|e| e.folder != extension.folder);
        if let Err(e) = extensions::commit(&extension, &self.extensions_dir()) {
            return self.note("extensions", json!(["ext_failed", [e]]));
        }
        self.extensions.push(extension.clone());
        self.load_extension(&extension);
    }

    /// Hands an extension to the engine, which answers with `Event::Extension`.
    fn load_extension(&mut self, extension: &Extension) {
        let (proxy, folder, dir) = (self.proxy.clone(), extension.folder.clone(), self.extensions_dir());
        let done = move |result| drop(proxy.send_event(Event::Extension(folder.clone(), result)));
        match self.keeper() {
            Ok(view) => platform::add_extension(view, extension, &dir.join(&extension.folder), done),
            Err(e) => done(Err(e)),
        }
    }

    fn on_extension(&mut self, folder: &str, result: Result<String, String>) {
        let Some(i) = self.extensions.iter().position(|e| e.folder == folder) else { return };
        match result {
            Ok(id) => {
                if self.extensions[i].id.is_empty() {
                    self.note("extensions", json!(["ext_added"]));
                }
                self.extensions[i].id = id;
            }
            Err(e) => {
                self.note("extensions", json!(["ext_refused", self.extensions[i].name, [e]]));
                if self.extensions[i].id.is_empty() {
                    extensions::remove(&self.extensions.remove(i), &self.extensions_dir());
                } else {
                    self.extensions[i].enabled = false;
                }
            }
        }
        self.save_extensions();
        self.changed();
    }

    fn enable_extension(&mut self, folder: &str, on: bool) {
        let Some(extension) = self.extensions.iter_mut().find(|e| e.folder == folder) else { return };
        extension.enabled = on;
        let extension = extension.clone();
        self.save_extensions();
        let (proxy, name, dir) = (self.proxy.clone(), extension.folder.clone(), self.extensions_dir());
        let done = move |result| drop(proxy.send_event(Event::Extension(name.clone(), result)));
        match self.keeper() {
            Ok(view) => platform::enable_extension(view, &extension, &dir.join(&extension.folder), on, done),
            Err(e) => done(Err(e)),
        }
    }

    fn remove_extension(&mut self, folder: &str) {
        let Some(i) = self.extensions.iter().position(|e| e.folder == folder) else { return };
        let extension = self.extensions.remove(i);
        if let Ok(view) = self.keeper() {
            platform::remove_extension(view, &extension);
        }
        extensions::remove(&extension, &self.extensions_dir());
        self.save_extensions();
        self.note("extensions", json!(["ext_removed", extension.name]));
    }

    /// Opens an extension's options in a tab, or its popup under the toolbar.
    fn open_extension(&mut self, folder: &str, options: bool) {
        let Some(extension) = self.extensions.iter().find(|e| e.folder == folder && e.enabled).cloned() else { return };
        let path = if options { &extension.options } else { &extension.popup };
        let Some(url) = platform::extension_page(&extension, path).filter(|_| !path.is_empty()) else { return };
        if options {
            return self.open("", Some(url));
        }
        let (site, own) = (self.tab().url.clone(), url.trim_end_matches(path.as_str()).to_string());
        let (sized, opened) = (self.proxy.clone(), self.proxy.clone());
        let (private, area) = (self.private(), self.popup_area(360.0, 200.0));
        let builder = WebViewBuilder::new_with_web_context(&mut self.context)
            .with_incognito(private)
            .with_url(&url)
            .with_bounds(area)
            .with_initialization_script(format!("({})({});", include_str!("popup.js"), json!(site)))
            .with_ipc_handler(move |request| {
                if let Ok([width, height]) = serde_json::from_str::<[f64; 2]>(request.body()) {
                    let _ = sized.send_event(Event::Popup(PopupEvent::Size(width, height)));
                }
            })
            .with_navigation_handler(move |url| url.starts_with(&own))
            .with_new_window_req_handler(move |url, _| {
                let _ = opened.send_event(Event::Popup(PopupEvent::Open(url)));
                NewWindowResponse::Deny
            });
        match platform::build(builder, &self.window, Some(&self.ui), &url) {
            Ok(view) => {
                platform::raise(&view);
                let _ = view.focus();
                (self.popup, self.popup_watched) = (Some(view), false);
            }
            Err(e) => self.tell(json!({ "toast": e.to_string() })),
        }
    }

    /// Under the right end of the toolbar, no larger than Chrome allows.
    fn popup_area(&self, width: f64, height: f64) -> Rect {
        let window = self.window.inner_size().to_logical::<f64>(self.window.scale_factor());
        let (width, height) = (width.clamp(25.0, 800.0), height.clamp(25.0, 600.0).min(window.height - HEADER));
        Rect {
            position: LogicalPosition::new((window.width - width - 8.0).max(0.0), HEADER).into(),
            size: LogicalSize::new(width, height).into(),
        }
    }

    fn on_popup(&mut self, event: PopupEvent) {
        match event {
            PopupEvent::Size(width, height) => {
                let area = self.popup_area(width, height);
                let Some(view) = &self.popup else { return };
                let _ = view.set_bounds(area);
                // Only now that it has loaded: a new view gains and loses the focus a few times.
                if !std::mem::replace(&mut self.popup_watched, true) {
                    let proxy = self.proxy.clone();
                    platform::on_blur(view, move || drop(proxy.send_event(Event::Popup(PopupEvent::Close))));
                }
            }
            PopupEvent::Open(url) => {
                let own = |e: &Extension| platform::extension_page(e, "").is_some_and(|base| url.starts_with(&base));
                if openable(&url).is_some() || self.extensions.iter().any(own) {
                    self.open("", Some(url));
                }
            }
            PopupEvent::Close => self.popup = None,
        }
    }

    fn on_page(&mut self, id: u32, event: PageEvent) {
        let Some(i) = self.index(id) else { return };
        let tab = &mut self.tabs[i];
        match event {
            PageEvent::Started(url) => {
                (tab.ads, tab.trackers, tab.loading, tab.busy) = (0, 0, true, false);
                tab.icon.clear();
                self.moved(i, url);
            }
            PageEvent::Url(url) => self.moved(i, url),
            PageEvent::Finished => {
                tab.loading = false;
                if let Some(history) = tab.view.as_ref().and_then(platform::history) {
                    (tab.back, tab.forward) = history;
                }
                if store::host(&tab.url).is_some() {
                    let _ = self.store.visit(&tab.url, &tab.title, now());
                }
                self.save_blocked();
            }
            PageEvent::Title(title) => {
                tab.title = title;
                // WebKit does not announce addresses changed by scripts, but those usually come with a title.
                if cfg!(not(windows)) && let Some(Ok(url)) = tab.view.as_ref().map(|v| v.url()) {
                    self.moved(i, url);
                }
                let tab = &self.tabs[i];
                let _ = self.store.set_title(&tab.url, &tab.title);
            }
            PageEvent::Icon(icon) => tab.icon = icon,
            PageEvent::Busy => tab.busy = true,
            PageEvent::History { back, forward } => (tab.back, tab.forward) = (back, forward),
            PageEvent::Blocked { url, tracker } => {
                *(if tracker { &mut tab.trackers } else { &mut tab.ads }) += 1;
                *self.blocked.entry((store::host(&url).unwrap_or_default(), tracker)).or_default() += 1;
            }
            PageEvent::Navigate(url) => {
                if let Some(view) = &tab.view {
                    let _ = view.load_url(&url);
                }
            }
            PageEvent::NewTab(url) => {
                if openable(&url).is_some() {
                    self.open("", Some(url));
                }
            }
            PageEvent::Key(key) => drop(self.proxy.send_event(Event::Key(key))),
            PageEvent::Fullscreen(on) => {
                self.fullscreen = on;
                self.window.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
                self.layout();
            }
        }
        self.changed();
    }

    fn moved(&mut self, i: usize, url: String) {
        let tab = &mut self.tabs[i];
        if tab.url != url || tab.logins.is_empty() {
            // Saved logins are only ever offered to the exact host, and only over a secure connection.
            let host = store::host(&url).filter(|_| url.starts_with("https:"));
            let logins = host.and_then(|h| self.store.logins(&h).ok()).unwrap_or_default();
            tab.logins = logins.into_iter().map(|l| l.username).collect();
            tab.url = url;
        }
    }

    fn key(&mut self, key: Shortcut, flow: &mut ControlFlow) {
        let step = |browser: &mut Self, by: usize| {
            let i = browser.index(browser.active).unwrap_or(0);
            browser.select(browser.tabs[(i + by) % browser.tabs.len()].id);
        };
        match key {
            Shortcut::NewTab => self.open("new", None),
            Shortcut::CloseTab => self.close(self.active, flow),
            Shortcut::Reopen => {
                if let Some(url) = self.closed.pop() {
                    self.open("", Some(url));
                }
            }
            Shortcut::Next => step(self, 1),
            Shortcut::Previous => step(self, self.tabs.len() - 1),
            Shortcut::Tab(n) => {
                let n = if n >= 8 { self.tabs.len() - 1 } else { n };
                if let Some(tab) = self.tabs.get(n) {
                    self.select(tab.id);
                }
            }
            Shortcut::Address => self.focus_address(),
            Shortcut::Reload => self.run("location.reload()"),
            Shortcut::Back => self.run("history.back()"),
            Shortcut::Forward => self.run("history.forward()"),
            Shortcut::Bookmark => self.bookmark(),
        }
    }

    fn run(&mut self, script: &str) {
        if let Some(view) = &self.tab().view {
            let _ = view.evaluate_script(script);
        }
    }

    fn bookmark(&mut self) {
        let tab = self.tab();
        if tab.page.is_empty() {
            let link = Link { url: tab.url.clone(), title: tab.title.clone() };
            let _ = self.store.toggle_bookmark(&link);
            self.changed();
        }
    }

    fn fill_login(&mut self, username: &str) {
        let url = self.tab().url.clone();
        let Some(host) = store::host(&url).filter(|_| url.starts_with("https:")) else { return };
        let logins = self.store.logins(&host).unwrap_or_default();
        let Some(login) = logins.into_iter().find(|l| l.username == username) else { return };
        // The page checks its own address again, in case it changed since the click.
        let script = include_str!("fill.js");
        let data = json!({ "host": host, "username": login.username, "password": login.password });
        self.run(&format!("({script})({data})"));
    }

    fn on_ui(&mut self, message: &str, flow: &mut ControlFlow) {
        let Ok(message) = serde_json::from_str::<Value>(message) else { return };
        let text = |key: &str| message[key].as_str().unwrap_or_default();
        let id = message["id"].as_u64().unwrap_or(0) as u32;
        match message["cmd"].as_str().unwrap_or_default() {
            "ready" => {
                self.ready = true;
                self.push();
                self.window.set_visible(true);
                match std::mem::take(&mut self.pending) {
                    urls if urls.is_empty() => {}
                    urls => urls.into_iter().for_each(|url| self.open("", Some(url))),
                }
                if self.tab().page == "new" {
                    self.focus_address();
                }
            }
            "new_tab" => self.open("new", None),
            "close_tab" => self.close(id, flow),
            "select_tab" => self.select(id),
            "go" => {
                let url = address(text("text"), &self.setting("engine", ENGINES[0].0));
                self.go(url);
            }
            "back" => self.run("history.back()"),
            "forward" => self.run("history.forward()"),
            "reload" => self.run("location.reload()"),
            "stop" => self.run("window.stop()"),
            "suggest" => {
                let query = text("text").trim();
                let found = if query.is_empty() { vec![] } else { self.store.suggest(query, 6).unwrap_or_default() };
                self.tell(json!({ "suggestions": found }));
            }
            "drawer" => {
                self.drawer = message["height"].as_f64().unwrap_or(0.0).clamp(0.0, 600.0);
                self.layout();
            }
            "drag" => drop(self.window.drag_window()),
            "resize_top" => drop(self.window.drag_resize_window(ResizeDirection::North)),
            "minimize" => self.window.set_minimized(true),
            "maximize" => self.window.set_maximized(!self.window.is_maximized()),
            "quit" => *flow = ControlFlow::Exit,
            "bookmark" => self.bookmark(),
            "fill_login" => self.fill_login(text("username")),
            "settings" => {
                let open = self.tabs.iter().find(|t| t.page == "settings").map(|t| t.id);
                match open {
                    Some(id) => self.select(id),
                    None if self.tab().page == "new" => {
                        self.tab().page = "settings";
                        self.find_profiles();
                    }
                    None => self.open("settings", None),
                }
            }
            "set" => self.set(text("key"), text("value")),
            // Its own command: no key or toolbar button can reach it, only the settings page.
            "set_trackers" if self.tab().page == "settings" => {
                let on = message["on"].as_bool().unwrap_or(true);
                self.shield.borrow_mut().trackers_on = on;
                let _ = self.store.set("trackers", if on { "on" } else { "off" });
            }
            "site_ads" => {
                let Some(host) = store::host(&self.tab().url) else { return };
                let mut shield = self.shield.borrow_mut();
                if message["allow"] == true {
                    shield.allowed.insert(host);
                } else {
                    shield.allowed.remove(&host);
                }
                let _ = self.store.set("allowed", &json!(shield.allowed).to_string());
                drop(shield);
                self.run("location.reload()");
            }
            "set_default" if !TRIAL => {
                let done = platform::set_default().map_or_else(|e| json!(["default_failed", [e]]), |text| json!([text]));
                self.note("default", done);
            }
            "import_profile" => self.import_profile(message["index"].as_u64().unwrap_or(0) as usize),
            "import_file" => self.import_file(text("name"), text("text")),
            "onboarded" => {
                let _ = self.store.set("onboarded", "1");
                self.tab().page = "new";
                self.focus_address();
            }
            "pick_extension" => {
                if let Some(path) = platform::pick(&self.window, message["folder"] == true) {
                    self.stage_extension(&path);
                }
            }
            // For tools/e2e.mjs, which cannot press buttons in the system's own dialog.
            #[cfg(debug_assertions)]
            "stage_extension" => self.stage_extension(Path::new(text("path"))),
            #[cfg(debug_assertions)]
            "drop_hidden" => self.tabs.iter_mut().filter(|t| t.drop_at.is_some()).for_each(|t| t.drop_at = Some(Instant::now())),
            "add_extension" => self.add_extension(),
            "cancel_extension" => {
                self.staged = None;
                extensions::discard(&self.extensions_dir());
            }
            "enable_extension" => self.enable_extension(text("folder"), message["on"] == true),
            "remove_extension" => self.remove_extension(text("folder")),
            "open_extension" => self.open_extension(text("folder"), message["options"] == true),
            "clear_history" => {
                let done = self.store.clear_history().is_ok();
                self.note("history", json!([if done { "history_cleared" } else { "history_failed" }]));
            }
            "update_lists" if !TRIAL => self.update_lists(),
            _ => {}
        }
        self.changed();
    }

    fn set(&mut self, key: &str, value: &str) {
        let valid = match key {
            "theme" => THEMES.contains(&value),
            "engine" => ENGINES.iter().any(|(id, _)| *id == value),
            "lang" => LANGS.contains(&value),
            "ads" | "sounds" => matches!(value, "on" | "off"),
            "volume" => value.parse::<u8>().is_ok_and(|v| v <= 100),
            _ => false,
        };
        if !valid || self.store.set(key, value).is_err() {
            return;
        }
        match key {
            "theme" => self.window.set_window_icon(window_icon(value)),
            "ads" => self.shield.borrow_mut().ads_on = value == "on",
            _ => {}
        }
    }

    fn import_profile(&mut self, index: usize) {
        let Some(profile) = self.profiles.get(index) else { return };
        let result = profile.bookmarks().and_then(|links| Ok((links, profile.history()?)));
        let text = match result {
            Ok((links, visits)) => {
                let saved = self.store.add_bookmarks(&links).and_then(|_| self.store.add_history(&visits));
                match saved {
                    Ok(()) => json!(["imported", links.len(), visits.len()]),
                    Err(e) => json!(["save_failed", e.to_string()]),
                }
            }
            Err(e) => json!(["read_failed", [e]]),
        };
        self.note(&format!("p{index}"), text);
    }

    fn import_file(&mut self, name: &str, text: &str) {
        let result = import::read_export(name, text).and_then(|data| match data {
            import::Exported::Logins(logins) => {
                self.store.add_logins(&logins).map(|_| json!(["imported_passwords", logins.len()]))
            }
            import::Exported::Bookmarks(links) => {
                let saved = self.store.add_bookmarks(&links).map_err(|e| e.to_string());
                saved.map(|_| json!(["imported_bookmarks", links.len()]))
            }
        });
        self.note("file", result.unwrap_or_else(|e| json!(["read_failed", [e]])));
    }

    fn update_lists(&self) {
        let proxy = self.proxy.clone();
        std::thread::spawn(move || drop(proxy.send_event(Event::Lists(shield::build(update::get, cfg!(not(windows)))))));
    }

    fn on_lists(&mut self, lists: Result<shield::Files, String>) {
        let result = lists.and_then(|files| {
            for (name, data) in files {
                fs::write(self.data.join(name), data).map_err(|e| e.to_string())?;
            }
            let fresh = load_shield(&self.data);
            self.shield.borrow_mut().take_lists(fresh);
            self.store.set("lists", &now().to_string()).map_err(|e| e.to_string())
        });
        match result {
            Ok(()) => self.note("lists", json!(["lists_updated"])),
            Err(e) => self.note("lists", json!(["lists_failed", [e]])),
        }
        self.changed();
    }

    /// Runs whatever is due and returns when to wake up next.
    fn tick(&mut self) -> Option<Instant> {
        let time = Instant::now();
        if self.push_at.is_some_and(|at| at <= time) {
            self.push();
        }
        for tab in &mut self.tabs {
            if tab.sleep_at.is_some_and(|at| at <= time) {
                let asleep = tab.view.as_ref().is_none_or(platform::sleep);
                tab.sleep_at = (!asleep).then(|| time + SLEEP_AFTER);
                tab.release_at = asleep.then(|| time + RELEASE_AFTER);
            }
            if tab.release_at.take_if(|at| *at <= time).is_some() {
                tab.view.iter().for_each(platform::release);
            }
            if tab.drop_at.is_some_and(|at| at <= time) {
                tab.drop_at = None;
                // The way back and forward would be lost as well.
                let Some(view) = tab.view.as_ref().filter(|_| !tab.busy && !tab.back && !tab.forward) else { continue };
                if platform::sleep(view) {
                    platform::closed(view);
                    (tab.view, tab.sleep_at, tab.release_at, tab.loading) = (None, None, None, false);
                } else {
                    tab.drop_at = Some(time + DROP_AFTER);
                }
            }
        }
        self.tabs.iter().flat_map(|t| [t.sleep_at, t.release_at, t.drop_at]).flatten().chain(self.push_at).min()
    }
}

/// Folders of trial runs that ended without cleaning up, such as after a power cut.
fn remove_old_trials() {
    for entry in fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with("risha-trial-") {
            // A trial that is still running keeps its files locked, so this fails harmlessly for it.
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

fn main() {
    let urls: Vec<String> = std::env::args().skip(1).filter_map(|a| openable(&a)).collect();
    if !TRIAL && platform::hand_over(&urls) {
        return;
    }
    let data = if TRIAL {
        remove_old_trials();
        std::env::temp_dir().join(format!("risha-trial-{}", std::process::id()))
    } else {
        platform::data_dir()
    };
    fs::create_dir_all(&data).expect("data folder");
    let store = Store::open((!TRIAL).then(|| data.join("risha.db")).as_deref()).expect("database");

    let _ = store.fold_blocked(30);

    let mut shield = load_shield(&data);
    shield.ads_on = store.get("ads").as_deref() != Some("off");
    shield.trackers_on = store.get("trackers").as_deref() != Some("off");
    shield.allowed = store.get("allowed").and_then(|a| serde_json::from_str(&a).ok()).unwrap_or_default();

    let event_loop = EventLoopBuilder::<Event>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let theme = store.get("theme").unwrap_or_else(|| THEMES[0].into());
    let window = WindowBuilder::new()
        .with_title(if TRIAL { "Risha Trial" } else { "Risha" })
        .with_inner_size(LogicalSize::new(1240.0, 800.0))
        .with_min_inner_size(LogicalSize::new(520.0, 360.0))
        .with_window_icon(window_icon(&theme))
        .with_theme(Some(Theme::Dark))
        .with_visible(false);
    let window = platform::window(window).build(&event_loop).expect("window");
    platform::frame(&window);

    let mut context = WebContext::new(Some(data.join("engine")));
    let to_ui = proxy.clone();
    let builder = WebViewBuilder::new_with_web_context(&mut context)
        // It has nothing to save, and extensions cannot reach into a private view.
        .with_incognito(true)
        .with_background_color((24, 23, 22, 255))
        .with_navigation_handler(|url| !url.starts_with("http"))
        .with_ipc_handler(move |request| drop(to_ui.send_event(Event::Ui(request.into_body()))))
        .with_html(
            include_str!("../ui/index.html")
                .replace("/*lang.js*/", include_str!("../ui/lang.js"))
                .replace("/*font*/", &BASE64_STANDARD.encode(include_bytes!("../assets/font/BalooBhaijaan2.ttf"))),
        );
    let ui = platform::build(builder, &window, None, "").expect("web engine");
    let keys = proxy.clone();
    platform::shortcuts(&ui, move |key| drop(keys.send_event(Event::Key(key))));

    #[cfg(not(windows))]
    {
        let toast = proxy.clone();
        platform::prepare(&data, move |text| drop(toast.send_event(Event::Toast(text))));
    }

    if !TRIAL {
        let opened = proxy.clone();
        platform::listen(move |url| drop(opened.send_event(Event::Open(url))));
    }

    let extensions = store.get("extensions").and_then(|e| serde_json::from_str(&e).ok()).unwrap_or_default();
    let first = if store.get("onboarded").is_some() { "new" } else { "welcome" };
    let mut browser = Browser {
        tabs: vec![],
        active: 0,
        next_id: 0,
        closed: vec![],
        drawer: 0.0,
        fullscreen: false,
        blocked: HashMap::new(),
        profiles: vec![],
        extensions,
        staged: None,
        keeper: None,
        popup: None,
        popup_watched: false,
        store,
        shield: Rc::new(RefCell::new(shield)),
        proxy,
        ui,
        context,
        window,
        data,
        ready: false,
        pending: urls,
        push_at: None,
        pushed: Instant::now(),
    };
    // Windows remembers them by itself.
    if cfg!(not(windows)) {
        for extension in browser.extensions.clone().iter().filter(|e| e.enabled) {
            browser.load_extension(extension);
        }
    }
    browser.open(first, None);
    let updated = browser.setting("lists", "0").parse().unwrap_or(0);
    if !TRIAL && now() - updated > LISTS_AGE {
        browser.update_lists();
    }

    let mut browser = Some(browser);
    event_loop.run(move |event, _, flow| {
        let Some(b) = &mut browser else { return };
        match event {
            Tao::UserEvent(Event::Ui(message)) => b.on_ui(&message, flow),
            Tao::UserEvent(Event::Page(id, event)) => b.on_page(id, event),
            Tao::UserEvent(Event::Key(key)) => b.key(key, flow),
            Tao::UserEvent(Event::Lists(lists)) => b.on_lists(lists),
            Tao::UserEvent(Event::Extension(folder, result)) => b.on_extension(&folder, result),
            Tao::UserEvent(Event::Popup(event)) => b.on_popup(event),
            #[cfg(not(windows))]
            Tao::UserEvent(Event::Toast(text)) => b.tell(json!({ "toast": ["blocking_off", text] })),
            Tao::UserEvent(Event::Open(url)) => {
                if let Some(url) = openable(&url) {
                    b.open("", Some(url));
                }
                b.window.set_minimized(false);
                b.window.set_focus();
            }
            Tao::Opened { urls } => {
                for url in urls {
                    if b.ready { b.open("", Some(url.into())) } else { b.pending.push(url.into()) }
                }
            }
            Tao::WindowEvent { event: WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. }, .. } => {
                b.layout();
                b.changed();
            }
            Tao::WindowEvent { event: WindowEvent::CloseRequested, .. } => *flow = ControlFlow::Exit,
            Tao::LoopDestroyed => {
                b.window.set_visible(false);
                b.save_blocked();
                let data = b.data.clone();
                browser = None;
                // The engine needs a moment to let go of its files after its views are gone.
                for _ in 0..if TRIAL { 80 } else { 0 } {
                    if fs::remove_dir_all(&data).is_ok() || !data.exists() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                return;
            }
            _ => {}
        }
        if *flow != ControlFlow::Exit {
            *flow = b.tick().map_or(ControlFlow::Wait, ControlFlow::WaitUntil);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_text_becomes_an_address_or_a_search() {
        let a = |t| address(t, "google");
        assert_eq!(a("example.com"), "https://example.com/");
        assert_eq!(a(" example.com/a?b=c "), "https://example.com/a?b=c");
        assert_eq!(a("http://example.com"), "http://example.com/");
        assert_eq!(a("localhost:3000/x"), "http://localhost:3000/x");
        assert_eq!(a("192.168.1.1"), "http://192.168.1.1/");
        assert!(a("وش الجو اليوم؟").starts_with("https://www.google.com/search?q=%D9%88"));
        assert!(a("what is 3.5 + 2").starts_with("https://www.google.com/search?q="));
        for odd in ["javascript:alert(1)", "me@example.com", "word", "end."] {
            assert!(a(odd).starts_with("https://www.google.com/search?q="), "{odd}");
        }
    }

    #[test]
    fn the_system_can_only_hand_over_pages() {
        assert_eq!(openable("https://a.test/x").as_deref(), Some("https://a.test/x"));
        for bad in ["--flag", "javascript:alert(1)", "ms-settings:x", ""] {
            assert_eq!(openable(bad), None, "{bad}");
        }
    }
}

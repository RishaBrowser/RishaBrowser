//! Everything that talks to Windows and WebView2 directly.

use crate::{
    PageEvent, Shortcut, TRIAL,
    extensions::Extension,
    import,
    shield::{PageRules, Shield, Verdict},
    store::host,
};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use std::{
    cell::RefCell,
    collections::{HashSet, VecDeque},
    fs::File,
    io::{Read, Write},
    os::windows::io::FromRawHandle,
    path::{Path, PathBuf},
    rc::Rc,
};
use tao::{
    platform::windows::WindowExtWindows,
    window::{Window, WindowBuilder},
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, LRESULT, WPARAM},
        Graphics::Gdi::*,
        Storage::FileSystem::PIPE_ACCESS_INBOUND,
        System::{Com::*, Pipes::*, ProcessStatus::EmptyWorkingSet, Registry::*, Threading::*},
        UI::{
            HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
            Input::KeyboardAndMouse::*,
            Shell::{Common::COMDLG_FILTERSPEC, *},
            WindowsAndMessaging::*,
        },
    },
    core::{BOOL, HSTRING, Interface, PWSTR, Result, w},
};
use wry::{WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

/// No link pings, and video calls do not reveal local network addresses.
const ENGINE_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI --no-pings \
    --force-webrtc-ip-handling-policy=default_public_interface_only";

pub fn window(builder: WindowBuilder) -> WindowBuilder {
    builder
}

/// Every web view after the first one shares its engine.
pub fn build(builder: WebViewBuilder, window: &Window, first: Option<&WebView>, _url: &str) -> wry::Result<WebView> {
    let builder = match first {
        Some(ui) => builder.with_environment(ui.environment()),
        // Reloading or zooming the interface itself makes no sense.
        None => builder.with_browser_accelerator_keys(false).with_browser_extensions_enabled(true),
    };
    builder.with_additional_browser_args(ENGINE_ARGS).build_as_child(window)
}

/// Keeps the interface above the pages, so its panel can cover them.
pub fn raise(ui: &WebView) {
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    let _ = unsafe { SetWindowPos(ui.hwnd(), Some(HWND_TOP), 0, 0, 0, 0, flags) };
}

fn text(read: impl FnOnce(*mut PWSTR) -> Result<()>) -> Result<String> {
    let mut value = PWSTR::null();
    read(&mut value)?;
    Ok(take_pwstr(value))
}

fn flag(read: impl FnOnce(*mut BOOL) -> Result<()>) -> bool {
    let mut value = BOOL::default();
    read(&mut value).is_ok() && value.as_bool()
}

struct State {
    url: String,
    /// Nothing has been shown yet, see `first_load`.
    fresh: bool,
    rules: PageRules,
    /// Scripts registered for the current page and its frames.
    scripts: Vec<String>,
    /// Scripts still being registered, and the frames held back until they are.
    registering: usize,
    held: Vec<ICoreWebView2Deferral>,
    popups: VecDeque<bool>,
}

pub struct Page {
    shield: Rc<RefCell<Shield>>,
    send: Rc<dyn Fn(PageEvent)>,
    state: Rc<RefCell<State>>,
}

impl Page {
    pub fn new(shield: Rc<RefCell<Shield>>, send: Rc<dyn Fn(PageEvent)>) -> Self {
        let rules = PageRules { script: String::new(), generic: false, exceptions: HashSet::new() };
        let state = State { url: String::new(), fresh: true, rules, scripts: vec![], registering: 0, held: vec![], popups: VecDeque::new() };
        Self { shield, send, state: Rc::new(RefCell::new(state)) }
    }

    pub fn url(&self) -> String {
        self.state.borrow().url.clone()
    }

    /// Handled by the engine's own events here, see `attach`.
    pub fn navigating(&self, _url: &str) {}
    pub fn committed(&self, _url: &str) {}

    /// Whether the popup now being decided was the result of a click.
    pub fn popup_wanted(&self) -> bool {
        self.state.borrow_mut().popups.pop_front().unwrap_or(false)
    }

    pub fn attach(self: &Rc<Self>, view: &WebView) {
        if let Err(e) = unsafe { self.connect(view) } {
            // Browsing without protection must not look like browsing with it.
            panic!("cannot connect the shield: {e}");
        }
        let send = self.send.clone();
        shortcuts(view, move |key| send(PageEvent::Key(key)));
    }

    pub fn start(&self, view: &WebView, url: &str) {
        self.first_load(&view.webview(), url);
    }

    /// The first document of a web view only gets scripts that were registered before it was requested,
    /// so the request waits for them.
    fn first_load(&self, web: &ICoreWebView2, url: &str) {
        let (state, target) = (self.state.clone(), HSTRING::from(url));
        let rules = self.shield.borrow().page_rules(url, url);
        state.borrow_mut().url = url.into();
        let script = HSTRING::from(rules.script);
        let inner = web.clone();
        let done = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |_, id| {
            state.borrow_mut().scripts.push(id);
            unsafe { inner.Navigate(&target) }
        }));
        let _ = unsafe { web.AddScriptToExecuteOnDocumentCreated(&script, &done) };
    }

    unsafe fn inject(&self, web: &ICoreWebView2, script: &str) -> Result<()> {
        let state = self.state.clone();
        let done = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |_, id| {
            let mut state = state.borrow_mut();
            state.scripts.push(id);
            state.registering -= 1;
            let held = if state.registering == 0 { std::mem::take(&mut state.held) } else { vec![] };
            drop(state);
            held.into_iter().try_for_each(|frame| unsafe { frame.Complete() })
        }));
        unsafe { web.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(script), &done)? };
        self.state.borrow_mut().registering += 1;
        Ok(())
    }

    unsafe fn connect(self: &Rc<Self>, view: &WebView) -> Result<()> {
        unsafe {
            let (web, env) = (view.webview(), view.environment());
            let mut token = 0;
            let settings: ICoreWebView2Settings4 = web.Settings()?.cast()?;
            settings.SetIsPasswordAutosaveEnabled(!TRIAL)?;

            web.cast::<ICoreWebView2_22>()?.AddWebResourceRequestedFilterWithRequestSourceKinds(
                w!("*"),
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
            )?;
            let page = self.clone();
            let on_request = WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                args.map_or(Ok(()), |args| page.on_request(&env, &args))
            }));
            web.add_WebResourceRequested(&on_request, &mut token)?;

            let page = self.clone();
            let on_start = NavigationStartingEventHandler::create(Box::new(move |web, args| {
                let (Some(web), Some(args)) = (web, args) else { return Ok(()) };
                let url = text(|p| args.Uri(p))?;
                let shield = page.shield.borrow();
                // Only plain visits may be restarted without tracking parameters, never a submitted form.
                let form = text(|p| args.RequestHeaders()?.GetHeader(w!("Content-Type"), p)).is_ok();
                if let (false, Verdict::Rewrite(clean)) = (form, shield.check(&url, &url, "document")) {
                    (page.send)(PageEvent::Navigate(clean));
                    return args.SetCancel(true);
                }
                let fresh = page.state.borrow().fresh;
                if fresh && host(&url) != host(&page.url()) {
                    drop(shield);
                    page.first_load(&web, &url);
                    return args.SetCancel(true);
                }
                let rules = shield.page_rules(&url, &url);
                if fresh {
                    page.state.borrow_mut().rules = rules;
                    return Ok(());
                }
                let old = std::mem::take(&mut page.state.borrow_mut().scripts);
                for id in old {
                    web.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(id))?;
                }
                page.inject(&web, &rules.script)?;
                let mut state = page.state.borrow_mut();
                (state.url, state.rules) = (url, rules);
                Ok(())
            }));
            web.add_NavigationStarting(&on_start, &mut token)?;

            let page = self.clone();
            let on_frame = NavigationStartingEventHandler::create(Box::new(move |web, args| {
                let (Some(web), Some(args)) = (web, args) else { return Ok(()) };
                let url = text(|p| args.Uri(p))?;
                if host(&url).is_none() {
                    return Ok(());
                }
                let rules = page.shield.borrow().page_rules(&url, &page.url());
                page.inject(&web, &rules.script)
            }));
            web.add_FrameNavigationStarting(&on_frame, &mut token)?;

            // Class names and ids found on the page, answered with the generic rules that match them.
            let page = self.clone();
            let on_message = WebMessageReceivedEventHandler::create(Box::new(move |web, args| {
                let (Some(web), Some(args)) = (web, args) else { return Ok(()) };
                let Ok(message) = serde_json::from_str::<serde_json::Value>(&text(|p| args.TryGetWebMessageAsString(p))?) else {
                    return Ok(());
                };
                if message["typed"] == true {
                    (page.send)(PageEvent::Busy);
                    return Ok(());
                }
                let names = |key: &str| -> Vec<String> {
                    let list = message[key].as_array().into_iter().flatten();
                    list.filter_map(|n| n.as_str().map(String::from)).collect()
                };
                let css = page.shield.borrow().generic_css(&page.state.borrow().rules, &names("classes"), &names("ids"));
                if css.is_empty() {
                    return Ok(());
                }
                web.PostWebMessageAsJson(&HSTRING::from(serde_json::json!(css).to_string()))
            }));
            web.add_WebMessageReceived(&on_message, &mut token)?;

            let page = self.clone();
            let on_address = SourceChangedEventHandler::create(Box::new(move |web, _| {
                let Some(web) = web else { return Ok(()) };
                let url = text(|p| web.Source(p))?;
                {
                    let mut state = page.state.borrow_mut();
                    (state.url, state.fresh) = (url.clone(), false);
                }
                (page.send)(PageEvent::Url(url));
                Ok(())
            }));
            web.add_SourceChanged(&on_address, &mut token)?;

            let send = self.send.clone();
            let on_history = HistoryChangedEventHandler::create(Box::new(move |web, _| {
                let Some(web) = web else { return Ok(()) };
                let (back, forward) = (flag(|p| web.CanGoBack(p)), flag(|p| web.CanGoForward(p)));
                send(PageEvent::History { back, forward });
                Ok(())
            }));
            web.add_HistoryChanged(&on_history, &mut token)?;

            // wry decides about popups a moment later but does not say whether a click caused them.
            let state = self.state.clone();
            let on_popup = NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    state.borrow_mut().popups.push_back(flag(|p| args.IsUserInitiated(p)));
                }
                Ok(())
            }));
            web.add_NewWindowRequested(&on_popup, &mut token)?;

            let send = self.send.clone();
            let on_full = ContainsFullScreenElementChangedEventHandler::create(Box::new(move |web, _| {
                let Some(web) = web else { return Ok(()) };
                send(PageEvent::Fullscreen(flag(|p| web.ContainsFullScreenElement(p))));
                Ok(())
            }));
            web.add_ContainsFullScreenElementChanged(&on_full, &mut token)?;

            let send = self.send.clone();
            let web15: ICoreWebView2_15 = web.cast()?;
            let on_icon = FaviconChangedEventHandler::create(Box::new(move |web, _| {
                let Some(web) = web else { return Ok(()) };
                send(PageEvent::Icon(text(|p| web.cast::<ICoreWebView2_15>()?.FaviconUri(p))?));
                Ok(())
            }));
            web15.add_FaviconChanged(&on_icon, &mut token)
        }
    }

    unsafe fn on_request(&self, env: &ICoreWebView2Environment, args: &ICoreWebView2WebResourceRequestedEventArgs) -> Result<()> {
        unsafe {
            let request = args.Request()?;
            let url = text(|p| request.Uri(p))?;
            let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
            args.ResourceContext(&mut context)?;
            let page = self.url();
            let kind = match context {
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT if url == page => "document",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => "sub_frame",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "stylesheet",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "media",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => "font",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => "xhr",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => "websocket",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => "ping",
                _ => "other",
            };
            // A frame that arrives at once would miss its script. The engine aborts a page that is held this way.
            if kind == "sub_frame" && self.state.borrow().registering > 0 {
                let frame = args.GetDeferral()?;
                self.state.borrow_mut().held.push(frame);
            }
            let shield = self.shield.borrow();
            if kind == "document" {
                if shield.trackers_on {
                    request.Headers()?.SetHeader(w!("Sec-GPC"), w!("1"))?;
                }
                return Ok(());
            }
            let Verdict::Stub { mime, body, tracker } = shield.check(&url, &page, kind) else {
                return Ok(());
            };
            // Cross-origin loads only count as successful if the answer allows the asking site by name.
            let origin = text(|p| request.Headers()?.GetHeader(w!("Origin"), p))
                .unwrap_or_else(|_| url::Url::parse(&page).map(|u| u.origin().ascii_serialization()).unwrap_or_default());
            let headers = format!(
                "Content-Type: {mime}\r\nAccess-Control-Allow-Origin: {origin}\r\nAccess-Control-Allow-Credentials: true\r\nCross-Origin-Resource-Policy: cross-origin"
            );
            let stream = SHCreateMemStream(Some(&body));
            let response = env.CreateWebResourceResponse(stream.as_ref(), 200, w!("OK"), &HSTRING::from(headers))?;
            args.SetResponse(&response)?;
            (self.send)(PageEvent::Blocked { url, tracker });
            Ok(())
        }
    }
}

/// Browser shortcuts have to work no matter which web view has the keyboard.
pub fn shortcuts(view: &WebView, send: impl Fn(Shortcut) + 'static) {
    let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| unsafe {
        let Some(args) = args else { return Ok(()) };
        let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
        args.KeyEventKind(&mut kind)?;
        if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN {
            return Ok(());
        }
        let mut key = 0;
        args.VirtualKey(&mut key)?;
        let held = |k: VIRTUAL_KEY| GetKeyState(k.0 as i32) < 0;
        if let Some(shortcut) = shortcut(VIRTUAL_KEY(key as u16), held(VK_CONTROL), held(VK_SHIFT), held(VK_MENU)) {
            args.SetHandled(true)?;
            send(shortcut);
        }
        Ok(())
    }));
    let _ = unsafe { view.controller().add_AcceleratorKeyPressed(&handler, &mut 0) };
}

fn shortcut(key: VIRTUAL_KEY, ctrl: bool, shift: bool, alt: bool) -> Option<Shortcut> {
    Some(match (ctrl, shift, alt, key) {
        (true, false, false, VK_T) => Shortcut::NewTab,
        (true, true, false, VK_T) => Shortcut::Reopen,
        (true, false, false, VK_W) => Shortcut::CloseTab,
        (true, false, false, VK_TAB) => Shortcut::Next,
        (true, true, false, VK_TAB) => Shortcut::Previous,
        (true, false, false, VK_L) | (false, false, true, VK_D) => Shortcut::Address,
        (true, false, false, VK_R) | (false, false, false, VK_F5) => Shortcut::Reload,
        (true, false, false, VK_D) => Shortcut::Bookmark,
        (false, false, true, VK_LEFT) => Shortcut::Back,
        (false, false, true, VK_RIGHT) => Shortcut::Forward,
        (true, false, false, VIRTUAL_KEY(n @ 0x31..=0x39)) => Shortcut::Tab(n as usize - 0x31),
        _ => return None,
    })
}

/// The engine remembers extensions by itself. `view` can be any that shares the profile of the sites.
fn profile(view: &WebView) -> Result<ICoreWebView2Profile7> {
    unsafe { view.webview().cast::<ICoreWebView2_13>()?.Profile()?.cast() }
}

/// Finds an installed extension. `None` if the engine does not know it.
fn with_extension(view: &WebView, id: &str, act: impl FnOnce(Option<ICoreWebView2BrowserExtension>) + 'static) -> Result<()> {
    let id = id.to_string();
    let found = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |_, list| {
        let mut count = 0;
        if let Some(list) = &list {
            unsafe { list.Count(&mut count)? };
        }
        let mut all = (0..count).filter_map(|i| unsafe { list.as_ref()?.GetValueAtIndex(i).ok() });
        act(all.find(|e| text(|p| unsafe { e.Id(p) }).is_ok_and(|found| found == id)));
        Ok(())
    }));
    unsafe { profile(view)?.GetBrowserExtensions(&found) }
}

/// Answers with the id that the engine gave the extension.
pub fn add_extension(view: &WebView, _: &Extension, folder: &Path, done: impl Fn(std::result::Result<String, String>) + 'static) {
    let done = Rc::new(done);
    let finished = done.clone();
    let added = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |result, extension| {
        let id = result.and_then(|_| text(|p| unsafe { extension.ok_or_else(windows::core::Error::empty)?.Id(p) }));
        finished(id.map_err(|e| e.message()));
        Ok(())
    }));
    if let Err(e) = profile(view).and_then(|p| unsafe { p.AddBrowserExtension(&HSTRING::from(folder), &added) }) {
        done(Err(e.message()));
    }
}

pub fn enable_extension(view: &WebView, extension: &Extension, _: &Path, on: bool, done: impl Fn(std::result::Result<String, String>) + 'static) {
    let id = extension.id.clone();
    let act = move |found: Option<ICoreWebView2BrowserExtension>| {
        let handler = BrowserExtensionEnableCompletedHandler::create(Box::new(|_| Ok(())));
        let result = found.ok_or("ext_missing".to_string());
        done(result.and_then(|e| unsafe { e.Enable(on, &handler) }.map(|_| id).map_err(|e| e.message())));
    };
    let _ = with_extension(view, &extension.id, act);
}

pub fn remove_extension(view: &WebView, extension: &Extension) {
    let handler = BrowserExtensionRemoveCompletedHandler::create(Box::new(|_| Ok(())));
    let _ = with_extension(view, &extension.id, move |found| {
        let _ = found.map(|e| unsafe { e.Remove(&handler) });
    });
}

pub fn extension_page(extension: &Extension, path: &str) -> Option<String> {
    (!extension.id.is_empty()).then(|| format!("chrome-extension://{}/{path}", extension.id))
}

/// Tells when the user clicks somewhere else.
pub fn on_blur(view: &WebView, left: impl Fn() + 'static) {
    let handler = FocusChangedEventHandler::create(Box::new(move |_, _| {
        left();
        Ok(())
    }));
    let _ = unsafe { view.controller().add_LostFocus(&handler, &mut 0) };
}

/// Lets the user choose a packed extension, or an unpacked one's folder.
pub fn pick(window: &Window, folder: bool) -> Option<PathBuf> {
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        if folder {
            dialog.SetOptions(dialog.GetOptions().ok()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        } else {
            let kinds = [COMDLG_FILTERSPEC { pszName: w!("Chrome (*.crx, *.zip)"), pszSpec: w!("*.crx;*.zip") }];
            dialog.SetFileTypes(&kinds).ok()?;
        }
        dialog.Show(Some(HWND(window.hwnd() as _))).ok()?;
        let path = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let picked = path.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(path.0 as _));
        picked
    }
}

pub fn closed(_: &WebView) {}

/// Reported by its own event here, see `attach`.
pub fn history(_: &WebView) -> Option<(bool, bool)> {
    None
}

/// The tab just went out of sight.
pub fn idle(view: &WebView) {
    let _ = view.set_memory_usage_level(wry::MemoryUsageLevel::Low);
}

pub fn wake(view: &WebView) {
    let _ = view.set_memory_usage_level(wry::MemoryUsageLevel::Normal);
}

/// Freezes a hidden page, unless it is playing sound. Showing it again resumes it.
pub fn sleep(view: &WebView) -> bool {
    let web = view.webview();
    let audible = web.cast::<ICoreWebView2_8>().is_ok_and(|w| flag(|p| unsafe { w.IsDocumentPlayingAudio(p) }));
    if audible {
        return false;
    }
    let done = TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(())));
    web.cast::<ICoreWebView2_3>().and_then(|w| unsafe { w.TrySuspend(&done) }).is_ok()
}

/// Lets Windows take back the memory of a frozen page when others need it; what is not taken is simply picked up again.
/// Processes that also draw a part of another tab are left alone.
pub fn release(view: &WebView) {
    let _ = release_processes(&view.webview());
}

fn release_processes(web: &ICoreWebView2) -> Result<()> {
    unsafe {
        let mut own = 0;
        web.cast::<ICoreWebView2_20>()?.FrameId(&mut own)?;
        let env = web.cast::<ICoreWebView2_2>()?.Environment()?.cast::<ICoreWebView2Environment13>()?;
        env.GetProcessExtendedInfos(&GetProcessExtendedInfosCompletedHandler::create(Box::new(move |_, list| {
            let Some(list) = list else { return Ok(()) };
            let mut count = 0;
            list.Count(&mut count)?;
            for i in 0..count {
                let process = list.GetValueAtIndex(i)?;
                let frames = process.AssociatedFrameInfos()?.GetIterator()?;
                let (mut some, mut only) = (false, true);
                while flag(|p| frames.HasCurrent(p)) {
                    let mut frame = frames.GetCurrent()?.cast::<ICoreWebView2FrameInfo2>()?;
                    while let Ok(parent) = frame.ParentFrameInfo() {
                        frame = parent.cast()?;
                    }
                    let mut page = 0;
                    frame.FrameId(&mut page)?;
                    (some, only) = (true, only && page == own);
                    frames.MoveNext(&mut BOOL::default())?;
                }
                if some && only {
                    let mut id = 0;
                    process.ProcessInfo()?.ProcessId(&mut id)?;
                    let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA, false, id as u32)?;
                    let _ = (EmptyWorkingSet(process), CloseHandle(process));
                }
            }
            Ok(())
        })))
    }
}

/// Removes the system title bar but keeps its borders, shadow, rounded corners and snapping.
pub fn frame(window: &Window) {
    unsafe extern "system" fn procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
        unsafe {
            if message != WM_NCCALCSIZE || w.0 == 0 {
                return DefSubclassProc(hwnd, message, w, l);
            }
            let area = &raw mut (*(l.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0];
            let top = (*area).top;
            let result = DefSubclassProc(hwnd, message, w, l);
            let dpi = GetDpiForWindow(hwnd);
            // A maximized window hangs over the screen edge by the width of its border.
            let hidden = GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
            (*area).top = top + if IsZoomed(hwnd).as_bool() { hidden } else { 0 };
            result
        }
    }
    let hwnd = HWND(window.hwnd() as _);
    unsafe {
        let _ = SetWindowSubclass(hwnd, Some(procedure), 1, 0);
        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);
    }
}

pub fn data_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA")).join("Risha")
}

fn pipe() -> String {
    format!(r"\\.\pipe\risha-{}", std::env::var("USERNAME").unwrap_or_default())
}

/// Passes the addresses to a Risha that is already running, if there is one.
pub fn hand_over(urls: &[String]) -> bool {
    let Ok(mut running) = File::options().write(true).open(pipe()) else { return false };
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    // An empty line just brings the window to the front.
    writeln!(running, "{}", urls.join("\n")).is_ok()
}

pub fn listen(send: impl Fn(String) + Send + 'static) {
    std::thread::spawn(move || {
        let mode = PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
        loop {
            let server = unsafe { CreateNamedPipeW(&HSTRING::from(pipe()), PIPE_ACCESS_INBOUND, mode, 1, 0, 4096, 0, None) };
            if server.is_invalid() {
                return;
            }
            let _ = unsafe { ConnectNamedPipe(server, None) };
            let mut text = String::new();
            let file = unsafe { File::from_raw_handle(server.0) };
            if file.take(64 * 1024).read_to_string(&mut text).is_ok() {
                text.lines().for_each(|line| send(line.into()));
            }
        }
    });
}

/// The picture of an installed browser, from the program that Windows lists for it.
pub fn browser_icon(name: &str) -> Option<String> {
    const SIZE: i32 = 48;
    let clients = w!(r"Software\Clients\StartMenuInternet");
    let mut place = [0u16; 512];
    let found = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().any(|root| unsafe {
        let mut list = HKEY::default();
        if RegOpenKeyExW(root, clients, None, KEY_READ, &mut list).is_err() {
            return false;
        }
        let found = (0..).map_while(|i| {
            let (mut key, mut len) = ([0u16; 256], 256);
            RegEnumKeyExW(list, i, Some(PWSTR(key.as_mut_ptr())), &mut len, None, None, None, None).ok().ok()?;
            Some(String::from_utf16_lossy(&key[..len as usize]))
        });
        let found = found.filter(|key| import::is_browser(key, name)).any(|key| {
            let (key, mut size) = (HSTRING::from(format!(r"{key}\DefaultIcon")), size_of_val(&place) as u32);
            RegGetValueW(list, &key, None, RRF_RT_REG_SZ, None, Some(place.as_mut_ptr().cast()), Some(&mut size)).is_ok()
        });
        let _ = RegCloseKey(list);
        found
    });
    let place = String::from_utf16_lossy(&place).trim_end_matches('\0').to_string();
    let (file, index) = place.rsplit_once(',').filter(|_| found)?;
    let mut path = [0u16; 260];
    path.iter_mut().zip(file.trim_matches('"').encode_utf16().take(259)).for_each(|(to, from)| *to = from);

    // An .ico file: its header, then the picture with its transparency, then an empty mask.
    let mut pixels = vec![0u8; (SIZE * SIZE * 4) as usize];
    let mut info = BITMAPINFO::default();
    info.bmiHeader = BITMAPINFOHEADER { biSize: 40, biWidth: SIZE, biHeight: SIZE, biPlanes: 1, biBitCount: 32, ..Default::default() };
    unsafe {
        let mut icon = [HICON::default()];
        PrivateExtractIconsW(&path, index.trim().parse().ok()?, SIZE, SIZE, Some(&mut icon), None, 0);
        let mut parts = ICONINFO::default();
        GetIconInfo(icon[0], &mut parts).ok()?;
        let screen = GetDC(None);
        let lines = GetDIBits(screen, parts.hbmColor, 0, SIZE as u32, Some(pixels.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, screen);
        let _ = (DeleteObject(parts.hbmColor.into()), DeleteObject(parts.hbmMask.into()), DestroyIcon(icon[0]));
        if lines != SIZE {
            return None;
        }
    }
    let mask = vec![0u8; (SIZE * ((SIZE + 31) / 32 * 4)) as usize];
    let mut file = vec![0, 0, 1, 0, 1, 0, SIZE as u8, SIZE as u8, 0, 0, 1, 0, 32, 0];
    file.extend((40 + pixels.len() as u32 + mask.len() as u32).to_le_bytes());
    file.extend([22, 0, 0, 0, 40, 0, 0, 0]);
    file.extend([SIZE.to_le_bytes(), (SIZE * 2).to_le_bytes(), [1, 0, 32, 0]].concat());
    file.extend([0; 24]);
    file.extend(pixels.into_iter().chain(mask));
    Some(format!("data:image/x-icon;base64,{}", BASE64_STANDARD.encode(file)))
}

/// Registers Risha as a browser and opens the page where the user makes it the default;
/// Windows does not let a program choose itself.
pub fn set_default() -> std::result::Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?.display().to_string();
    let set = |key: &str, name: &str, value: &str| {
        let data: Vec<u16> = value.encode_utf16().chain([0]).collect();
        let (key, name) = (HSTRING::from(key), HSTRING::from(name));
        let size = (data.len() * 2) as u32;
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &key, &name, REG_SZ.0, Some(data.as_ptr().cast()), size) }.ok()
    };
    let app = r"Software\Clients\StartMenuInternet\Risha";
    let class = r"Software\Classes\RishaURL";
    let run = || -> Result<()> {
        for (key, name, value) in [
            (app.into(), "", "Risha".into()),
            (format!(r"{app}\DefaultIcon"), "", format!("{exe},0")),
            (format!(r"{app}\shell\open\command"), "", format!("\"{exe}\"")),
            (format!(r"{app}\Capabilities"), "ApplicationName", "Risha".into()),
            (format!(r"{app}\Capabilities"), "ApplicationDescription", "Risha".into()),
            (format!(r"{app}\Capabilities"), "ApplicationIcon", format!("{exe},0")),
            (format!(r"{app}\Capabilities\URLAssociations"), "http", "RishaURL".into()),
            (format!(r"{app}\Capabilities\URLAssociations"), "https", "RishaURL".into()),
            (format!(r"{app}\Capabilities\FileAssociations"), ".htm", "RishaURL".into()),
            (format!(r"{app}\Capabilities\FileAssociations"), ".html", "RishaURL".into()),
            (class.into(), "", "Risha".into()),
            (class.into(), "URL Protocol", String::new()),
            (format!(r"{class}\DefaultIcon"), "", format!("{exe},0")),
            (format!(r"{class}\shell\open\command"), "", format!("\"{exe}\" \"%1\"")),
            (r"Software\RegisteredApplications".into(), "Risha", format!(r"{app}\Capabilities")),
        ] {
            set(&key, name, &value)?;
        }
        Ok(())
    };
    run().map_err(|e| e.to_string())?;
    let page = w!("ms-settings:defaultapps?registeredAppUser=Risha");
    unsafe { ShellExecuteW(None, w!("open"), page, None, None, SW_SHOWNORMAL) };
    Ok("default_windows".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_do_not_steal_typing() {
        assert_eq!(shortcut(VK_T, true, false, false), Some(Shortcut::NewTab));
        assert_eq!(shortcut(VIRTUAL_KEY(0x39), true, false, false), Some(Shortcut::Tab(8)));
        // AltGr arrives as Ctrl+Alt and types letters on many layouts.
        assert_eq!(shortcut(VK_L, true, false, true), None);
        assert_eq!(shortcut(VK_T, false, false, false), None);
    }
}

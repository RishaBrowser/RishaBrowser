//! Everything that talks to macOS directly.

pub use crate::webkit::{Page, prepare};
use crate::{PageEvent, Shortcut, TRIAL, extensions::Extension};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use block2::RcBlock;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyClass, NSObject, NSObjectProtocol, ProtocolObject},
    sel,
};
use objc2_app_kit::{
    NSApplication, NSBitmapImageFileType, NSBitmapImageRep, NSEvent, NSEventMask, NSEventModifierFlags, NSModalResponseOK, NSOpenPanel, NSWindowOrderingMode, NSWorkspace,
};
use objc2_foundation::{NSArray, NSBundle, NSDictionary, NSError, NSString, NSURL, NSURLRequest};
use objc2_web_kit::{
    WKContentRuleList, WKContentRuleListStore, WKUserContentController, WKUserScript, WKUserScriptInjectionTime, WKWebExtension,
    WKWebExtensionContext, WKWebExtensionContextPermissionStatus, WKWebExtensionController, WKWebExtensionControllerConfiguration,
    WKWebExtensionControllerDelegate, WKWebExtensionTab, WKWebExtensionWindow, WKWebView, WKWebViewConfiguration, WKWebsiteDataStore,
};
use std::{
    cell::{OnceCell, RefCell},
    path::{Path, PathBuf},
    ptr::NonNull,
    rc::Rc,
};
use tao::{
    dpi::LogicalPosition,
    platform::macos::WindowBuilderExtMacOS,
    window::{Window, WindowBuilder},
};
use wry::{BackgroundThrottlingPolicy, WebView, WebViewBuilder, WebViewBuilderExtMacos, WebViewExtMacOS};

pub type Manager = Retained<WKUserContentController>;
pub type Rules = Retained<WKContentRuleList>;
pub type Handle = Retained<WKWebView>;

/// Tabs share the title bar with the system's window buttons.
pub fn window(builder: WindowBuilder) -> WindowBuilder {
    builder
        .with_titlebar_transparent(true)
        .with_title_hidden(true)
        .with_fullsize_content_view(true)
        .with_traffic_light_inset(LogicalPosition::new(14.0, 21.0))
}

pub fn frame(_: &Window) {}

pub fn build(builder: WebViewBuilder, window: &Window, first: Option<&WebView>, url: &str) -> wry::Result<WebView> {
    let mut builder = builder.with_background_throttling(BackgroundThrottlingPolicy::Suspend);
    // Not for the interface itself, which extensions must not reach.
    if first.is_some() && let Some(configuration) = with_extensions(url) {
        builder = builder.with_webview_configuration(configuration);
    }
    builder.build_as_child(window)
}

/// The tabs as macOS wants them described to extensions. The last one in `order` is the one on screen.
#[derive(Default)]
struct Extensions {
    controller: OnceCell<Option<(Retained<WKWebExtensionController>, Retained<Tabs>)>>,
    loaded: RefCell<Vec<(String, Retained<WKWebExtensionContext>)>>,
    tabs: RefCell<Vec<Retained<Tab>>>,
}

thread_local!(static EXTENSIONS: Extensions = Extensions::default());

define_class!(
    // SAFETY: NSObject has no requirements for subclasses, and `Tab` does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Handle]
    struct Tab;

    unsafe impl NSObjectProtocol for Tab {}

    unsafe impl WKWebExtensionTab for Tab {
        #[unsafe(method_id(webViewForWebExtensionContext:))]
        fn web_view(&self, _: &WKWebExtensionContext) -> Option<Retained<WKWebView>> {
            Some(self.ivars().clone())
        }

        #[unsafe(method_id(windowForWebExtensionContext:))]
        fn window(&self, _: &WKWebExtensionContext) -> Option<Retained<ProtocolObject<dyn WKWebExtensionWindow>>> {
            tabs_window()
        }

        #[unsafe(method(isSelectedForWebExtensionContext:))]
        fn is_selected(&self, _: &WKWebExtensionContext) -> bool {
            active_tab().is_some_and(|t| std::ptr::eq(&*t, self))
        }
    }
);

define_class!(
    /// The one window there is, which also answers the controller's questions.
    // SAFETY: NSObject has no requirements for subclasses, and `Tabs` does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    struct Tabs;

    unsafe impl NSObjectProtocol for Tabs {}

    unsafe impl WKWebExtensionWindow for Tabs {
        #[unsafe(method_id(tabsForWebExtensionContext:))]
        fn tabs(&self, _: &WKWebExtensionContext) -> Retained<NSArray<ProtocolObject<dyn WKWebExtensionTab>>> {
            let tabs = EXTENSIONS.with(|e| e.tabs.borrow().clone());
            NSArray::from_retained_slice(&tabs.into_iter().map(ProtocolObject::from_retained).collect::<Vec<_>>())
        }

        #[unsafe(method_id(activeTabForWebExtensionContext:))]
        fn active(&self, _: &WKWebExtensionContext) -> Option<Retained<ProtocolObject<dyn WKWebExtensionTab>>> {
            active_tab().map(ProtocolObject::from_retained)
        }

        #[unsafe(method(isPrivateForWebExtensionContext:))]
        fn is_private(&self, _: &WKWebExtensionContext) -> bool {
            TRIAL
        }
    }

    unsafe impl WKWebExtensionControllerDelegate for Tabs {
        #[unsafe(method_id(webExtensionController:openWindowsForExtensionContext:))]
        fn windows(
            &self,
            _: &WKWebExtensionController,
            _: &WKWebExtensionContext,
        ) -> Retained<NSArray<ProtocolObject<dyn WKWebExtensionWindow>>> {
            NSArray::from_retained_slice(&tabs_window().into_iter().collect::<Vec<_>>())
        }

        #[unsafe(method_id(webExtensionController:focusedWindowForExtensionContext:))]
        fn focused(
            &self,
            _: &WKWebExtensionController,
            _: &WKWebExtensionContext,
        ) -> Option<Retained<ProtocolObject<dyn WKWebExtensionWindow>>> {
            tabs_window()
        }
    }
);

fn active_tab() -> Option<Retained<Tab>> {
    EXTENSIONS.with(|e| e.tabs.borrow().last().cloned())
}

fn tabs_window() -> Option<Retained<ProtocolObject<dyn WKWebExtensionWindow>>> {
    EXTENSIONS.with(|e| Some(ProtocolObject::from_retained(e.controller.get()?.as_ref()?.1.clone())))
}

/// Made for the first extension. `None` before macOS 15.4, which has no extensions for other apps.
fn controller() -> Option<Retained<WKWebExtensionController>> {
    EXTENSIONS.with(|e| {
        let make = || {
            AnyClass::get(c"WKWebExtensionController")?;
            let mtm = MainThreadMarker::new().expect("main thread");
            let settings = unsafe {
                if TRIAL {
                    WKWebExtensionControllerConfiguration::nonPersistentConfiguration(mtm)
                } else {
                    WKWebExtensionControllerConfiguration::defaultConfiguration(mtm)
                }
            };
            let made = unsafe { WKWebExtensionController::initWithConfiguration(WKWebExtensionController::alloc(mtm), &settings) };
            let tabs: Retained<Tabs> = unsafe { msg_send![super(Tabs::alloc(mtm).set_ivars(())), init] };
            unsafe { made.setDelegate(Some(ProtocolObject::from_ref(&*tabs))) };
            Some((made, tabs))
        };
        e.controller.get_or_init(make).as_ref().map(|(controller, _)| controller.clone())
    })
}

/// How a page has to be set up for extensions to see it. An extension's own pages need its own setup.
fn with_extensions(url: &str) -> Option<Retained<WKWebViewConfiguration>> {
    let (controller, own) = EXTENSIONS.with(|e| {
        let controller = e.controller.get()?.as_ref()?.0.clone();
        let own = e.loaded.borrow().iter().find(|(_, c)| url.starts_with(&base(c))).map(|(_, c)| c.clone());
        Some((controller, own))
    })?;
    if let Some(context) = own {
        return unsafe { context.webViewConfiguration() };
    }
    let mtm = MainThreadMarker::new()?;
    unsafe {
        let configuration = WKWebViewConfiguration::new(mtm);
        if TRIAL {
            configuration.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
        }
        configuration.setWebExtensionController(Some(&controller));
        Some(configuration)
    }
}

fn base(context: &WKWebExtensionContext) -> String {
    unsafe { context.baseURL() }.absoluteString().map(|s| s.to_string()).unwrap_or_default()
}

/// Only called for what the user has confirmed, so everything the extension asks for is granted.
pub fn add_extension(_: &WebView, extension: &Extension, folder: &Path, done: impl Fn(Result<String, String>) + 'static) {
    let Some(controller) = controller() else {
        return done(Err("ext_macos".into()));
    };
    let mtm = MainThreadMarker::new().expect("main thread");
    let name = extension.folder.clone();
    unload(&name);
    let ready = RcBlock::new(move |found: *mut WKWebExtension, error: *mut NSError| {
        let Some(found) = (unsafe { found.as_ref() }) else {
            return done(Err(unsafe { error.as_ref() }.map(|e| e.localizedDescription().to_string()).unwrap_or_default()));
        };
        let result = unsafe {
            let context = WKWebExtensionContext::contextForExtension(found);
            // Its saved data is found again by this name.
            context.setUniqueIdentifier(&NSString::from_str(&name));
            context.setHasAccessToPrivateData(TRIAL);
            let granted = WKWebExtensionContextPermissionStatus::GrantedExplicitly;
            for permission in found.requestedPermissions().iter() {
                context.setPermissionStatus_forPermission(granted, &permission);
            }
            for pattern in found.allRequestedMatchPatterns().iter() {
                context.setPermissionStatus_forMatchPattern(granted, &pattern);
            }
            controller.loadExtensionContext_error(&context).map(|_| context)
        };
        done(match result {
            Ok(context) => {
                EXTENSIONS.with(|e| e.loaded.borrow_mut().push((name.clone(), context)));
                Ok(name.clone())
            }
            Err(e) => Err(e.localizedDescription().to_string()),
        });
    });
    let folder = NSURL::fileURLWithPath(&NSString::from_str(&folder.to_string_lossy()));
    unsafe { WKWebExtension::extensionWithResourceBaseURL_completionHandler(&folder, &ready, mtm) };
}

fn unload(folder: &str) {
    let gone = EXTENSIONS.with(|e| {
        let mut loaded = e.loaded.borrow_mut();
        loaded.iter().position(|(name, _)| name == folder).map(|i| loaded.remove(i).1)
    });
    if let (Some(context), Some(controller)) = (gone, controller()) {
        let _ = unsafe { controller.unloadExtensionContext_error(&context) };
    }
}

pub fn enable_extension(ui: &WebView, extension: &Extension, folder: &Path, on: bool, done: impl Fn(Result<String, String>) + 'static) {
    if on {
        return add_extension(ui, extension, folder, done);
    }
    unload(&extension.folder);
    done(Ok(extension.id.clone()));
}

pub fn remove_extension(_: &WebView, extension: &Extension) {
    unload(&extension.folder);
}

pub fn extension_page(extension: &Extension, path: &str) -> Option<String> {
    let context = EXTENSIONS.with(|e| e.loaded.borrow().iter().find(|(name, _)| *name == extension.folder).map(|(_, c)| c.clone()))?;
    Some(format!("{}/{path}", base(&context).trim_end_matches('/')))
}

/// shortcut: a popup closes with the next use of the toolbar, not with a click on the page.
pub fn on_blur(_: &WebView, _: impl Fn() + 'static) {}

/// Lets the user choose a packed extension, or an unpacked one's folder.
pub fn pick(_: &Window, folder: bool) -> Option<PathBuf> {
    let panel = NSOpenPanel::openPanel(MainThreadMarker::new()?);
    panel.setCanChooseDirectories(folder);
    panel.setCanChooseFiles(!folder);
    (panel.runModal() == NSModalResponseOK).then(|| panel.URL()?.path().map(|p| PathBuf::from(p.to_string())))?
}

pub fn raise(ui: &WebView) {
    let view = ui.webview();
    if let Some(parent) = unsafe { view.superview() } {
        parent.addSubview_positioned_relativeTo(&view, NSWindowOrderingMode::Above, None);
    }
}

pub fn manager(view: &WebView) -> Manager {
    view.manager()
}

pub fn handle(view: &WebView) -> Handle {
    view.webview().into_super()
}

pub fn load(view: &Handle, url: &str) {
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(url)) {
        unsafe { view.loadRequest(&NSURLRequest::requestWithURL(&url)) };
    }
}

pub fn add_script(manager: &Manager, source: &str) {
    let mtm = MainThreadMarker::new().expect("main thread");
    let script = unsafe {
        WKUserScript::initWithSource_injectionTime_forMainFrameOnly(
            WKUserScript::alloc(mtm),
            &NSString::from_str(source),
            WKUserScriptInjectionTime::AtDocumentStart,
            false,
        )
    };
    unsafe { manager.addUserScript(&script) };
}

pub fn clear_scripts(manager: &Manager) {
    unsafe { manager.removeAllUserScripts() };
}

pub fn add_rules(manager: &Manager, rules: &Rules) {
    unsafe { manager.addContentRuleList(rules) };
}

pub fn remove_rules(manager: &Manager, rules: &Rules) {
    unsafe { manager.removeContentRuleList(rules) };
}

/// Compiles a list and keeps the result in `folder`, or reads back the kept one when there is no `json`.
pub fn rules(folder: &Path, name: &str, json: Option<&str>, done: impl Fn(Result<Rules, String>) + 'static) {
    let mtm = MainThreadMarker::new().expect("main thread");
    let folder = NSURL::fileURLWithPath(&NSString::from_str(&folder.to_string_lossy()));
    let Some(store) = (unsafe { WKContentRuleListStore::storeWithURL(Some(&folder), mtm) }) else {
        return done(Err("no rule store".into()));
    };
    let block = RcBlock::new(move |list: *mut WKContentRuleList, error: *mut NSError| {
        let reason = || unsafe { error.as_ref() }.map(|e| e.localizedDescription().to_string()).unwrap_or_default();
        done(unsafe { Retained::retain(list) }.ok_or_else(reason));
    });
    let name = NSString::from_str(name);
    match json {
        Some(json) => unsafe {
            store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
                Some(&name),
                Some(&NSString::from_str(json)),
                Some(&block),
            )
        },
        None => unsafe { store.lookUpContentRuleListForIdentifier_completionHandler(Some(&name), Some(&block)) },
    }
}

/// Full-screen video gets a window of its own from macOS.
pub fn fullscreen(_: &WebView, _: Rc<dyn Fn(PageEvent)>) {}

pub fn history(view: &WebView) -> Option<(bool, bool)> {
    let view = view.webview();
    Some(unsafe { (view.canGoBack(), view.canGoForward()) })
}

/// WebKit throttles hidden pages by itself.
pub fn idle(_: &WebView) {}
/// Tells the extensions which tab is on screen.
pub fn wake(view: &WebView) {
    let Some(controller) = EXTENSIONS.with(|e| e.controller.get()?.as_ref().map(|(c, _)| c.clone())) else { return };
    let (shown, before) = (handle(view), active_tab());
    let known = EXTENSIONS.with(|e| {
        let mut tabs = e.tabs.borrow_mut();
        tabs.iter().position(|t| *t.ivars() == shown).map(|i| tabs.remove(i))
    });
    let new = known.is_none();
    let tab = known.unwrap_or_else(|| {
        let mtm = MainThreadMarker::new().expect("main thread");
        unsafe { msg_send![super(Tab::alloc(mtm).set_ivars(shown)), init] }
    });
    EXTENSIONS.with(|e| e.tabs.borrow_mut().push(tab.clone()));
    let before = before.as_ref().map(|t| ProtocolObject::from_ref(&**t));
    unsafe {
        if new {
            controller.didOpenTab(ProtocolObject::from_ref(&*tab));
        }
        controller.didActivateTab_previousActiveTab(ProtocolObject::from_ref(&*tab), before);
    }
}
pub fn closed(view: &WebView) {
    let gone = EXTENSIONS.with(|e| {
        let mut tabs = e.tabs.borrow_mut();
        let shown = handle(view);
        tabs.iter().position(|t| *t.ivars() == shown).map(|i| tabs.remove(i))
    });
    if let (Some(tab), Some(controller)) = (gone, controller()) {
        unsafe { controller.didCloseTab_windowIsClosing(ProtocolObject::from_ref(&*tab), false) };
    }
}
pub fn sleep(_: &WebView) -> bool {
    true
}

pub fn release(_: &WebView) {}

/// The picture of an installed browser, from its app.
pub fn browser_icon(name: &str) -> Option<String> {
    let folders = ["/Applications".into(), PathBuf::from(std::env::var_os("HOME")?).join("Applications")];
    let apps = folders.iter().filter_map(|f| std::fs::read_dir(f).ok()).flatten().flatten().map(|e| e.path());
    let app = apps
        .filter(|a| a.extension().is_some_and(|e| e == "app"))
        .filter(|a| a.file_stem().is_some_and(|s| crate::import::is_browser(&s.to_string_lossy(), name)))
        // "Arc" is also in "Archive Utility".
        .min_by_key(|a| a.as_os_str().len())?;
    let tiff = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(app.to_str()?)).TIFFRepresentation()?;
    let sizes = NSBitmapImageRep::imageRepsWithData(&tiff);
    let sizes = sizes.iter().filter_map(|r| r.downcast::<NSBitmapImageRep>().ok());
    let picture = sizes.filter(|r| r.pixelsWide() >= 48).min_by_key(|r| r.pixelsWide())?;
    let png = unsafe { picture.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }?;
    Some(format!("data:image/png;base64,{}", BASE64_STANDARD.encode(png.to_vec())))
}

/// Without a menu bar of its own the app has to route the editing keys too.
pub fn shortcuts(_: &WebView, send: impl Fn(Shortcut) + 'static) {
    let monitor = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
        let key = unsafe { event.as_ref() };
        let flags = key.modifierFlags();
        let command = flags.contains(NSEventModifierFlags::Command);
        let shift = flags.contains(NSEventModifierFlags::Shift);
        let control = flags.contains(NSEventModifierFlags::Control);
        let text = key.charactersIgnoringModifiers().map(|s| s.to_string().to_lowercase()).unwrap_or_default();
        let edit = match (command, text.as_str()) {
            (true, "c") => Some(sel!(copy:)),
            (true, "v") => Some(sel!(paste:)),
            (true, "x") => Some(sel!(cut:)),
            (true, "a") => Some(sel!(selectAll:)),
            (true, "z") if shift => Some(sel!(redo:)),
            (true, "z") => Some(sel!(undo:)),
            (true, "q") => Some(sel!(terminate:)),
            _ => None,
        };
        if let (Some(action), Some(mtm)) = (edit, MainThreadMarker::new()) {
            if unsafe { NSApplication::sharedApplication(mtm).sendAction_to_from(action, None, None) } {
                return std::ptr::null_mut();
            }
        }
        let shortcut = match (command, control, text.as_str()) {
            (true, false, "t") if shift => Shortcut::Reopen,
            (true, false, "t") => Shortcut::NewTab,
            (true, false, "w") => Shortcut::CloseTab,
            (true, false, "l") => Shortcut::Address,
            (true, false, "r") => Shortcut::Reload,
            (true, false, "d") => Shortcut::Bookmark,
            (true, false, "[") => Shortcut::Back,
            (true, false, "]") => Shortcut::Forward,
            // Shift+Tab arrives as its own control character.
            (false, true, "\t") => Shortcut::Next,
            (false, true, "\u{19}") => Shortcut::Previous,
            (true, false, digit) if matches!(digit.as_bytes(), [b'1'..=b'9']) => {
                Shortcut::Tab((digit.as_bytes()[0] - b'1') as usize)
            }
            _ => return event.as_ptr(),
        };
        send(shortcut);
        std::ptr::null_mut()
    });
    let monitor = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &monitor) };
    // It lives as long as the app.
    std::mem::forget(monitor);
}

pub fn data_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").expect("HOME")).join("Library/Application Support/Risha")
}

/// macOS keeps apps to one instance and delivers links as events.
pub fn hand_over(_: &[String]) -> bool {
    false
}
pub fn listen(_: impl Fn(String) + Send + 'static) {}

/// macOS asks the user to confirm.
pub fn set_default() -> Result<String, String> {
    let app = NSBundle::mainBundle().bundleURL();
    if app.pathExtension().is_none_or(|e| e.to_string() != "app") {
        return Err("default_app".into());
    }
    for scheme in ["http", "https"] {
        NSWorkspace::sharedWorkspace().setDefaultApplicationAtURL_toOpenURLsWithScheme_completionHandler(
            &app,
            &NSString::from_str(scheme),
            None,
        );
    }
    Ok("default_macos".into())
}

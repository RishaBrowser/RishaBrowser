//! Everything that talks to Linux, GTK and WebKitGTK directly.

pub use crate::webkit::{Page, prepare};
use crate::{
    PageEvent, Shortcut,
    extensions::{self, Extension},
};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use gtk::{gdk, gio, glib, prelude::*};
use std::{
    cell::RefCell,
    ffi::CString,
    fs,
    io::{Read, Write},
    os::unix::{ffi::OsStrExt, net::{UnixListener, UnixStream}},
    path::{Path, PathBuf},
    process::Command,
    rc::Rc,
};
use tao::{
    platform::unix::WindowExtUnix,
    window::{Window, WindowBuilder},
};
use webkit2gtk::{
    UserContentInjectedFrames, UserContentManager, UserContentManagerExt, UserScript, UserScriptInjectionTime, UserStyleLevel,
    UserStyleSheet, WebViewExt, ffi,
};
use wry::{WebView, WebViewBuilder, WebViewBuilderExtUnix, WebViewExtUnix};

pub type Manager = UserContentManager;
pub type Handle = webkit2gtk::WebView;

/// A compiled list. It is kept until the browser closes, so it is never released.
pub struct Rules(*mut ffi::WebKitUserContentFilter);

thread_local!(static AREA: RefCell<Option<gtk::Fixed>> = const { RefCell::new(None) });

pub fn window(builder: WindowBuilder) -> WindowBuilder {
    builder
}

/// The container that lets web views overlap.
pub fn frame(window: &Window) {
    let area = gtk::Fixed::new();
    window.default_vbox().expect("window content").pack_start(&area, true, true, 0);
    area.show_all();
    AREA.set(Some(area));
}

pub fn build(builder: WebViewBuilder, _: &Window, _: Option<&WebView>, _: &str) -> wry::Result<WebView> {
    AREA.with_borrow(|area| builder.build_gtk(area.as_ref().expect("frame comes first")))
}

pub fn raise(ui: &WebView) {
    if let Some(surface) = WidgetExt::window(&ui.webview()) {
        surface.raise();
    }
}

pub fn manager(view: &WebView) -> Manager {
    let manager = view.webview().user_content_manager().expect("content manager");
    EXTENSIONS.with_borrow(|all| all.iter().flat_map(|e| &e.styles).for_each(|s| manager.add_style_sheet(s)));
    add_extension_scripts(&manager);
    manager
}

/// What an extension adds to pages. WebKitGTK can read extensions but not run them, so their background
/// pages, popups and options do not exist here.
struct Loaded {
    folder: String,
    scripts: Vec<UserScript>,
    styles: Vec<UserStyleSheet>,
}

thread_local!(static EXTENSIONS: RefCell<Vec<Loaded>> = const { RefCell::new(vec![]) });

fn add_extension_scripts(manager: &Manager) {
    EXTENSIONS.with_borrow(|all| all.iter().flat_map(|e| &e.scripts).for_each(|s| manager.add_script(s)));
}

pub fn add_extension(ui: &WebView, extension: &Extension, folder: &Path, done: impl Fn(Result<String, String>) + 'static) {
    remove_extension(ui, extension);
    let mut loaded = Loaded { folder: extension.folder.clone(), scripts: vec![], styles: vec![] };
    for file in extensions::page_files(folder) {
        let frames = if file.all_frames { UserContentInjectedFrames::AllFrames } else { UserContentInjectedFrames::TopFrame };
        let time = if file.at_start { UserScriptInjectionTime::Start } else { UserScriptInjectionTime::End };
        let list = |l: &[String]| l.iter().map(|s| s.replace('\0', "")).collect::<Vec<_>>();
        let (allow, block) = (list(&file.allow), list(&file.block));
        let (allow, block): (Vec<_>, Vec<_>) = (allow.iter().map(|s| &**s).collect(), block.iter().map(|s| &**s).collect());
        // Every extension gets a world of its own, away from the page and from other extensions.
        if file.css {
            loaded.styles.push(UserStyleSheet::for_world(&file.source, frames, UserStyleLevel::Author, &loaded.folder, &allow, &block));
        } else {
            loaded.scripts.push(UserScript::for_world(&file.source, frames, time, &loaded.folder, &allow, &block));
        }
    }
    if loaded.scripts.is_empty() && loaded.styles.is_empty() {
        return done(Err("ext_pages_only".into()));
    }
    EXTENSIONS.with_borrow_mut(|all| all.push(loaded));
    done(Ok(extension.folder.clone()));
}

pub fn enable_extension(ui: &WebView, extension: &Extension, folder: &Path, on: bool, done: impl Fn(Result<String, String>) + 'static) {
    if on {
        return add_extension(ui, extension, folder, done);
    }
    remove_extension(ui, extension);
    done(Ok(extension.id.clone()));
}

/// Pages that are already open keep it until they are closed.
pub fn remove_extension(_: &WebView, extension: &Extension) {
    EXTENSIONS.with_borrow_mut(|all| all.retain(|e| e.folder != extension.folder));
}

pub fn extension_page(_: &Extension, _: &str) -> Option<String> {
    None
}
pub fn on_blur(_: &WebView, _: impl Fn() + 'static) {}
pub fn closed(_: &WebView) {}

/// Lets the user choose a packed extension, or an unpacked one's folder.
pub fn pick(window: &Window, folder: bool) -> Option<PathBuf> {
    let action = if folder { gtk::FileChooserAction::SelectFolder } else { gtk::FileChooserAction::Open };
    let dialog = gtk::FileChooserNative::new(None, Some(window.gtk_window()), action, None, None);
    (dialog.run() == gtk::ResponseType::Accept).then(|| dialog.filename())?
}

/// The picture of an installed browser, from the desktop's icon theme.
pub fn browser_icon(name: &str) -> Option<String> {
    let (theme, name) = (gtk::IconTheme::default()?, name.to_lowercase());
    let file = [format!("google-{name}"), format!("microsoft-{name}"), format!("{name}-browser"), name]
        .iter()
        .find_map(|n| theme.lookup_icon(n, 48, gtk::IconLookupFlags::empty())?.filename())?;
    let kind = match file.extension()?.to_str()? {
        "svg" => "svg+xml",
        "png" => "png",
        _ => return None,
    };
    Some(format!("data:image/{kind};base64,{}", BASE64_STANDARD.encode(std::fs::read(file).ok()?)))
}

pub fn handle(view: &WebView) -> Handle {
    view.webview()
}

pub fn load(view: &Handle, url: &str) {
    view.load_uri(url);
}

pub fn add_script(manager: &Manager, source: &str) {
    let (frames, time) = (UserContentInjectedFrames::AllFrames, UserScriptInjectionTime::Start);
    manager.add_script(&UserScript::new(source, frames, time, &[], &[]));
}

pub fn clear_scripts(manager: &Manager) {
    manager.remove_all_scripts();
    add_extension_scripts(manager);
}

pub fn add_rules(manager: &Manager, rules: &Rules) {
    unsafe { ffi::webkit_user_content_manager_add_filter(manager.as_ptr(), rules.0) };
}

pub fn remove_rules(manager: &Manager, rules: &Rules) {
    unsafe { ffi::webkit_user_content_manager_remove_filter(manager.as_ptr(), rules.0) };
}

type Finish = unsafe extern "C" fn(
    *mut ffi::WebKitUserContentFilterStore,
    *mut gio::ffi::GAsyncResult,
    *mut *mut glib::ffi::GError,
) -> *mut ffi::WebKitUserContentFilter;
type Done = (Finish, Box<dyn Fn(Result<Rules, String>)>);

/// Compiles a list and keeps the result in `folder`, or reads back the kept one when there is no `json`.
pub fn rules(folder: &Path, name: &str, json: Option<&str>, done: impl Fn(Result<Rules, String>) + 'static) {
    unsafe extern "C" fn finished(
        store: *mut glib::gobject_ffi::GObject,
        result: *mut gio::ffi::GAsyncResult,
        done: glib::ffi::gpointer,
    ) {
        unsafe {
            let (finish, done) = *Box::from_raw(done as *mut Done);
            let mut error = std::ptr::null_mut();
            let filter = finish(store.cast(), result, &mut error);
            done(if filter.is_null() {
                let error: glib::Error = glib::translate::from_glib_full(error);
                Err(error.to_string())
            } else {
                Ok(Rules(filter))
            });
            glib::gobject_ffi::g_object_unref(store);
        }
    }
    let folder = CString::new(folder.as_os_str().as_bytes()).expect("path");
    let name = CString::new(name).expect("name");
    let finish: Finish = match json {
        Some(_) => ffi::webkit_user_content_filter_store_save_finish,
        None => ffi::webkit_user_content_filter_store_load_finish,
    };
    let done: *mut Done = Box::into_raw(Box::new((finish, Box::new(done))));
    unsafe {
        let store = ffi::webkit_user_content_filter_store_new(folder.as_ptr());
        let Some(json) = json else {
            return ffi::webkit_user_content_filter_store_load(store, name.as_ptr(), std::ptr::null_mut(), Some(finished), done.cast());
        };
        let json = glib::Bytes::from(json.as_bytes());
        let source = glib::translate::ToGlibPtr::to_glib_none(&json).0;
        ffi::webkit_user_content_filter_store_save(
            store,
            name.as_ptr(),
            source,
            std::ptr::null_mut(),
            Some(finished),
            done.cast(),
        );
    }
}

pub fn fullscreen(view: &WebView, send: Rc<dyn Fn(PageEvent)>) {
    let leave = send.clone();
    view.webview().connect_enter_fullscreen(move |_| {
        send(PageEvent::Fullscreen(true));
        true
    });
    view.webview().connect_leave_fullscreen(move |_| {
        leave(PageEvent::Fullscreen(false));
        true
    });
}

pub fn history(view: &WebView) -> Option<(bool, bool)> {
    let view = view.webview();
    Some((view.can_go_back(), view.can_go_forward()))
}

/// WebKit throttles hidden pages by itself.
pub fn idle(_: &WebView) {}
pub fn wake(_: &WebView) {}
pub fn sleep(_: &WebView) -> bool {
    true
}

pub fn release(_: &WebView) {}

/// The window sees keys before the web view that has the focus.
pub fn shortcuts(ui: &WebView, send: impl Fn(Shortcut) + 'static) {
    let Some(window) = ui.webview().toplevel() else { return };
    window.connect_key_press_event(move |_, event| {
        use gdk::{ModifierType, keys::constants as key};
        let held = event.state();
        let (ctrl, alt) = (held.contains(ModifierType::CONTROL_MASK), held.contains(ModifierType::MOD1_MASK));
        let shortcut = match (ctrl, alt, event.keyval()) {
            (true, false, key::t) => Shortcut::NewTab,
            (true, false, key::T) => Shortcut::Reopen,
            (true, false, key::w) => Shortcut::CloseTab,
            (true, false, key::Tab) => Shortcut::Next,
            (true, false, key::ISO_Left_Tab) => Shortcut::Previous,
            (true, false, key::l) => Shortcut::Address,
            (true, false, key::r) | (false, false, key::F5) => Shortcut::Reload,
            (true, false, key::d) => Shortcut::Bookmark,
            (false, true, key::Left) => Shortcut::Back,
            (false, true, key::Right) => Shortcut::Forward,
            (true, false, digit) => match digit.to_unicode() {
                Some(c @ '1'..='9') => Shortcut::Tab(c as usize - '1' as usize),
                _ => return glib::Propagation::Proceed,
            },
            _ => return glib::Propagation::Proceed,
        };
        send(shortcut);
        glib::Propagation::Stop
    });
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").expect("HOME"))
}

fn share() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME").map_or_else(|| home().join(".local/share"), PathBuf::from)
}

pub fn data_dir() -> PathBuf {
    share().join("risha")
}

/// Passes the addresses to a Risha that is already running, if there is one.
pub fn hand_over(urls: &[String]) -> bool {
    let Ok(mut running) = UnixStream::connect(data_dir().join("open.sock")) else { return false };
    // An empty line just brings the window to the front.
    writeln!(running, "{}", urls.join("\n")).is_ok()
}

pub fn listen(send: impl Fn(String) + Send + 'static) {
    let path = data_dir().join("open.sock");
    // Nobody answered on it in `hand_over`, so it is left over from a crash.
    let _ = fs::remove_file(&path);
    let Ok(server) = UnixListener::bind(path) else { return };
    std::thread::spawn(move || {
        for stream in server.incoming().flatten() {
            let mut text = String::new();
            if stream.take(64 * 1024).read_to_string(&mut text).is_ok() {
                text.lines().for_each(|line| send(line.into()));
            }
        }
    });
}

pub fn set_default() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let folder = share().join("applications");
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=Risha\nExec=\"{}\" %u\nIcon=risha\nCategories=Network;WebBrowser;\n\
         MimeType=text/html;x-scheme-handler/http;x-scheme-handler/https;\n",
        exe.display()
    );
    let icon = share().join("icons/hicolor/256x256/apps");
    let save = || {
        fs::create_dir_all(&folder)?;
        fs::create_dir_all(&icon)?;
        fs::write(icon.join("risha.png"), include_bytes!("../assets/risha.png"))?;
        fs::write(folder.join("risha.desktop"), entry)
    };
    save().map_err(|e: std::io::Error| e.to_string())?;
    let set = Command::new("xdg-settings").args(["set", "default-web-browser", "risha.desktop"]).output();
    let set = set.map_err(|e| e.to_string())?;
    if set.status.success() {
        Ok("default_linux".into())
    } else {
        Err(String::from_utf8_lossy(&set.stderr).trim().into())
    }
}

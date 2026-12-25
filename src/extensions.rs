//! Chrome extensions, added from a .crx or .zip file or from an unpacked folder. This part copies them
//! and reads their manifest; running them is up to each system's engine, see `platform`.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Clone, Serialize, Deserialize, Debug, Default)]
pub struct Extension {
    /// Name of its folder below `extensions`. Adding the same extension again replaces it.
    pub folder: String,
    pub name: String,
    pub version: String,
    /// Pages inside the extension, empty if it has none.
    pub popup: String,
    pub options: String,
    /// What it asks for, as its manifest puts it.
    pub permissions: Vec<String>,
    /// Addresses it can read and change.
    pub sites: Vec<String>,
    pub enabled: bool,
    /// Given by the engine. Empty until the engine has accepted it.
    pub id: String,
}

fn staging(home: &Path) -> PathBuf {
    home.join(".new")
}

/// Copies an extension next to the installed ones, so the user can see what it asks for before it runs.
pub fn stage(source: &Path, home: &Path) -> Result<Extension, String> {
    let fail = |e: io::Error| e.to_string();
    let new = staging(home);
    discard(home);
    fs::create_dir_all(&new).map_err(fail)?;
    if source.is_dir() {
        // Checked first, so that picking the wrong folder does not copy all of it.
        if !source.join("manifest.json").is_file() {
            return Err("no_manifest".into());
        }
        copy(source, &new).map_err(fail)?;
    } else {
        let data = fs::read(source).map_err(fail)?;
        let zip = home.join(".new.zip");
        fs::write(&zip, zip_part(&data).ok_or("not_extension")?).map_err(fail)?;
        let unpacked = unzip(&zip, &new);
        let _ = fs::remove_file(&zip);
        unpacked?;
        // Archives made from a folder often hold that folder instead of its contents.
        if !new.join("manifest.json").is_file()
            && let [inner] = &entries(&new).map_err(fail)?[..]
            && inner.join("manifest.json").is_file()
        {
            let up = home.join(".up");
            fs::rename(inner, &up).and_then(|_| fs::remove_dir(&new)).and_then(|_| fs::rename(&up, &new)).map_err(fail)?;
        }
    }
    // Written by the store. Engines refuse names starting with an underscore in unpacked extensions.
    let _ = fs::remove_dir_all(new.join("_metadata"));
    read(&new)
}

pub fn discard(home: &Path) {
    let _ = fs::remove_dir_all(staging(home));
}

/// Puts the staged extension in its final place.
pub fn commit(extension: &Extension, home: &Path) -> Result<(), String> {
    remove(extension, home);
    fs::rename(staging(home), home.join(&extension.folder)).map_err(|e| e.to_string())
}

pub fn remove(extension: &Extension, home: &Path) {
    let _ = fs::remove_dir_all(home.join(&extension.folder));
}

fn entries(folder: &Path) -> io::Result<Vec<PathBuf>> {
    fs::read_dir(folder)?.map(|e| Ok(e?.path())).collect()
}

fn copy(from: &Path, to: &Path) -> io::Result<()> {
    for entry in fs::read_dir(from)? {
        let (entry, target) = (entry?, to.join(""));
        let (kind, target) = (entry.file_type()?, target.join(entry.file_name()));
        if kind.is_dir() {
            fs::create_dir(&target)?;
            copy(&entry.path(), &target)?;
        } else if kind.is_file() {
            // Links are left out: they could point at anything on the disk.
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// A .crx is a .zip behind a signed header.
/// shortcut: the signature is not checked and the store's id is not kept, so programs that look for an
/// extension by its id do not find it; read the key from the header if that is ever needed.
fn zip_part(data: &[u8]) -> Option<&[u8]> {
    let number = |at: usize| Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize);
    let start = match data.get(..4)? {
        b"Cr24" => match number(4)? {
            3 => 12usize.checked_add(number(8)?)?,
            2 => 16usize.checked_add(number(8)?)?.checked_add(number(12)?)?,
            _ => return None,
        },
        _ => 0,
    };
    data.get(start..).filter(|zip| zip.starts_with(b"PK"))
}

/// The system's own tools do this, and refuse entries that would land outside the folder.
fn unzip(zip: &Path, into: &Path) -> Result<(), String> {
    let mut tool = if cfg!(target_os = "linux") {
        let mut unzip = Command::new("unzip");
        unzip.arg("-q").arg(zip).arg("-d").arg(into);
        unzip
    } else {
        // The full path on Windows: other programs bring a tar that cannot read .zip files.
        let program = match std::env::var("SystemRoot") {
            Ok(root) if cfg!(windows) => format!("{root}\\System32\\tar.exe"),
            _ => "tar".into(),
        };
        let mut tar = Command::new(program);
        tar.arg("-xf").arg(zip).arg("-C").arg(into);
        tar
    };
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut tool, 0x0800_0000); // no console window
    let out = tool.output().map_err(|e| e.to_string())?;
    out.status.success().then_some(()).ok_or_else(|| String::from_utf8_lossy(&out.stderr).trim().into())
}

fn json(path: &Path) -> Option<Value> {
    serde_json::from_str(fs::read_to_string(path).ok()?.trim_start_matches('\u{feff}')).ok()
}

/// Texts for `__MSG_name__`, in the extension's own language.
fn messages(folder: &Path, manifest: &Value) -> Value {
    let language = manifest["default_locale"].as_str().unwrap_or("en");
    json(&folder.join("_locales").join(language).join("messages.json")).unwrap_or_default()
}

fn strings(list: &Value) -> impl Iterator<Item = String> + '_ {
    list.as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from))
}

fn read(folder: &Path) -> Result<Extension, String> {
    let manifest = json(&folder.join("manifest.json")).ok_or("bad_manifest")?;
    let texts = messages(folder, &manifest);
    let text = |key: &str| {
        let text = manifest[key].as_str().unwrap_or_default();
        let Some(wanted) = text.strip_prefix("__MSG_").and_then(|t| t.strip_suffix("__")) else { return text.to_string() };
        let found = texts.as_object().and_then(|t| t.iter().find(|(name, _)| name.eq_ignore_ascii_case(wanted)));
        found.and_then(|(_, m)| m["message"].as_str()).unwrap_or(wanted).to_string()
    };
    let name = text("name");
    if name.trim().is_empty() {
        return Err("no_name".into());
    }
    let page = |value: &Value| value.as_str().unwrap_or_default().trim_start_matches('/').to_string();
    let popup = ["action", "browser_action", "page_action"].map(|k| page(&manifest[k]["default_popup"]));
    let options = [page(&manifest["options_ui"]["page"]), page(&manifest["options_page"])];
    let (mut sites, permissions): (Vec<_>, Vec<_>) =
        strings(&manifest["permissions"]).partition(|p| p == "<all_urls>" || p.contains("://"));
    sites.extend(strings(&manifest["host_permissions"]));
    for script in manifest["content_scripts"].as_array().into_iter().flatten() {
        sites.extend(strings(&script["matches"]));
    }
    sites.sort();
    sites.dedup();
    let slug: String = name.chars().take(60).map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    Ok(Extension {
        folder: format!("ext-{}", slug.to_lowercase()),
        name,
        version: text("version"),
        popup: popup.into_iter().find(|p| !p.is_empty()).unwrap_or_default(),
        options: options.into_iter().find(|p| !p.is_empty()).unwrap_or_default(),
        permissions,
        sites,
        enabled: true,
        id: String::new(),
    })
}

/// One file that an extension adds to pages by itself.
#[cfg(any(test, target_os = "linux"))]
pub struct PageFile {
    pub css: bool,
    pub source: String,
    pub all_frames: bool,
    pub at_start: bool,
    pub allow: Vec<String>,
    pub block: Vec<String>,
}

/// The part of an extension that works without an engine for extensions: its content scripts and styles.
#[cfg(any(test, target_os = "linux"))]
pub fn page_files(folder: &Path) -> Vec<PageFile> {
    let Some(manifest) = json(&folder.join("manifest.json")) else { return vec![] };
    let api = format!("({})({manifest}, {});\n", include_str!("extension_api.js"), messages(folder, &manifest));
    // WebKit has neither `<all_urls>` nor `*://`.
    let patterns = |list: &Value| -> Vec<String> {
        let spread = strings(list).flat_map(|p| match (p.as_str(), p.strip_prefix("*://")) {
            ("<all_urls>", _) => vec!["http://*/*".into(), "https://*/*".into()],
            (_, Some(rest)) => vec![format!("http://{rest}"), format!("https://{rest}")],
            _ => vec![p],
        });
        spread.collect()
    };
    let mut files = vec![];
    for entry in manifest["content_scripts"].as_array().into_iter().flatten() {
        let (allow, block) = (patterns(&entry["matches"]), patterns(&entry["exclude_matches"]));
        if allow.is_empty() {
            continue;
        }
        for (kind, css) in [("css", true), ("js", false)] {
            for path in strings(&entry[kind]) {
                let Ok(source) = fs::read_to_string(folder.join(path.trim_start_matches('/'))) else { continue };
                files.push(PageFile {
                    css,
                    source: if css { source } else { format!("{api}{source}") },
                    all_frames: entry["all_frames"] == true,
                    at_start: entry["run_at"] == "document_start",
                    allow: allow.clone(),
                    block: block.clone(),
                });
            }
        }
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let root = std::env::temp_dir().join(format!("risha-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for (path, text) in files {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        root
    }

    const MANIFEST: &str = r#"{ "manifest_version": 3, "name": "__MSG_appName__", "version": "1.2", "default_locale": "ar",
        "permissions": ["storage"], "host_permissions": ["https://a.test/*"], "action": { "default_popup": "/popup.html" },
        "content_scripts": [{ "matches": ["<all_urls>"], "exclude_matches": ["*://b.test/*"], "js": ["a.js"], "css": ["a.css"], "run_at": "document_start" }] }"#;
    const FILES: &[(&str, &str)] = &[
        ("inner/manifest.json", MANIFEST),
        ("inner/_locales/ar/messages.json", r#"{ "appname": { "message": "ريشة تجريبية" } }"#),
        ("inner/_metadata/verified_contents.json", "[]"),
        ("inner/a.js", "work()"),
        ("inner/a.css", "p { color: red }"),
    ];

    #[test]
    fn folders_and_packed_files_become_the_same_extension() {
        let (source, home) = (folder("source", FILES), folder("home", &[]));
        let zip = source.join("packed.zip");
        let mut pack = if cfg!(target_os = "linux") { Command::new("zip") } else {
            Command::new(if cfg!(windows) { "C:\\Windows\\System32\\tar.exe" } else { "tar" })
        };
        pack.args(if cfg!(target_os = "linux") { &["-qr"][..] } else { &["-a", "-cf"][..] }).arg(&zip).arg("inner");
        assert!(pack.current_dir(&source).status().unwrap().success());
        let mut crx = b"Cr24\x03\0\0\0\x05\0\0\0.....".to_vec();
        crx.extend(fs::read(&zip).unwrap());
        let packed = source.join("packed.crx");
        fs::write(&packed, crx).unwrap();

        for from in [source.join("inner"), zip, packed] {
            let found = stage(&from, &home).unwrap();
            assert_eq!((found.name.as_str(), found.popup.as_str()), ("ريشة تجريبية", "popup.html"), "{from:?}");
            assert_eq!(found.sites, ["<all_urls>", "https://a.test/*"]);
            assert_eq!(found.permissions, ["storage"]);
            commit(&found, &home).unwrap();
            let installed = home.join(&found.folder);
            assert!(installed.join("a.js").is_file() && !installed.join("_metadata").exists() && !staging(&home).exists());
        }
        assert_eq!(entries(&home).unwrap().len(), 1);
        for path in [source, home] {
            fs::remove_dir_all(path).unwrap();
        }
    }

    #[test]
    fn other_files_and_folders_are_refused() {
        let (source, home) = (folder("wrong", &[("notes.txt", "hello"), ("x/manifest.json", "{ oops")]), folder("wrong-home", &[]));
        for bad in [source.join("notes.txt"), source.clone(), source.join("x"), source.join("missing.crx")] {
            assert!(stage(&bad, &home).is_err(), "{bad:?}");
        }
        assert_eq!(zip_part(b"Cr24\x03\0\0\0\xff\xff\xff\xffPK"), None);
        for path in [source, home] {
            fs::remove_dir_all(path).unwrap();
        }
    }

    #[test]
    fn page_files_carry_addresses_webkit_understands() {
        let source = folder("pages", FILES);
        let files = page_files(&source.join("inner"));
        assert_eq!(files.iter().map(|f| f.css).collect::<Vec<_>>(), [true, false]);
        assert_eq!(files[1].allow, ["http://*/*", "https://*/*"]);
        assert_eq!(files[1].block, ["http://b.test/*", "https://b.test/*"]);
        assert!(files[1].at_start && !files[1].all_frames && files[1].source.ends_with("work()"));
        fs::remove_dir_all(source).unwrap();
    }
}

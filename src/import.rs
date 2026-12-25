//! Brings data over from other browsers: bookmarks and history straight from their profiles,
//! passwords from the CSV file and bookmarks from the HTML file that every browser can export.
//! Stored passwords are never decrypted here: Chromium ties them to its own executable on purpose.

use crate::store::{Link, Login, Visit, host};
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Family {
    Chromium,
    Firefox,
}
use Family::*;

#[derive(Serialize, Debug)]
pub struct Profile {
    pub name: String,
    /// The browser's own picture as a data address, empty when it cannot be found.
    pub icon: String,
    #[serde(skip)]
    dir: PathBuf,
    #[serde(skip)]
    family: Family,
}

/// Name, family, environment variable of the base folder, path below it.
type Known = (&'static str, Family, &'static str, &'static str);

#[cfg(windows)]
const BROWSERS: &[Known] = &[
    ("Chrome", Chromium, "LOCALAPPDATA", "Google/Chrome/User Data"),
    ("Edge", Chromium, "LOCALAPPDATA", "Microsoft/Edge/User Data"),
    ("Brave", Chromium, "LOCALAPPDATA", "BraveSoftware/Brave-Browser/User Data"),
    ("Vivaldi", Chromium, "LOCALAPPDATA", "Vivaldi/User Data"),
    ("Chromium", Chromium, "LOCALAPPDATA", "Chromium/User Data"),
    ("Yandex", Chromium, "LOCALAPPDATA", "Yandex/YandexBrowser/User Data"),
    ("Opera", Chromium, "APPDATA", "Opera Software/Opera Stable"),
    ("Opera GX", Chromium, "APPDATA", "Opera Software/Opera GX Stable"),
    ("Firefox", Firefox, "APPDATA", "Mozilla/Firefox/Profiles"),
    ("Zen", Firefox, "APPDATA", "zen/Profiles"),
    ("LibreWolf", Firefox, "APPDATA", "librewolf/Profiles"),
    ("Waterfox", Firefox, "APPDATA", "Waterfox/Profiles"),
    ("Floorp", Firefox, "APPDATA", "Floorp/Profiles"),
];

#[cfg(target_os = "macos")]
const BROWSERS: &[Known] = &[
    ("Chrome", Chromium, "HOME", "Library/Application Support/Google/Chrome"),
    ("Edge", Chromium, "HOME", "Library/Application Support/Microsoft Edge"),
    ("Brave", Chromium, "HOME", "Library/Application Support/BraveSoftware/Brave-Browser"),
    ("Arc", Chromium, "HOME", "Library/Application Support/Arc/User Data"),
    ("Vivaldi", Chromium, "HOME", "Library/Application Support/Vivaldi"),
    ("Chromium", Chromium, "HOME", "Library/Application Support/Chromium"),
    ("Yandex", Chromium, "HOME", "Library/Application Support/Yandex/YandexBrowser"),
    ("Opera", Chromium, "HOME", "Library/Application Support/com.operasoftware.Opera"),
    ("Opera GX", Chromium, "HOME", "Library/Application Support/com.operasoftware.OperaGX"),
    ("Firefox", Firefox, "HOME", "Library/Application Support/Firefox/Profiles"),
    ("Zen", Firefox, "HOME", "Library/Application Support/zen/Profiles"),
    ("LibreWolf", Firefox, "HOME", "Library/Application Support/librewolf/Profiles"),
    ("Waterfox", Firefox, "HOME", "Library/Application Support/Waterfox/Profiles"),
    ("Floorp", Firefox, "HOME", "Library/Application Support/Floorp/Profiles"),
];

#[cfg(target_os = "linux")]
const BROWSERS: &[Known] = &[
    ("Chrome", Chromium, "HOME", ".config/google-chrome"),
    ("Edge", Chromium, "HOME", ".config/microsoft-edge"),
    ("Brave", Chromium, "HOME", ".config/BraveSoftware/Brave-Browser"),
    ("Vivaldi", Chromium, "HOME", ".config/vivaldi"),
    ("Chromium", Chromium, "HOME", ".config/chromium"),
    ("Chromium", Chromium, "HOME", "snap/chromium/common/chromium"),
    ("Yandex", Chromium, "HOME", ".config/yandex-browser"),
    ("Opera", Chromium, "HOME", ".config/opera"),
    ("Firefox", Firefox, "HOME", ".mozilla/firefox"),
    ("Firefox", Firefox, "HOME", "snap/firefox/common/.mozilla/firefox"),
    ("Zen", Firefox, "HOME", ".zen"),
    ("LibreWolf", Firefox, "HOME", ".librewolf"),
    ("Waterfox", Firefox, "HOME", ".waterfox"),
    ("Floorp", Firefox, "HOME", ".floorp"),
];

/// Looks only at which profile folders exist; nothing in them is read.
pub fn detect() -> Vec<Profile> {
    BROWSERS
        .iter()
        .filter_map(|(name, family, var, path)| {
            let mut found = profiles(name, *family, &PathBuf::from(std::env::var_os(var)?).join(path));
            if !found.is_empty() {
                let icon = crate::platform::browser_icon(name).unwrap_or_default();
                found.iter_mut().for_each(|p| p.icon = icon.clone());
            }
            Some(found)
        })
        .flatten()
        .collect()
}

/// Whether the system's name for a program means this browser; "Opera GXStable" is not Opera.
#[cfg(not(target_os = "linux"))]
pub fn is_browser(program: &str, name: &str) -> bool {
    let program = program.to_lowercase();
    let known = BROWSERS.iter().map(|b| b.0).filter(|b| program.contains(&b.to_lowercase()));
    known.max_by_key(|b| b.len()) == Some(name)
}

fn profiles(name: &str, family: Family, root: &Path) -> Vec<Profile> {
    let marker = match family {
        Chromium => "History",
        Firefox => "places.sqlite",
    };
    // Opera keeps its profile in the root itself, the others one level down.
    let mut dirs = vec![root.to_path_buf()];
    dirs.extend(fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.path()));
    dirs.retain(|d| {
        d.join(marker).is_file() && !d.ends_with("Guest Profile") && !d.ends_with("System Profile")
    });
    dirs.sort();
    let many = dirs.len() > 1;
    dirs.into_iter()
        .map(|dir| {
            let folder = dir.file_name().unwrap_or_default().to_string_lossy();
            let name = if many { format!("{name} · {folder}") } else { name.into() };
            Profile { name, icon: String::new(), dir, family }
        })
        .collect()
}

impl Profile {
    pub fn bookmarks(&self) -> Result<Vec<Link>, String> {
        match self.family {
            Chromium => {
                let file = self.dir.join("Bookmarks");
                if !file.exists() {
                    return Ok(vec![]);
                }
                let text = fs::read_to_string(file).map_err(|e| e.to_string())?;
                let json: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
                let mut links = vec![];
                collect(&json["roots"], &mut links);
                Ok(links)
            }
            Firefox => query(
                &self.dir.join("places.sqlite"),
                "SELECT p.url, COALESCE(b.title, p.title, '') FROM moz_bookmarks b
                 JOIN moz_places p ON b.fk=p.id WHERE b.type=1",
                |r| Ok(Link { url: r.get(0)?, title: r.get(1)? }),
            )
            .map(|links| links.into_iter().filter(|l| host(&l.url).is_some()).collect()),
        }
    }

    pub fn history(&self) -> Result<Vec<Visit>, String> {
        // Chromium counts from 1601, Firefox from 1970; both in microseconds.
        let (file, sql, epoch) = match self.family {
            Chromium => (
                "History",
                "SELECT url, COALESCE(title,''), visit_count, last_visit_time FROM urls
                 WHERE hidden=0 ORDER BY last_visit_time DESC LIMIT 20000",
                11_644_473_600,
            ),
            Firefox => (
                "places.sqlite",
                "SELECT url, COALESCE(title,''), visit_count, COALESCE(last_visit_date,0) FROM moz_places
                 WHERE hidden=0 AND visit_count>0 ORDER BY last_visit_date DESC LIMIT 20000",
                0,
            ),
        };
        query(&self.dir.join(file), sql, |r| {
            let time: i64 = r.get(3)?;
            Ok(Visit {
                url: r.get(0)?,
                title: r.get(1)?,
                visits: r.get(2)?,
                last: time / 1_000_000 - epoch,
            })
        })
        .map(|visits| visits.into_iter().filter(|v| host(&v.url).is_some()).collect())
    }
}

fn collect(node: &Value, links: &mut Vec<Link>) {
    match node {
        Value::Object(map) => {
            if let (Some("url"), Some(url)) = (node["type"].as_str(), node["url"].as_str()) {
                if host(url).is_some() {
                    let title = node["name"].as_str().unwrap_or_default().into();
                    links.push(Link { url: url.into(), title });
                }
            } else {
                map.values().for_each(|v| collect(v, links));
            }
        }
        Value::Array(items) => items.iter().for_each(|v| collect(v, links)),
        _ => {}
    }
}

/// `immutable` reads past the lock of a browser that is still running, without copying its data anywhere.
fn query<T>(
    file: &Path,
    sql: &str,
    row: impl FnMut(&rusqlite::Row) -> rusqlite::Result<T>,
) -> Result<Vec<T>, String> {
    let mut path = file.to_string_lossy().into_owned();
    if cfg!(windows) {
        path = format!("/{}", path.replace('\\', "/"));
    }
    let path = path.replace('%', "%25").replace('?', "%3f").replace('#', "%23");
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI;
    let run = || {
        let db = Connection::open_with_flags(format!("file:{path}?immutable=1"), flags)?;
        db.prepare(sql)?.query_map([], row)?.collect::<rusqlite::Result<Vec<T>>>()
    };
    run().map_err(|e: rusqlite::Error| e.to_string())
}

pub enum Exported {
    Logins(Vec<Login>),
    Bookmarks(Vec<Link>),
}

/// Understands a passwords CSV or a bookmarks HTML file exported from any browser.
pub fn read_export(name: &str, text: &str) -> Result<Exported, String> {
    let name = name.to_lowercase();
    if name.ends_with(".html") || name.ends_with(".htm") {
        return Ok(Exported::Bookmarks(bookmarks_html(text)));
    }
    logins_csv(text).map(Exported::Logins)
}

fn logins_csv(text: &str) -> Result<Vec<Login>, String> {
    let mut rows = csv(text).into_iter();
    let header = rows.next().unwrap_or_default();
    let column = |name: &str| header.iter().position(|h| h.trim().eq_ignore_ascii_case(name));
    let (Some(url), Some(user), Some(pass)) = (column("url"), column("username"), column("password")) else {
        return Err("not_passwords".into());
    };
    Ok(rows
        .filter_map(|row| {
            let password = row.get(pass)?.clone();
            let host = host(row.get(url)?)?;
            (!password.is_empty()).then(|| Login { host, username: row[user].clone(), password })
        })
        .collect())
}

fn csv(text: &str) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell, mut quoted) = (vec![], vec![], String::new(), false);
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            '"' => quoted = !quoted,
            ',' if !quoted => row.push(std::mem::take(&mut cell)),
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            '\r' if !quoted => {}
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

fn bookmarks_html(text: &str) -> Vec<Link> {
    let unescape = |s: &str| {
        s.replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&#39;", "'")
            .replace("&amp;", "&")
    };
    // ASCII lowering keeps byte offsets, so positions found in `lower` are valid in `text`.
    let lower = text.to_ascii_lowercase();
    let mut links = vec![];
    let mut at = 0;
    while let Some(i) = lower[at..].find("<a href=\"") {
        let start = at + i + 9;
        let Some(quote) = lower[start..].find('"').map(|n| start + n) else { break };
        let Some(open) = lower[quote..].find('>').map(|n| quote + n + 1) else { break };
        let Some(close) = lower[open..].find("</a>").map(|n| open + n) else { break };
        let url = unescape(&text[start..quote]);
        if host(&url).is_some() {
            links.push(Link { url, title: unescape(&text[open..close]) });
        }
        at = close;
    }
    links
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_files_of_each_browser_are_understood() {
        let chrome = "name,url,username,password,note\r\nx,https://a.test/login,me,\"p,\"\"1\nq\",\r\n";
        let firefox = "\u{feff}\"url\",\"username\",\"password\",\"httpRealm\"\n\"https://b.test\",\"me\",\"z\",\"\"\n";
        let safari = "Title,URL,Username,Password,Notes,OTPAuth\nc,https://c.test/,me,s,,\napp,android://k@app/,me,s,,";
        let one = |t: &str| logins_csv(t).unwrap();
        assert_eq!(one(chrome)[0].password, "p,\"1\nq");
        assert_eq!(one(firefox)[0].host, "b.test");
        assert_eq!(one(safari).len(), 1);
        assert!(logins_csv("a,b\n1,2").is_err());
    }

    #[test]
    fn exported_bookmarks_are_read() {
        let html = "<DL><DT><A HREF=\"https://a.test/?x=1&amp;y=2\" ADD_DATE=\"1\">س &amp; ب</A>\n<DT><A HREF=\"javascript:x\">no</A>";
        assert_eq!(bookmarks_html(html), [Link { url: "https://a.test/?x=1&y=2".into(), title: "س & ب".into() }]);
    }

    #[test]
    #[cfg(not(target_os = "linux"))]
    fn programs_are_told_apart() {
        assert!(is_browser("Google Chrome", "Chrome") && is_browser("Firefox-308046B0AF4A39CB", "Firefox"));
        assert!(is_browser("Opera GXStable", "Opera GX") && !is_browser("Opera GXStable", "Opera"));
        assert!(is_browser("OperaStable", "Opera") && !is_browser("IEXPLORE.EXE", "Edge"));
    }

    #[test]
    fn profiles_are_found_and_read() {
        let root = std::env::temp_dir().join(format!("risha test %{}#", std::process::id()));
        let (chrome, fox) = (root.join("c/Default"), root.join("f/abc.default"));
        fs::create_dir_all(&chrome).unwrap();
        fs::create_dir_all(&fox).unwrap();
        fs::write(
            chrome.join("Bookmarks"),
            r#"{"roots":{"bookmark_bar":{"type":"folder","children":[{"type":"url","name":"A","url":"https://a.test/"},{"type":"url","name":"X","url":"chrome://flags"}]}}}"#,
        )
        .unwrap();
        // Kept open, as a running browser would.
        let c = Connection::open(chrome.join("History")).unwrap();
        c.execute_batch("CREATE TABLE urls(url,title,visit_count,last_visit_time,hidden);
            INSERT INTO urls VALUES('https://a.test/','A',3,13300000000000000,0),('https://h.test/','',1,1,1);").unwrap();
        let f = Connection::open(fox.join("places.sqlite")).unwrap();
        f.execute_batch("CREATE TABLE moz_places(id,url,title,visit_count,last_visit_date,hidden);
            CREATE TABLE moz_bookmarks(fk,type,title);
            INSERT INTO moz_places VALUES(1,'https://f.test/','F',2,1700000000000000,0);
            INSERT INTO moz_bookmarks VALUES(1,1,NULL);").unwrap();

        let found = profiles("Chrome", Chromium, &root.join("c"));
        assert_eq!(found[0].name, "Chrome");
        assert_eq!(found[0].bookmarks().unwrap(), [Link { url: "https://a.test/".into(), title: "A".into() }]);
        let visits = found[0].history().unwrap();
        assert_eq!((visits.len(), visits[0].visits, visits[0].last), (1, 3, 1_655_526_400));

        let found = profiles("Firefox", Firefox, &root.join("f"));
        assert_eq!(found[0].bookmarks().unwrap()[0].title, "F");
        assert_eq!(found[0].history().unwrap()[0].last, 1_700_000_000);
        drop((c, f));
        fs::remove_dir_all(root).unwrap();
    }
}

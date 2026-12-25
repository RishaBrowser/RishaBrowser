//! Settings, history, bookmarks and logins, all in one SQLite connection.
//! The trial build opens it in memory, so none of it ever reaches the disk.

use chacha20poly1305::{
    AeadCore, ChaCha20Poly1305, KeyInit,
    aead::{Aead, OsRng},
};
use rusqlite::{Connection, OptionalExtension, Result, params};
use serde::Serialize;
use std::{cell::OnceCell, path::Path};

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Link {
    pub url: String,
    pub title: String,
}

#[derive(Debug, PartialEq)]
pub struct Visit {
    pub url: String,
    pub title: String,
    pub visits: i64,
    /// Unix seconds.
    pub last: i64,
}

#[derive(Debug, PartialEq)]
pub struct Login {
    pub host: String,
    pub username: String,
    pub password: String,
}

/// What was blocked since the browser was installed.
#[derive(Serialize, Debug, PartialEq)]
pub struct Stats {
    pub ads: i64,
    pub trackers: i64,
    /// The last seven days, today last.
    pub days: [i64; 7],
    pub hosts: Vec<(String, i64)>,
}

/// Days since 1970 where the user lives.
const TODAY: &str = "(CAST(strftime('%s','now','localtime') AS INTEGER)/86400)";

pub struct Store {
    db: Connection,
    on_disk: bool,
    cipher: OnceCell<ChaCha20Poly1305>,
}

/// Host of a web address; `None` for anything that is not http(s).
pub fn host(url: &str) -> Option<String> {
    let url = url::Url::parse(url).ok()?;
    matches!(url.scheme(), "http" | "https").then(|| url.host_str().map(String::from))?
}

impl Store {
    pub fn open(path: Option<&Path>) -> Result<Self> {
        let db = match path {
            Some(path) => Connection::open(path)?,
            None => Connection::open_in_memory()?,
        };
        db.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA temp_store=MEMORY;
             CREATE TABLE IF NOT EXISTS settings(k TEXT PRIMARY KEY, v TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS history(url TEXT PRIMARY KEY, title TEXT NOT NULL, visits INTEGER NOT NULL, last INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS history_last ON history(last);
             CREATE TABLE IF NOT EXISTS bookmarks(url TEXT PRIMARY KEY, title TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS logins(host TEXT, username TEXT, secret BLOB NOT NULL, PRIMARY KEY(host, username));
             CREATE TABLE IF NOT EXISTS blocked(day INTEGER, host TEXT, tracker INTEGER, n INTEGER NOT NULL, PRIMARY KEY(day, host, tracker)) WITHOUT ROWID;",
        )?;
        Ok(Self { db, on_disk: path.is_some(), cipher: OnceCell::new() })
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.db
            .query_row("SELECT v FROM settings WHERE k=?", [key], |r| r.get(0))
            .optional()
            .ok()?
    }

    pub fn set(&self, key: &str, value: &str) -> Result<()> {
        self.db
            .execute("INSERT OR REPLACE INTO settings VALUES(?,?)", [key, value])
            .map(drop)
    }

    pub fn visit(&self, url: &str, title: &str, now: i64) -> Result<()> {
        self.db
            .execute(
                "INSERT INTO history VALUES(?1,?2,1,?3) ON CONFLICT(url) DO UPDATE SET
                 title=IIF(?2='', title, ?2), visits=visits+1, last=?3",
                params![url, title, now],
            )
            .map(drop)
    }

    pub fn set_title(&self, url: &str, title: &str) -> Result<()> {
        self.db
            .execute("UPDATE history SET title=? WHERE url=?", [title, url])
            .map(drop)
    }

    /// The names of blocked hosts hint at what was visited, so they go too; their totals stay.
    pub fn clear_history(&self) -> Result<()> {
        self.db.execute("DELETE FROM history", [])?;
        self.fold_blocked(-1)
    }

    pub fn add_blocked(&mut self, counts: impl Iterator<Item = ((String, bool), u32)>) -> Result<()> {
        let tx = self.db.transaction()?;
        for ((host, tracker), n) in counts {
            tx.prepare_cached(&format!("INSERT INTO blocked VALUES({TODAY},?1,?2,?3) ON CONFLICT DO UPDATE SET n=n+?3"))?
                .execute(params![host, tracker, n])?;
        }
        tx.commit()
    }

    /// Keeps only the totals of everything older than `days` days.
    pub fn fold_blocked(&self, days: i64) -> Result<()> {
        self.db.execute_batch(&format!(
            "BEGIN; INSERT INTO blocked SELECT 0,'',tracker,SUM(n) FROM blocked WHERE day>0 AND day<{TODAY}-({days}) GROUP BY tracker
               ON CONFLICT DO UPDATE SET n=n+excluded.n;
             DELETE FROM blocked WHERE day>0 AND day<{TODAY}-({days}); COMMIT;"
        ))
    }

    pub fn stats(&self) -> Result<Stats> {
        let sum = |filter: &str| -> Result<i64> {
            let sql = format!("SELECT COALESCE(SUM(n),0) FROM blocked WHERE {filter}");
            self.db.prepare_cached(&sql)?.query_row([], |r| r.get(0))
        };
        let mut days = [0; 7];
        for (i, day) in days.iter_mut().enumerate() {
            *day = sum(&format!("day={TODAY}-{}", 6 - i))?;
        }
        let top = "SELECT host,SUM(n) AS s FROM blocked WHERE host<>'' GROUP BY host ORDER BY s DESC, host LIMIT 4";
        let hosts = self.db.prepare_cached(top)?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_>>()?;
        Ok(Stats { ads: sum("tracker=0")?, trackers: sum("tracker=1")?, days, hosts })
    }

    pub fn add_history(&mut self, visits: &[Visit]) -> Result<()> {
        let tx = self.db.transaction()?;
        for v in visits {
            tx.execute(
                "INSERT INTO history VALUES(?1,?2,?3,?4) ON CONFLICT(url) DO UPDATE SET
                 visits=MAX(visits,?3), last=MAX(last,?4)",
                params![v.url, v.title, v.visits, v.last],
            )?;
        }
        tx.commit()
    }

    pub fn add_bookmarks(&mut self, links: &[Link]) -> Result<()> {
        let tx = self.db.transaction()?;
        for l in links {
            tx.execute("INSERT OR IGNORE INTO bookmarks VALUES(?,?)", [&l.url, &l.title])?;
        }
        tx.commit()
    }

    /// Adds the bookmark, or removes it if it is already there. Returns whether it now exists.
    pub fn toggle_bookmark(&self, link: &Link) -> Result<bool> {
        if self.db.execute("DELETE FROM bookmarks WHERE url=?", [&link.url])? > 0 {
            return Ok(false);
        }
        self.db
            .execute("INSERT INTO bookmarks VALUES(?,?)", [&link.url, &link.title])?;
        Ok(true)
    }

    pub fn is_bookmarked(&self, url: &str) -> bool {
        self.db
            .query_row("SELECT 1 FROM bookmarks WHERE url=?", [url], |_| Ok(()))
            .is_ok()
    }

    pub fn bookmarks(&self, limit: u32) -> Result<Vec<Link>> {
        self.links("SELECT url,title FROM bookmarks WHERE ?1='' ORDER BY rowid LIMIT ?2", "", limit)
    }

    /// Bookmarks first, then history by how often it was visited.
    pub fn suggest(&self, text: &str, limit: u32) -> Result<Vec<Link>> {
        self.links(
            "SELECT url,title FROM (
               SELECT url,title,1 AS b,0 AS n FROM bookmarks
               UNION ALL SELECT url,title,0,visits FROM history WHERE url NOT IN (SELECT url FROM bookmarks))
             WHERE instr(lower(url),?1) OR instr(lower(title),?1) ORDER BY b DESC, n DESC LIMIT ?2",
            &text.to_lowercase(),
            limit,
        )
    }

    fn links(&self, sql: &str, text: &str, limit: u32) -> Result<Vec<Link>> {
        self.db
            .prepare_cached(sql)?
            .query_map(params![text, limit], |r| Ok(Link { url: r.get(0)?, title: r.get(1)? }))?
            .collect()
    }

    pub fn add_logins(&mut self, logins: &[Login]) -> std::result::Result<(), String> {
        let cipher = self.cipher()?.clone();
        let text = |e: rusqlite::Error| e.to_string();
        let tx = self.db.transaction().map_err(text)?;
        for l in logins {
            let nonce = ChaCha20Poly1305::generate_nonce(&mut OsRng);
            let mut secret = nonce.to_vec();
            secret.extend(cipher.encrypt(&nonce, l.password.as_bytes()).map_err(|e| e.to_string())?);
            tx.execute(
                "INSERT OR REPLACE INTO logins VALUES(?,?,?)",
                params![l.host, l.username, secret],
            )
            .map_err(text)?;
        }
        tx.commit().map_err(text)
    }

    /// Logins saved for exactly this host.
    pub fn logins(&self, host: &str) -> std::result::Result<Vec<Login>, String> {
        let text = |e: rusqlite::Error| e.to_string();
        let rows: Vec<(String, Vec<u8>)> = self
            .db
            .prepare_cached("SELECT username,secret FROM logins WHERE host=? ORDER BY username")
            .map_err(text)?
            .query_map([host], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(text)?
            .collect::<Result<_>>()
            .map_err(text)?;
        if rows.is_empty() {
            return Ok(vec![]);
        }
        let cipher = self.cipher()?;
        rows.into_iter()
            .map(|(username, secret)| {
                let (nonce, body) = secret.split_at_checked(12).ok_or("damaged login")?;
                let plain = cipher.decrypt(nonce.into(), body).map_err(|e| e.to_string())?;
                let password = String::from_utf8(plain).map_err(|e| e.to_string())?;
                Ok(Login { host: host.into(), username, password })
            })
            .collect()
    }

    /// The key lives in the system keychain; the trial build uses a throwaway one.
    fn cipher(&self) -> std::result::Result<&ChaCha20Poly1305, String> {
        if let Some(cipher) = self.cipher.get() {
            return Ok(cipher);
        }
        let fresh = || ChaCha20Poly1305::generate_key(&mut OsRng).to_vec();
        let key = if self.on_disk {
            let entry = keyring::Entry::new("Risha", "logins").map_err(|e| e.to_string())?;
            match entry.get_secret() {
                Ok(key) => key,
                // Only a missing key may be replaced: any other error would orphan saved logins.
                Err(keyring::Error::NoEntry) => {
                    let key = fresh();
                    entry.set_secret(&key).map_err(|e| e.to_string())?;
                    key
                }
                Err(e) => return Err(e.to_string()),
            }
        } else {
            fresh()
        };
        let cipher = ChaCha20Poly1305::new_from_slice(&key).map_err(|e| e.to_string())?;
        Ok(self.cipher.get_or_init(|| cipher))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logins_are_sealed_and_bound_to_their_host() {
        let mut s = Store::open(None).unwrap();
        let login = |h: &str| Login { host: h.into(), username: "sara".into(), password: "p,\"س".into() };
        s.add_logins(&[login("example.com")]).unwrap();
        assert_eq!(s.logins("example.com").unwrap(), [login("example.com")]);
        assert!(s.logins("evil-example.com").unwrap().is_empty());
        let raw: Vec<u8> = s.db.query_row("SELECT secret FROM logins", [], |r| r.get(0)).unwrap();
        assert!(!raw.windows(3).any(|w| w == b"p,\""));
    }

    #[test]
    fn blocked_totals_outlive_the_details() {
        let mut s = Store::open(None).unwrap();
        let ad = |host: &str, n| ((host.to_string(), false), n);
        s.add_blocked([ad("ads.test", 2), ad("b.test", 1), (("t.test".into(), true), 5)].into_iter()).unwrap();
        s.add_blocked([ad("ads.test", 2)].into_iter()).unwrap();
        s.db.execute(&format!("INSERT INTO blocked VALUES({TODAY}-2,'ads.test',0,3),({TODAY}-40,'old.test',0,10)"), []).unwrap();
        s.fold_blocked(30).unwrap();
        let hosts = vec![("ads.test".into(), 7), ("t.test".into(), 5), ("b.test".into(), 1)];
        assert_eq!(s.stats().unwrap(), Stats { ads: 18, trackers: 5, days: [0, 0, 0, 0, 3, 0, 10], hosts });
        s.clear_history().unwrap();
        s.add_blocked([ad("new.test", 1)].into_iter()).unwrap();
        let left = Stats { ads: 19, trackers: 5, days: [0, 0, 0, 0, 0, 0, 1], hosts: vec![("new.test".into(), 1)] };
        assert_eq!(s.stats().unwrap(), left);
    }

    #[test]
    fn suggestions_put_bookmarks_first() {
        let mut s = Store::open(None).unwrap();
        s.visit("https://news.test/a", "News", 1).unwrap();
        s.visit("https://news.test/a", "", 2).unwrap();
        s.add_bookmarks(&[Link { url: "https://old.test/news".into(), title: "Old".into() }]).unwrap();
        let found = s.suggest("NEWS", 5).unwrap();
        assert_eq!(found[0].title, "Old");
        assert_eq!(found[1].title, "News");
    }

    #[test]
    fn only_web_addresses_have_a_host() {
        assert_eq!(host("https://user@Example.com:8443/x").as_deref(), Some("example.com"));
        assert_eq!(host("android://abc@com.app/"), None);
        assert_eq!(host("javascript:alert(1)"), None);
    }
}

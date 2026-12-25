use privatei_core::{Activity, DayTopic, Event, Settings};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;

pub use rusqlite::Error;

pub struct Store {
    conn: Connection,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Icons {
    pub apps: HashMap<String, Vec<u8>>,
    pub sites: HashMap<String, Vec<u8>>,
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS events (
    id       INTEGER PRIMARY KEY,
    start_ms INTEGER NOT NULL,
    end_ms   INTEGER NOT NULL,
    process  TEXT    NOT NULL,
    title    TEXT    NOT NULL,
    url      TEXT,
    domain   TEXT,
    is_away  INTEGER NOT NULL DEFAULT 0,
    channel  TEXT
);
CREATE INDEX IF NOT EXISTS events_start ON events(start_ms);
CREATE TABLE IF NOT EXISTS settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS topic_days (
    day            TEXT PRIMARY KEY,
    model          TEXT    NOT NULL,
    prompt_version INTEGER NOT NULL,
    created_ms     INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS topics (
    id     INTEGER PRIMARY KEY,
    day    TEXT    NOT NULL,
    name   TEXT    NOT NULL,
    ms     INTEGER NOT NULL,
    detail TEXT    NOT NULL
);
CREATE INDEX IF NOT EXISTS topics_day ON topics(day);
CREATE TABLE IF NOT EXISTS topic_spans (
    topic_id INTEGER NOT NULL,
    start_ms INTEGER NOT NULL,
    end_ms   INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS topic_spans_topic ON topic_spans(topic_id);
CREATE TABLE IF NOT EXISTS app_icons (
    process TEXT PRIMARY KEY,
    png     BLOB NOT NULL
);
CREATE TABLE IF NOT EXISTS site_icons (
    domain TEXT PRIMARY KEY,
    png    BLOB NOT NULL
);
PRAGMA user_version = 5;
";

impl Store {
    pub fn open(path: &Path) -> Result<Store, Error> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.execute_batch(SCHEMA)?;
        if conn.prepare("SELECT channel FROM events LIMIT 0").is_err() {
            conn.execute_batch("ALTER TABLE events ADD COLUMN channel TEXT")?;
        }
        Ok(Store { conn })
    }

    pub fn insert(&self, act: &Activity, start_ms: i64, end_ms: i64) -> Result<i64, Error> {
        self.conn.execute(
            "INSERT INTO events (start_ms, end_ms, process, title, url, domain, is_away, channel)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![start_ms, end_ms, act.process, act.title, act.url, act.domain, act.is_away, act.channel],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn set_end(&self, id: i64, end_ms: i64) -> Result<(), Error> {
        self.conn.execute("UPDATE events SET end_ms = ?2 WHERE id = ?1", params![id, end_ms])?;
        Ok(())
    }

    pub fn events_between(&self, start_ms: i64, end_ms: i64) -> Result<Vec<Event>, Error> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT id, start_ms, end_ms, process, title, url, domain, is_away, channel FROM events
             WHERE start_ms < ?2 AND start_ms > ?1 - 604800000 AND end_ms > ?1 ORDER BY start_ms",
        )?;
        let rows = stmt.query_map(params![start_ms, end_ms], |r| {
            Ok(Event {
                id: r.get(0)?,
                start_ms: r.get(1)?,
                end_ms: r.get(2)?,
                act: Activity {
                    process: r.get(3)?,
                    title: r.get(4)?,
                    url: r.get(5)?,
                    domain: r.get(6)?,
                    is_away: r.get(7)?,
                    channel: r.get(8)?,
                },
            })
        })?;
        rows.collect()
    }

    pub fn get(&self, key: &str) -> Result<Option<String>, Error> {
        self.conn.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).optional()
    }

    pub fn set(&self, key: &str, value: &str) -> Result<(), Error> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn settings(&self) -> Result<Settings, Error> {
        let d = Settings::default();
        let num = |k: &str, def: u32| -> Result<u32, Error> {
            Ok(self.get(k)?.and_then(|v| v.parse().ok()).unwrap_or(def))
        };
        Ok(Settings {
            away_minutes: num("away_minutes", d.away_minutes)?,
            merge_seconds: num("merge_seconds", d.merge_seconds)?,
            day_start_hour: num("day_start_hour", d.day_start_hour)?,
        })
    }

    pub fn save_settings(&self, s: &Settings) -> Result<(), Error> {
        self.set("away_minutes", &s.away_minutes.to_string())?;
        self.set("merge_seconds", &s.merge_seconds.to_string())?;
        self.set("day_start_hour", &s.day_start_hour.to_string())
    }

    pub fn save_topics(&mut self, day: &str, model: &str, prompt_version: u32, created_ms: i64, topics: &[DayTopic]) -> Result<(), Error> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM topic_spans WHERE topic_id IN (SELECT id FROM topics WHERE day = ?1)", [day])?;
        tx.execute("DELETE FROM topics WHERE day = ?1", [day])?;
        tx.execute(
            "INSERT OR REPLACE INTO topic_days (day, model, prompt_version, created_ms) VALUES (?1, ?2, ?3, ?4)",
            params![day, model, prompt_version, created_ms],
        )?;
        for t in topics {
            tx.execute("INSERT INTO topics (day, name, ms, detail) VALUES (?1, ?2, ?3, ?4)", params![day, t.name, t.ms, t.detail])?;
            let id = tx.last_insert_rowid();
            for (s, e) in &t.spans {
                tx.execute("INSERT INTO topic_spans (topic_id, start_ms, end_ms) VALUES (?1, ?2, ?3)", params![id, s, e])?;
            }
        }
        tx.commit()
    }

    pub fn topic_version(&self, day: &str) -> Result<Option<u32>, Error> {
        self.conn.query_row("SELECT prompt_version FROM topic_days WHERE day = ?1", [day], |r| r.get(0)).optional()
    }

    pub fn has_icon(&self, process: &str) -> Result<bool, Error> {
        Ok(self.conn.query_row("SELECT 1 FROM app_icons WHERE process = ?1", [process], |_| Ok(())).optional()?.is_some())
    }

    pub fn save_icon(&self, process: &str, png: &[u8]) -> Result<(), Error> {
        self.conn.execute("INSERT OR REPLACE INTO app_icons (process, png) VALUES (?1, ?2)", params![process, png])?;
        Ok(())
    }

    pub fn save_site_icon(&self, domain: &str, png: &[u8]) -> Result<(), Error> {
        self.conn.execute("INSERT OR REPLACE INTO site_icons (domain, png) VALUES (?1, ?2)", params![domain, png])?;
        Ok(())
    }

    pub fn icons(&self) -> Result<Icons, Error> {
        Ok(Icons { apps: self.pairs("SELECT process, png FROM app_icons")?, sites: self.pairs("SELECT domain, png FROM site_icons")? })
    }

    pub fn missing_app_icons(&self) -> Result<Vec<String>, Error> {
        self.strings("SELECT DISTINCT process FROM events WHERE process LIKE '%.exe' AND process NOT IN (SELECT process FROM app_icons)")
    }

    pub fn missing_site_icons(&self) -> Result<Vec<String>, Error> {
        self.strings("SELECT DISTINCT domain FROM events WHERE domain IS NOT NULL AND domain NOT IN (SELECT domain FROM site_icons)")
    }

    fn pairs(&self, sql: &str) -> Result<HashMap<String, Vec<u8>>, Error> {
        let mut stmt = self.conn.prepare_cached(sql)?;
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
    }

    fn strings(&self, sql: &str) -> Result<Vec<String>, Error> {
        let mut stmt = self.conn.prepare_cached(sql)?;
        stmt.query_map([], |r| r.get(0))?.collect()
    }

    pub fn topics(&self, day: &str) -> Result<Option<Vec<DayTopic>>, Error> {
        let done: Option<i64> = self.conn.query_row("SELECT 1 FROM topic_days WHERE day = ?1", [day], |r| r.get(0)).optional()?;
        if done.is_none() {
            return Ok(None);
        }
        let mut stmt = self.conn.prepare_cached("SELECT id, name, ms, detail FROM topics WHERE day = ?1 ORDER BY ms DESC, id")?;
        let mut spans = self.conn.prepare_cached("SELECT start_ms, end_ms FROM topic_spans WHERE topic_id = ?1 ORDER BY start_ms")?;
        let rows: Vec<(i64, String, i64, String)> = stmt.query_map([day], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<Result<_, _>>()?;
        let mut out = Vec::new();
        for (id, name, ms, detail) in rows {
            let spans = spans.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
            out.push(DayTopic { name, ms, detail, spans });
        }
        Ok(Some(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_extend_query_settings() {
        let dir = std::env::temp_dir().join(format!("privatei-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Store::open(&dir.join("t.db")).unwrap();
        let act = Activity { process: "a.exe".into(), title: "t".into(), url: None, domain: None, channel: Some("c".into()), is_away: false };

        let id = s.insert(&act, 100, 100).unwrap();
        s.set_end(id, 700).unwrap();
        s.set_end(id, 500).unwrap();
        s.insert(&act, 2000, 3000).unwrap();

        let got = s.events_between(0, 1000).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].start_ms, got[0].end_ms), (100, 500));
        assert_eq!(s.events_between(400, 2500).unwrap().len(), 2);

        assert_eq!(s.settings().unwrap(), Settings::default());
        let new = Settings { away_minutes: 10, merge_seconds: 15, day_start_hour: 4 };
        s.save_settings(&new).unwrap();
        assert_eq!(s.settings().unwrap(), new);

        assert_eq!(s.topics("2026-12-23").unwrap(), None);
        let t = DayTopic { name: "a".into(), ms: 5, detail: "x".into(), spans: vec![(1, 3), (4, 6)] };
        s.save_topics("2026-12-23", "m", 3, 0, std::slice::from_ref(&t)).unwrap();
        s.save_topics("2026-12-23", "m", 3, 0, std::slice::from_ref(&t)).unwrap();
        assert_eq!(s.topics("2026-12-23").unwrap(), Some(vec![t]));
        s.save_topics("2026-12-22", "m", 3, 0, &[]).unwrap();
        assert_eq!(s.topics("2026-12-22").unwrap(), Some(vec![]));
        assert_eq!(s.topic_version("2026-12-22").unwrap(), Some(3));
        assert_eq!(s.topic_version("2026-12-21").unwrap(), None);
        for (process, domain) in [("unknown", None), ("b.EXE", Some("x.com")), ("c.exe", Some("x.com")), ("App", Some("y.com"))] {
            s.insert(&Activity { process: process.into(), domain: domain.map(Into::into), ..act.clone() }, 4000, 5000).unwrap();
        }
        let sorted = |mut v: Vec<String>| { v.sort(); v };
        assert_eq!(sorted(s.missing_app_icons().unwrap()), ["a.exe", "b.EXE", "c.exe"]);
        assert_eq!(sorted(s.missing_site_icons().unwrap()), ["x.com", "y.com"]);
        assert!(!s.has_icon("a.exe").unwrap());
        s.save_icon("a.exe", b"png").unwrap();
        s.save_icon("c.exe", b"png").unwrap();
        s.save_site_icon("x.com", b"fav").unwrap();
        assert!(s.has_icon("a.exe").unwrap());
        assert_eq!(s.missing_app_icons().unwrap(), ["b.EXE"]);
        assert_eq!(s.missing_site_icons().unwrap(), ["y.com"]);
        let icons = s.icons().unwrap();
        assert_eq!(icons.apps, HashMap::from([("a.exe".to_string(), b"png".to_vec()), ("c.exe".to_string(), b"png".to_vec())]));
        assert_eq!(icons.sites, HashMap::from([("x.com".to_string(), b"fav".to_vec())]));
        drop(s);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod migrate {
    use super::*;

    #[test]
    fn old_events_table_gets_channel_column() {
        let dir = std::env::temp_dir().join(format!("privatei-migrate-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("old.db");
        Connection::open(&path)
            .unwrap()
            .execute_batch("CREATE TABLE events (id INTEGER PRIMARY KEY, start_ms INTEGER NOT NULL, end_ms INTEGER NOT NULL, process TEXT NOT NULL, title TEXT NOT NULL, url TEXT, domain TEXT, is_away INTEGER NOT NULL DEFAULT 0);
                            INSERT INTO events (start_ms, end_ms, process, title) VALUES (10, 20, 'a.exe', 't');")
            .unwrap();
        let s = Store::open(&path).unwrap();
        let evs = s.events_between(0, 100).unwrap();
        assert_eq!((evs.len(), evs[0].act.channel.clone()), (1, None));
        drop(s);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

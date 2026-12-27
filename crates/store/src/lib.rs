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
CREATE TABLE IF NOT EXISTS topic_aliases (
    key  TEXT PRIMARY KEY,
    name TEXT NOT NULL
);
";

pub fn name_key(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect()
}

fn keep_game_aliases(conn: &Connection) -> Result<(), Error> {
    let aliases: Vec<(String, String)> = conn.prepare("SELECT key, name FROM topic_aliases")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    for (key, name) in aliases {
        let plain = key.replace("(tm)", "").replace("(r)", "").replace(['™', '®'], "");
        if plain != key {
            let plain = plain.strip_suffix("client").or(plain.strip_suffix("launcher")).unwrap_or(&plain);
            conn.execute("INSERT OR IGNORE INTO topic_aliases (key, name) VALUES (?1, ?2)", params![plain, name])?;
        }
    }
    Ok(())
}

impl Store {
    pub fn open(path: &Path) -> Result<Store, Error> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        conn.execute_batch(SCHEMA)?;
        if conn.prepare("SELECT channel FROM events LIMIT 0").is_err() {
            conn.execute_batch("ALTER TABLE events ADD COLUMN channel TEXT")?;
        }
        if version < 7 {
            conn.execute("UPDATE events SET channel = NULL WHERE channel LIKE '%에서 새로운 콘텐츠 이용 가능'", [])?;
            conn.execute("DELETE FROM app_icons WHERE process = 'privatei.exe'", [])?;
            keep_game_aliases(&conn)?;
            conn.pragma_update(None, "user_version", 7)?;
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

    pub fn set_channel(&self, id: i64, channel: &str) -> Result<(), Error> {
        self.conn.execute("UPDATE events SET channel = ?2 WHERE id = ?1", params![id, channel])?;
        Ok(())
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
        let mut out: Vec<DayTopic> = Vec::new();
        for (id, name, ms, detail) in rows {
            let name = self.alias(&name)?.unwrap_or(name);
            let spans: Vec<(i64, i64)> = spans.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
            match out.iter_mut().find(|t| t.name == name) {
                Some(t) => {
                    t.ms += ms;
                    t.spans.extend(spans);
                    t.spans.sort_unstable();
                }
                None => out.push(DayTopic { name, ms, detail, spans }),
            }
        }
        out.sort_by_key(|t| std::cmp::Reverse(t.ms));
        Ok(Some(out))
    }

    fn alias(&self, name: &str) -> Result<Option<String>, Error> {
        self.conn.query_row("SELECT name FROM topic_aliases WHERE key = ?1", [name_key(name)], |r| r.get(0)).optional()
    }

    pub fn rename_topic(&mut self, from: &str, to: &str) -> Result<(), Error> {
        let tx = self.conn.transaction()?;
        tx.execute("UPDATE topic_aliases SET name = ?2 WHERE name = ?1", params![from, to])?;
        tx.execute("INSERT OR REPLACE INTO topic_aliases (key, name) VALUES (?1, ?2)", params![name_key(from), to])?;
        tx.commit()
    }

    pub fn topic_names(&self, from_day: &str, to_day: &str, except_day: &str) -> Result<Vec<String>, Error> {
        let mut stmt = self.conn.prepare_cached("SELECT name, SUM(ms) FROM topics WHERE day >= ?1 AND day <= ?2 AND day <> ?3 GROUP BY name ORDER BY 2 DESC")?;
        let raw: Vec<String> = stmt.query_map(params![from_day, to_day, except_day], |r| r.get(0))?.collect::<Result<_, _>>()?;
        let mut out: Vec<String> = Vec::new();
        for name in raw {
            let name = self.alias(&name)?.unwrap_or(name);
            if name != "기타" && !out.contains(&name) {
                out.push(name);
            }
        }
        Ok(out)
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

#[cfg(test)]
mod rename {
    use super::*;

    fn topic(name: &str, ms: i64, span: (i64, i64)) -> DayTopic {
        DayTopic { name: name.into(), ms, detail: String::new(), spans: vec![span] }
    }

    #[test]
    fn renamed_topics_merge_and_feed_known_names() {
        let dir = std::env::temp_dir().join(format!("privatei-rename-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Store::open(&dir.join("t.db")).unwrap();
        s.save_topics("2026-12-23", "m", 7, 0, &[topic("TFT 플레이", 30, (10, 20)), topic("롤토체스 플레이", 20, (1, 5)), topic("기타", 5, (30, 31))]).unwrap();
        s.save_topics("2026-12-24", "m", 7, 0, &[topic("엔필드 플레이", 40, (1, 2))]).unwrap();

        s.rename_topic("TFT 플레이", "전략적 팀 전투 플레이").unwrap();
        s.rename_topic("롤토체스  플레이", "전략적 팀 전투 플레이").unwrap();
        assert_eq!(
            s.topics("2026-12-23").unwrap().unwrap(),
            [
                DayTopic { name: "전략적 팀 전투 플레이".into(), ms: 50, detail: String::new(), spans: vec![(1, 5), (10, 20)] },
                topic("기타", 5, (30, 31)),
            ]
        );

        s.rename_topic("전략적 팀 전투 플레이", "TFT").unwrap();
        assert_eq!(s.topics("2026-12-23").unwrap().unwrap()[0].name, "TFT");

        assert_eq!(s.topic_names("2026-12-01", "2026-12-31", "2026-12-24").unwrap(), ["TFT"]);
        assert_eq!(s.topic_names("2026-12-01", "2026-12-31", "2026-12-30").unwrap(), ["엔필드 플레이", "TFT"]);
        drop(s);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn upgrade_clears_channels_read_from_the_subscription_list() {
        let dir = std::env::temp_dir().join(format!("privatei-channels-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("c.db");
        let s = Store::open(&path).unwrap();
        for (n, c) in ["구독 채널에서 새로운 콘텐츠 이용 가능", "영상 채널"].into_iter().enumerate() {
            let act = Activity { process: "a.exe".into(), title: "t".into(), url: None, domain: None, channel: Some(c.into()), is_away: false };
            s.insert(&act, n as i64 * 10, n as i64 * 10 + 5).unwrap();
        }
        s.conn.pragma_update(None, "user_version", 6).unwrap();
        drop(s);
        let s = Store::open(&path).unwrap();
        let channels: Vec<_> = s.events_between(0, 100).unwrap().into_iter().map(|e| e.act.channel).collect();
        assert_eq!(channels, vec![None, Some("영상 채널".into())]);
        drop(s);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn upgrade_keeps_a_name_given_to_a_game_client() {
        let dir = std::env::temp_dir().join(format!("privatei-aliases-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.db");
        let mut s = Store::open(&path).unwrap();
        s.rename_topic("League of Legends (TM) Client", "리그 오브 레전드").unwrap();
        s.rename_topic("Riot Client", "라이엇").unwrap();
        s.conn.pragma_update(None, "user_version", 6).unwrap();
        drop(s);
        let mut s = Store::open(&path).unwrap();
        let t = |name: &str| DayTopic { name: name.into(), ms: 1, detail: String::new(), spans: vec![] };
        s.save_topics("2026-12-22", "m", 8, 0, &[t("League of Legends"), t("Riot Client")]).unwrap();
        let mut names: Vec<_> = s.topics("2026-12-22").unwrap().unwrap().into_iter().map(|t| t.name).collect();
        names.sort();
        assert_eq!(names, ["라이엇", "리그 오브 레전드"]);
        drop(s);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

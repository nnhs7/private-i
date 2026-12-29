use privatei_core::{Activity, clean_url, is_away, is_browser, is_lock_screen, is_video, titles_match};
use privatei_platform::{ForegroundWindow, Playing};
use privatei_store::{Error, Store};
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const TICK: Duration = Duration::from_secs(10);
const TICK_MS: i64 = TICK.as_millis() as i64;
const GAP_MS: i64 = 3 * TICK_MS;
const MIN_EVENT_MS: i64 = TICK_MS;
const PAGE_SETTLE_MS: i64 = 5_000;

pub fn start(db_path: &Path, paused: Arc<AtomicBool>) -> Result<Sender<()>, Error> {
    let store = Store::open(db_path)?;
    let (tx, rx) = mpsc::channel();
    let hook_tx = tx.clone();
    privatei_platform::watch(move || {
        let _ = hook_tx.send(());
    });
    std::thread::Builder::new()
        .name("tracker".into())
        .spawn(move || {
            let mut t = Tracker { store, paused, cur: None, last_seen: now_ms(), url_cache: None, channel_cache: None, icons: HashSet::new(), now_playing: privatei_platform::now_playing };
            loop {
                match rx.recv_timeout(TICK) {
                    Ok(()) | Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
                while rx.try_recv().is_ok() {}
                let _ = t.step(now_ms(), privatei_platform::foreground(), privatei_platform::idle_ms());
            }
        })
        .expect("spawn tracker thread");
    Ok(tx)
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

struct Current {
    id: i64,
    act: Activity,
    start_ms: i64,
}

struct Tracker {
    store: Store,
    paused: Arc<AtomicBool>,
    cur: Option<Current>,
    last_seen: i64,
    url_cache: Option<(isize, String, Option<String>)>,
    channel_cache: Option<(isize, String, String)>,
    icons: HashSet<String>,
    now_playing: fn() -> Vec<Playing>,
}

impl Tracker {
    fn step(&mut self, now: i64, win: Option<ForegroundWindow>, idle: u64) -> Result<(), Error> {
        if !(0..=GAP_MS).contains(&(now - self.last_seen)) {
            self.cur = None;
        }
        self.last_seen = now;

        if self.paused.load(Ordering::Relaxed) {
            if let Some(c) = self.cur.take() {
                self.store.set_end(c.id, now)?;
            }
            return Ok(());
        }
        let settings = self.store.settings()?;
        let Some(win) = win else {
            if is_away(idle, &settings, false, false) {
                if let Some(c) = self.cur.take() {
                    self.store.set_end(c.id, (now - idle as i64).max(c.start_ms))?;
                }
                return Ok(());
            }
            return self.extend(now);
        };

        self.save_icon(&win);
        let (url, domain) = match self.address_bar(&win).as_deref().and_then(clean_url) {
            Some((u, d)) => (Some(u), d),
            None => (None, None),
        };
        let media = domain.as_ref().and_then(|_| (self.now_playing)().into_iter().find(|p| titles_match(&win.title, &p.title)));
        let video = is_video(&win.process, url.as_deref(), domain.as_deref(), &win.title) || media.as_ref().is_some_and(|p| p.playing);
        let away = is_lock_screen(&win.process) || is_away(idle, &settings, win.fullscreen, video);
        let channel = self.channel(&win, url.as_deref(), media, now);
        let act = Activity { process: win.process, title: win.title, url, domain, channel, is_away: away };

        if let (Some(c), Some(name)) = (&mut self.cur, &act.channel)
            && c.act.channel.is_none()
            && c.act == (Activity { channel: None, ..act.clone() })
        {
            self.store.set_channel(c.id, name)?;
            c.act.channel = act.channel.clone();
        }
        if let Some(c) = &self.cur {
            let title_only = c.act.process == act.process && c.act.domain == act.domain && c.act.is_away == act.is_away;
            if c.act == act || (title_only && ((idle >= TICK_MS as u64 && !video) || now - c.start_ms < MIN_EVENT_MS)) {
                return self.extend(now);
            }
        }
        let at = match &self.cur {
            Some(c) if away && !c.act.is_away => (now - idle as i64).max(c.start_ms),
            _ => now,
        };
        if let Some(c) = &self.cur {
            self.store.set_end(c.id, at)?;
        }
        let id = self.store.insert(&act, at, now)?;
        self.cur = Some(Current { id, act, start_ms: at });
        Ok(())
    }

    fn channel(&mut self, w: &ForegroundWindow, url: Option<&str>, media: Option<Playing>, now: i64) -> Option<String> {
        if let Some((h, t, c)) = &self.channel_cache
            && *h == w.handle
            && *t == w.title
        {
            return Some(c.clone());
        }
        let artist = media.map(|p| p.artist.trim().to_string()).filter(|a| !a.is_empty());
        let settled = self.cur.as_ref().is_some_and(|c| c.act.title == w.title && now - c.start_ms >= PAGE_SETTLE_MS);
        let c = match artist {
            Some(a) => a,
            None if settled && url.is_some_and(|u| u.contains("youtube.com/watch")) => privatei_platform::youtube_channel(w.handle)?,
            None => return None,
        };
        self.channel_cache = Some((w.handle, w.title.clone(), c.clone()));
        Some(c)
    }

    fn save_icon(&mut self, w: &ForegroundWindow) {
        if w.path.is_empty() || !self.icons.insert(w.process.clone()) || self.store.has_icon(&w.process).unwrap_or(true) {
            return;
        }
        if let Some(png) = privatei_platform::exe_icon(&w.path) {
            let _ = self.store.save_icon(&w.process, &png);
        }
    }

    fn extend(&self, now: i64) -> Result<(), Error> {
        match &self.cur {
            Some(c) => self.store.set_end(c.id, now),
            None => Ok(()),
        }
    }

    fn address_bar(&mut self, w: &ForegroundWindow) -> Option<String> {
        if !is_browser(&w.process) {
            return None;
        }
        if let Some((h, t, u)) = &self.url_cache
            && *h == w.handle
            && *t == w.title
        {
            return u.clone();
        }
        let u = privatei_platform::browser_url(w.handle);
        self.url_cache = Some((w.handle, w.title.clone(), u.clone()));
        u
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: i64 = 1000;

    fn win(process: &str, title: &str) -> Option<ForegroundWindow> {
        Some(ForegroundWindow { handle: 1, process: process.into(), path: String::new(), title: title.into(), fullscreen: false })
    }

    fn setup(name: &str) -> (Tracker, Store) {
        let dir = std::env::temp_dir().join(format!("privatei-tracker-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.db");
        let t = Tracker { store: Store::open(&path).unwrap(), paused: Arc::default(), cur: None, last_seen: 0, url_cache: None, channel_cache: None, icons: HashSet::new(), now_playing: Vec::new };
        (t, Store::open(&path).unwrap())
    }

    fn rows(s: &Store) -> Vec<(i64, i64, String, bool)> {
        s.events_between(0, i64::MAX / 2)
            .unwrap()
            .into_iter()
            .map(|e| (e.start_ms / S, e.end_ms / S, e.act.title, e.act.is_away))
            .collect()
    }

    #[test]
    fn away_starts_at_last_input_and_idle_title_changes_are_ignored() {
        let (mut t, s) = setup("away");
        t.step(0, win("code.exe", "a"), 0).unwrap();
        for sec in (10..=310).step_by(10) {
            t.step(sec * S, win("code.exe", &format!("a ({sec})")), ((sec - 5) * S) as u64).unwrap();
        }
        assert_eq!(
            rows(&s),
            vec![(0, 10, "a".into(), false), (10, 10, "a (10)".into(), false), (10, 310, "a (310)".into(), true)]
        );
    }

    #[test]
    fn a_channel_that_loads_late_is_added_to_the_running_video() {
        let (mut t, s) = setup("channel");
        let url = || Some("https://www.youtube.com/watch?v=a".to_string());
        t.url_cache = Some((1, "v - YouTube".into(), url()));
        t.step(0, win("chrome.exe", "v - YouTube"), 0).unwrap();
        t.channel_cache = Some((1, "v - YouTube".into(), "슈카월드".into()));
        t.step(20 * S, win("chrome.exe", "v - YouTube"), 20_000).unwrap();
        t.url_cache = Some((1, "w - YouTube".into(), url()));
        t.step(60 * S, win("chrome.exe", "w - YouTube"), 60_000).unwrap();
        let got: Vec<_> = s.events_between(0, i64::MAX / 2).unwrap().into_iter().map(|e| (e.end_ms / S, e.act.title, e.act.channel)).collect();
        assert_eq!(got, vec![(20, "v - YouTube".into(), Some("슈카월드".into())), (60, "w - YouTube".into(), None)]);
    }

    #[test]
    fn a_playing_page_is_video_on_any_site_and_gives_its_channel() {
        let (mut t, s) = setup("playing");
        t.now_playing = || vec![Playing { title: "결승전".into(), artist: "방송국".into(), playing: true }];
        t.url_cache = Some((1, "결승전 | 새 사이트".into(), Some("https://video.example/1".into())));
        for sec in (0..=600).step_by(10) {
            t.step(sec * S, win("chrome.exe", "결승전 | 새 사이트"), (sec * S) as u64).unwrap();
        }
        t.now_playing = Vec::new;
        t.step(610 * S, win("chrome.exe", "결승전 | 새 사이트"), 0).unwrap();
        let got: Vec<_> = s.events_between(0, i64::MAX / 2).unwrap().into_iter().map(|e| (e.end_ms / S, e.act.channel, e.act.is_away)).collect();
        assert_eq!(got, vec![(610, Some("방송국".into()), false)]);
    }

    #[test]
    fn spinner_titles_make_at_most_one_event_per_tick() {
        let (mut t, s) = setup("spinner");
        for sec in 0..=11 {
            t.step(sec * S, win("WindowsTerminal.exe", if sec % 2 == 0 { "◐" } else { "◑" }), 0).unwrap();
        }
        assert_eq!(rows(&s), vec![(0, 11, "◐".into(), false), (11, 11, "◑".into(), false)]);
    }

    #[test]
    fn clock_going_back_or_sleep_closes_the_event() {
        let (mut t, s) = setup("clock");
        t.step(100 * S, win("code.exe", "a"), 0).unwrap();
        t.step(50 * S, win("code.exe", "a"), 0).unwrap();
        t.step(500 * S, win("code.exe", "a"), 0).unwrap();
        assert_eq!(rows(&s), vec![(50, 50, "a".into(), false), (100, 100, "a".into(), false), (500, 500, "a".into(), false)]);
    }

    #[test]
    fn no_foreground_window_and_no_input_ends_the_activity() {
        let (mut t, s) = setup("nofg");
        t.step(0, win("code.exe", "a"), 0).unwrap();
        for sec in (10..=310).step_by(10) {
            t.step(sec * S, None, ((sec - 5) * S) as u64).unwrap();
        }
        assert_eq!(rows(&s), vec![(0, 5, "a".into(), false)]);
    }

    #[test]
    fn pause_closes_and_resume_reopens() {
        let (mut t, s) = setup("pause");
        t.step(0, win("code.exe", "a"), 0).unwrap();
        t.paused.store(true, Ordering::Relaxed);
        t.step(5 * S, win("code.exe", "a"), 0).unwrap();
        t.step(15 * S, win("code.exe", "a"), 0).unwrap();
        t.paused.store(false, Ordering::Relaxed);
        t.step(20 * S, win("code.exe", "a"), 0).unwrap();
        assert_eq!(rows(&s), vec![(0, 5, "a".into(), false), (20, 20, "a".into(), false)]);
    }
}

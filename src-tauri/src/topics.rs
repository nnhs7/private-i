use chrono::{Days, Local, NaiveDate, TimeZone};
use privatei_core::DayTopic;
use privatei_store::Store;
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter};

const IDLE_MS: u64 = 2 * 60_000;
const LOOKBACK_DAYS: u64 = 7;
const GPU_LAYERS: u32 = 99;
const KNOWN_DAYS: u64 = 14;

#[derive(Default)]
pub struct Status {
    running: Option<String>,
    progress: (usize, usize),
    requested: Option<String>,
    failed: HashSet<String>,
}

pub struct Topics {
    pub models: PathBuf,
    pub status: Arc<Mutex<Status>>,
    wake: Mutex<Option<Sender<()>>>,
}

impl Topics {
    pub fn new(models: PathBuf) -> Topics {
        Topics { models, status: Default::default(), wake: Mutex::new(None) }
    }

    pub fn request(&self, store: &Store, day: &str) -> Result<(), String> {
        let d = NaiveDate::parse_from_str(day, "%Y-%m-%d").map_err(|e| e.to_string())?;
        if d > today(store.settings().map_err(|e| e.to_string())?.day_start_hour) {
            return Err("that day has not started".into());
        }
        if !self.models.join(crate::models::selected(store).file).exists() {
            return Err("no model".into());
        }
        let mut st = self.status.lock().unwrap();
        if st.running.is_some() {
            return Err("already running".into());
        }
        st.failed.remove(day);
        st.progress = (0, 0);
        st.requested = Some(day.to_string());
        drop(st);
        if let Some(w) = self.wake.lock().unwrap().as_ref() {
            let _ = w.send(());
        }
        Ok(())
    }
}

#[derive(Serialize)]
pub struct TopicsView {
    state: &'static str,
    progress: Option<(usize, usize)>,
    topics: Vec<DayTopic>,
}

fn key(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

pub fn bounds(day: NaiveDate, start_hour: u32) -> (i64, i64) {
    let at = |d: NaiveDate| {
        let naive = d.and_hms_opt(start_hour, 0, 0).unwrap();
        Local.from_local_datetime(&naive).earliest().map_or_else(|| naive.and_utc().timestamp_millis(), |t| t.timestamp_millis())
    };
    (at(day), at(day.succ_opt().unwrap()))
}

fn today(start_hour: u32) -> NaiveDate {
    (Local::now() - chrono::Duration::hours(start_hour as i64)).date_naive()
}

fn now_ms() -> i64 {
    Local::now().timestamp_millis()
}

pub fn view(store: &Store, t: &Topics, day: &str) -> Result<TopicsView, privatei_store::Error> {
    let topics = store.topics(day)?;
    let st = t.status.lock().unwrap();
    let start_hour = store.settings()?.day_start_hour;
    let running = st.running.as_deref() == Some(day) || st.requested.as_deref() == Some(day);
    let state = if running {
        "running"
    } else if topics.is_some() {
        "done"
    } else if st.failed.contains(day) {
        "failed"
    } else if day >= key(today(start_hour)).as_str() {
        "today"
    } else if !t.models.join(crate::models::selected(store).file).exists() {
        "no_model"
    } else {
        "waiting"
    };
    let progress = running.then_some(st.progress);
    Ok(TopicsView { state, progress, topics: topics.unwrap_or_default() })
}

fn next_pending(store: &mut Store, failed: &HashSet<String>) -> Result<Option<(NaiveDate, u32)>, privatei_store::Error> {
    let start_hour = store.settings()?.day_start_hour;
    let today = today(start_hour);
    for n in 1..=LOOKBACK_DAYS {
        let d = today.checked_sub_days(Days::new(n)).unwrap();
        let k = key(d);
        if failed.contains(&k) || store.topic_version(&k)? == Some(privatei_ai::PROMPT_VERSION) {
            continue;
        }
        let (s, e) = bounds(d, start_hour);
        if store.events_between(s, e)?.iter().all(|ev| ev.act.is_away) {
            store.save_topics(&k, "", privatei_ai::PROMPT_VERSION, now_ms(), &[])?;
            continue;
        }
        return Ok(Some((d, start_hour)));
    }
    Ok(None)
}

fn vulkan_installed() -> bool {
    std::env::var_os("SystemRoot").is_some_and(|r| Path::new(&r).join("System32").join("vulkan-1.dll").exists())
}

fn run_day(store: &mut Store, models: &Path, d: NaiveDate, start_hour: u32, progress: &mut dyn FnMut(usize, usize)) -> privatei_ai::Result<()> {
    let (s, e) = bounds(d, start_hour);
    let events = store.events_between(s, e)?;
    let file = crate::models::selected(store).file;
    let day = privatei_ai::day_lines(&events, s, e);
    let topics = if day.lines.is_empty() {
        Vec::new()
    } else {
        if cfg!(all(windows, feature = "gpu")) && !vulkan_installed() {
            return Err("vulkan-1.dll not found".into());
        }
        let known = store.topic_names(&key(d - Days::new(KNOWN_DAYS)), &key(d + Days::new(KNOWN_DAYS)), &key(d))?;
        let run = privatei_ai::group(&models.join(file), &day.lines, &known, GPU_LAYERS, progress)?;
        privatei_ai::day_topics(&events, &day, &run.topics, s, e)
    };
    let version = if d >= today(start_hour) { 0 } else { privatei_ai::PROMPT_VERSION };
    store.save_topics(&key(d), file, version, now_ms(), &topics)?;
    Ok(())
}

pub fn start(app: AppHandle, db_path: &Path, t: &Topics) -> Result<(), privatei_store::Error> {
    let mut store = Store::open(db_path)?;
    let models = t.models.clone();
    let status = t.status.clone();
    let (tx, rx) = mpsc::channel();
    *t.wake.lock().unwrap() = Some(tx);
    std::thread::Builder::new()
        .name("topics".into())
        .spawn(move || loop {
            let _ = rx.recv_timeout(Duration::from_secs(60));
            let requested = status.lock().unwrap().requested.clone();
            let job = match requested.as_deref().map(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d")) {
                Some(Ok(d)) => store.settings().ok().map(|s| (d, s.day_start_hour)),
                Some(Err(_)) => None,
                None if privatei_platform::idle_ms() < IDLE_MS || !models.join(crate::models::selected(&store).file).exists() => None,
                None => {
                    let failed = status.lock().unwrap().failed.clone();
                    next_pending(&mut store, &failed).ok().flatten()
                }
            };
            let Some((d, start_hour)) = job else {
                status.lock().unwrap().requested = None;
                continue;
            };
            {
                let mut st = status.lock().unwrap();
                st.requested = None;
                st.running = Some(key(d));
                st.progress = (0, 0);
            }
            let _ = app.emit("topics", ());
            let result = run_day(&mut store, &models, d, start_hour, &mut |done, total| {
                status.lock().unwrap().progress = (done, total);
                let _ = app.emit("topics-progress", ());
            });
            let mut st = status.lock().unwrap();
            st.running = None;
            if result.is_err() {
                st.failed.insert(key(d));
            }
            drop(st);
            let _ = app.emit("topics", ());
        })
        .expect("spawn topics thread");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_bounds_follow_start_hour() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 23).unwrap();
        let (s0, e0) = bounds(d, 0);
        let (s4, e4) = bounds(d, 4);
        assert_eq!(e0 - s0, 24 * 3_600_000);
        assert_eq!(s4 - s0, 4 * 3_600_000);
        assert_eq!(e4 - e0, 4 * 3_600_000);
    }
}

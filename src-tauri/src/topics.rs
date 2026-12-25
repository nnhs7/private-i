use chrono::{Days, Local, NaiveDate, TimeZone};
use privatei_core::DayTopic;
use privatei_store::Store;
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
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
    failed: HashSet<String>,
}

pub struct Topics {
    pub models: PathBuf,
    pub status: Arc<Mutex<Status>>,
}

#[derive(Serialize)]
pub struct TopicsView {
    state: &'static str,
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
    if let Some(topics) = store.topics(day)? {
        return Ok(TopicsView { state: "done", topics });
    }
    let st = t.status.lock().unwrap();
    let start_hour = store.settings()?.day_start_hour;
    let state = if st.running.as_deref() == Some(day) {
        "running"
    } else if st.failed.contains(day) {
        "failed"
    } else if day >= key(today(start_hour)).as_str() {
        "today"
    } else if !t.models.join(crate::models::selected(store).file).exists() {
        "no_model"
    } else {
        "waiting"
    };
    Ok(TopicsView { state, topics: Vec::new() })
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

fn run_day(store: &mut Store, models: &Path, d: NaiveDate, start_hour: u32) -> privatei_ai::Result<()> {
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
        let run = privatei_ai::group(&models.join(file), &day.lines, &known, GPU_LAYERS)?;
        privatei_ai::day_topics(&events, &day, &run.topics, s, e)
    };
    store.save_topics(&key(d), file, privatei_ai::PROMPT_VERSION, now_ms(), &topics)?;
    Ok(())
}

pub fn start(app: AppHandle, db_path: &Path, t: &Topics) -> Result<(), privatei_store::Error> {
    let mut store = Store::open(db_path)?;
    let models = t.models.clone();
    let status = t.status.clone();
    std::thread::Builder::new()
        .name("topics".into())
        .spawn(move || loop {
            std::thread::sleep(Duration::from_secs(60));
            if privatei_platform::idle_ms() < IDLE_MS || !models.join(crate::models::selected(&store).file).exists() {
                continue;
            }
            let failed = status.lock().unwrap().failed.clone();
            let Ok(Some((d, start_hour))) = next_pending(&mut store, &failed) else { continue };
            status.lock().unwrap().running = Some(key(d));
            let _ = app.emit("topics", ());
            let result = run_day(&mut store, &models, d, start_hour);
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

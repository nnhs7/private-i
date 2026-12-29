use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Activity {
    pub process: String,
    pub title: String,
    pub url: Option<String>,
    pub domain: Option<String>,
    pub channel: Option<String>,
    pub is_away: bool,
}

#[derive(Clone, Debug)]
pub struct Event {
    pub id: i64,
    pub start_ms: i64,
    pub end_ms: i64,
    pub act: Activity,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Settings {
    pub away_minutes: u32,
    pub merge_seconds: u32,
    pub day_start_hour: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { away_minutes: 5, merge_seconds: 30, day_start_hour: 0 }
    }
}

const BROWSERS: &[&str] = &["chrome.exe", "msedge.exe", "whale.exe"];
const OTHER_BROWSERS: &[&str] = &["firefox.exe", "brave.exe", "opera.exe", "vivaldi.exe"];
const VIDEO_SITES: &[(&str, &str)] = &[
    ("youtube.com", "YouTube"), ("netflix.com", "Netflix"), ("twitch.tv", "Twitch"),
    ("chzzk.naver.com", "치지직"), ("tv.naver.com", "네이버 TV"), ("tving.com", "TVING"),
    ("wavve.com", "웨이브"), ("watcha.com", "왓챠"), ("coupangplay.com", "쿠팡플레이"),
    ("disneyplus.com", "Disney+"), ("primevideo.com", "Prime Video"), ("laftel.net", "라프텔"),
    ("sooplive.com", "SOOP"),
];
const VIDEO_PLAYERS: &[&str] = &[
    "vlc.exe", "potplayermini64.exe", "potplayermini.exe", "mpc-hc64.exe", "mpc-hc.exe",
    "mpc-be64.exe", "mpv.exe", "wmplayer.exe", "video.ui.exe", "microsoft.media.player.exe",
    "kmplayer64x.exe", "gom.exe",
];

pub fn is_browser(process: &str) -> bool {
    BROWSERS.contains(&process.to_lowercase().as_str())
}

pub fn is_lock_screen(process: &str) -> bool {
    process.eq_ignore_ascii_case("LockApp.exe")
}

pub fn is_video(process: &str, url: Option<&str>, domain: Option<&str>, title: &str) -> bool {
    let p = process.to_lowercase();
    if VIDEO_PLAYERS.contains(&p.as_str()) {
        return true;
    }
    if !is_browser(&p) && !OTHER_BROWSERS.contains(&p.as_str()) {
        return false;
    }
    match domain {
        Some(d) => video_site(d).is_some() && url.is_some_and(|u| u.contains('/')),
        None => VIDEO_SITES.iter().any(|(_, name)| title.contains(name)),
    }
}

pub fn video_site(domain: &str) -> Option<&'static str> {
    VIDEO_SITES.iter().find(|(s, _)| domain == *s || domain.ends_with(&format!(".{s}"))).map(|(_, name)| *name)
}

pub fn titles_match(window: &str, media: &str) -> bool {
    let media = media.trim();
    media.chars().count() >= 2 && window.contains(media)
}

pub fn live_channel<'a>(url: &str, title: &'a str) -> Option<(&'a str, &'a str)> {
    if !url.starts_with("chzzk.naver.com/live/") {
        return None;
    }
    let (channel, rest) = title.split_once(" - ")?;
    let show = rest.rsplit_once(" - CHZZK").map(|(show, _)| show)?;
    Some((channel.trim(), show.trim()))
}

pub fn is_away(idle_ms: u64, settings: &Settings, fullscreen: bool, video: bool) -> bool {
    idle_ms >= settings.away_minutes as u64 * 60_000 && !fullscreen && !video
}

pub fn clean_url(raw: &str) -> Option<(String, Option<String>)> {
    let s = raw.trim();
    if s.is_empty() || s.contains(char::is_whitespace) {
        return None;
    }
    let s = s.split(['?', '#']).next().unwrap();
    if let Some(rest) = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://")) {
        return web_url(rest);
    }
    if s.contains("://") {
        return Some((s.trim_end_matches('/').to_string(), None));
    }
    if s.contains('@') {
        return None;
    }
    web_url(s)
}

fn web_url(rest: &str) -> Option<(String, Option<String>)> {
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.rsplit('@').next().unwrap();
    let host = host.split(':').next().unwrap().to_lowercase();
    if host.is_empty() || (!host.contains('.') && host != "localhost") {
        return None;
    }
    let domain = host.strip_prefix("www.").unwrap_or(&host).to_string();
    let path = path.trim_end_matches('/');
    let url = if path.is_empty() { host.clone() } else { format!("{host}/{path}") };
    Some((url, Some(domain)))
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Segment {
    pub start_ms: i64,
    pub end_ms: i64,
    pub process: String,
    pub title: String,
    pub domain: Option<String>,
    pub is_away: bool,
}

impl Segment {
    fn dur(&self) -> i64 {
        self.end_ms - self.start_ms
    }
    fn same_activity(&self, o: &Segment) -> bool {
        self.process == o.process && self.domain == o.domain && self.is_away == o.is_away
    }
}

#[derive(Debug, Serialize)]
pub struct Total {
    pub name: String,
    pub ms: i64,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct DayTopic {
    pub name: String,
    pub ms: i64,
    pub detail: String,
    pub spans: Vec<(i64, i64)>,
}

#[derive(Debug, Serialize)]
pub struct DayView {
    pub segments: Vec<Segment>,
    pub apps: Vec<Total>,
    pub domains: Vec<Total>,
    pub active_ms: i64,
    pub away_ms: i64,
}

const TOUCH_MS: i64 = 2_000;

pub fn build_day(events: &[Event], start: i64, end: i64, merge_ms: i64) -> DayView {
    let mut segs: Vec<Segment> = events
        .iter()
        .filter_map(|e| {
            let (s, t) = (e.start_ms.max(start), e.end_ms.min(end));
            (t > s).then(|| Segment {
                start_ms: s,
                end_ms: t,
                process: e.act.process.clone(),
                title: e.act.title.clone(),
                domain: e.act.domain.clone(),
                is_away: e.act.is_away,
            })
        })
        .collect();
    segs.sort_by_key(|s| s.start_ms);

    let (mut apps, mut domains) = (HashMap::new(), HashMap::new());
    let (mut active_ms, mut away_ms) = (0, 0);
    for s in &segs {
        if s.is_away {
            away_ms += s.dur();
            continue;
        }
        active_ms += s.dur();
        *apps.entry(s.process.clone()).or_insert(0) += s.dur();
        if let Some(d) = &s.domain {
            *domains.entry(d.clone()).or_insert(0) += s.dur();
        }
    }

    DayView { segments: merge(segs, merge_ms), apps: sorted(apps), domains: sorted(domains), active_ms, away_ms }
}

fn sorted(m: HashMap<String, i64>) -> Vec<Total> {
    let mut v: Vec<Total> = m.into_iter().map(|(name, ms)| Total { name, ms }).collect();
    v.sort_by(|a, b| b.ms.cmp(&a.ms).then(a.name.cmp(&b.name)));
    v
}

pub fn merge(segs: Vec<Segment>, merge_ms: i64) -> Vec<Segment> {
    let mut out: Vec<Segment> = Vec::with_capacity(segs.len());
    for s in segs {
        if let Some(last) = out.last_mut() {
            let touching = s.start_ms - last.end_ms <= TOUCH_MS;
            if touching && (last.same_activity(&s) || s.dur() < merge_ms) {
                last.end_ms = last.end_ms.max(s.end_ms);
                continue;
            }
            if touching && last.dur() < merge_ms && !run_has_previous(&out) {
                let mut s = s;
                s.start_ms = out.pop().unwrap().start_ms;
                out.push(s);
                continue;
            }
        }
        out.push(s);
    }
    out
}

fn run_has_previous(out: &[Segment]) -> bool {
    let n = out.len();
    n >= 2 && out[n - 1].start_ms - out[n - 2].end_ms <= TOUCH_MS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn act(process: &str, domain: Option<&str>, away: bool) -> Activity {
        Activity {
            process: process.into(),
            title: format!("{process} title"),
            url: None,
            domain: domain.map(Into::into),
            channel: None,
            is_away: away,
        }
    }
    fn ev(s: i64, e: i64, a: Activity) -> Event {
        Event { id: 0, start_ms: s * 1000, end_ms: e * 1000, act: a }
    }

    #[test]
    fn url_cleanup() {
        let d = |u: &str| clean_url(u);
        assert_eq!(d("https://www.youtube.com/watch?v=abc#t=1"), Some(("www.youtube.com/watch".into(), Some("youtube.com".into()))));
        assert_eq!(d("youtube.com/watch?v=abc"), Some(("youtube.com/watch".into(), Some("youtube.com".into()))));
        assert_eq!(d("http://user:pw@Example.COM:8080/a/b/?x=1"), Some(("example.com/a/b".into(), Some("example.com".into()))));
        assert_eq!(d("github.com"), Some(("github.com".into(), Some("github.com".into()))));
        assert_eq!(d("chrome://newtab/"), Some(("chrome://newtab".into(), None)));
        assert_eq!(d("how to cook rice"), None);
        assert_eq!(d("rice"), None);
        assert_eq!(d("me@private-mail.com"), None);
        assert_eq!(d(""), None);
    }

    #[test]
    fn video_and_away() {
        assert!(is_video("chrome.exe", Some("m.youtube.com/watch"), Some("m.youtube.com"), ""));
        assert!(is_video("msedge.exe", None, None, "Some clip - YouTube - Microsoft Edge"));
        assert!(is_video("VLC.exe", None, None, "movie.mkv"));
        assert!(!is_video("chrome.exe", Some("youtube.com"), Some("youtube.com"), "YouTube"));
        assert!(!is_video("chrome.exe", Some("notyoutube.com/a"), Some("notyoutube.com"), ""));
        assert!(is_video("firefox.exe", None, None, "Clip - YouTube — Mozilla Firefox"));
        assert!(!is_video("Code.exe", None, None, "youtube.rs - Visual Studio Code"));
        assert!(!is_video("chrome.exe", None, None, "LG 스마트 TV 추천 - Chrome"));

        let s = Settings::default();
        assert!(!is_away(4 * 60_000, &s, false, false));
        assert!(is_away(5 * 60_000, &s, false, false));
        assert!(!is_away(60 * 60_000, &s, true, false));
        assert!(!is_away(60 * 60_000, &s, false, true));
    }

    #[test]
    fn short_switches_merge_and_totals_stay_raw() {
        let events = vec![
            ev(0, 100, act("code.exe", None, false)),
            ev(100, 110, act("slack.exe", None, false)),
            ev(110, 300, act("code.exe", None, false)),
            ev(300, 600, act("chrome.exe", Some("github.com"), false)),
            ev(600, 900, act("chrome.exe", Some("github.com"), true)),
        ];
        let v = build_day(&events, 0, 1_000_000, 30_000);
        let names: Vec<_> = v.segments.iter().map(|s| (s.process.as_str(), s.start_ms / 1000, s.end_ms / 1000, s.is_away)).collect();
        assert_eq!(names, vec![("code.exe", 0, 300, false), ("chrome.exe", 300, 600, false), ("chrome.exe", 600, 900, true)]);
        let app = |n: &str| v.apps.iter().find(|t| t.name == n).unwrap().ms;
        assert_eq!(v.apps[0].name, "chrome.exe");
        assert_eq!(app("code.exe"), 290_000);
        assert_eq!(app("slack.exe"), 10_000);
        assert_eq!(v.domains[0].ms, 300_000);
        assert_eq!((v.active_ms, v.away_ms), (600_000, 300_000));
    }

    #[test]
    fn short_segment_at_run_start_goes_forward_and_gaps_stay() {
        let events = vec![
            ev(0, 5, act("explorer.exe", None, false)),
            ev(5, 100, act("code.exe", None, false)),
            ev(500, 510, act("slack.exe", None, false)),
        ];
        let v = build_day(&events, 0, 1_000_000, 30_000);
        let got: Vec<_> = v.segments.iter().map(|s| (s.process.as_str(), s.start_ms / 1000, s.end_ms / 1000)).collect();
        assert_eq!(got, vec![("code.exe", 0, 100), ("slack.exe", 500, 510)]);
    }

    #[test]
    fn events_are_clipped_to_the_day() {
        let events = vec![ev(-50, 50, act("code.exe", None, false))];
        let v = build_day(&events, 0, 40_000, 30_000);
        assert_eq!((v.segments[0].start_ms, v.segments[0].end_ms), (0, 40_000));
        assert_eq!(v.active_ms, 40_000);
    }
}

use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::model::{LlamaChatMessage, LlamaModel};
use llama_cpp_2::sampling::LlamaSampler;
use privatei_core::{DayTopic, Event};
use std::collections::HashMap;
use std::num::NonZeroU32;
use std::path::Path;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

const MIN_LINE_MS: i64 = 60_000;
const MAX_LINES: usize = 150;
const MAX_TITLE: usize = 80;
const N_CTX: u32 = 16_384;
const N_BATCH: usize = 2048;
const MAX_OUTPUT: usize = 4096;

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub app: String,
    pub site: Option<String>,
    pub channel: Option<String>,
    pub title: String,
    pub ms: i64,
}

#[derive(Clone, Debug)]
pub struct Topic {
    pub name: String,
    pub lines: Vec<usize>,
    pub ms: i64,
}

pub struct Day {
    pub lines: Vec<Line>,
    pub dropped_ms: i64,
    pub event_line: Vec<Option<usize>>,
}

fn strip_noise(title: &str) -> String {
    let t: String = title.chars().filter(|c| !matches!(c, '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{feff}')).collect();
    let mut t = t.trim();
    loop {
        let before = t;
        t = t.trim_start_matches(|c: char| !c.is_alphanumeric() && !"([<\"'".contains(c)).trim_start();
        if let Some(rest) = t.strip_prefix('(')
            && let Some((n, rest)) = rest.split_once(')')
                && !n.is_empty() && n.chars().all(|c| c.is_ascii_digit() || c == '+') {
                    t = rest.trim_start();
                }
        if t == before {
            return t.to_string();
        }
    }
}

fn strip_common_suffixes(titles: &mut [&mut String]) {
    for _ in 0..3 {
        let distinct: std::collections::HashSet<&str> = titles.iter().map(|t| t.as_str()).collect();
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for t in &distinct {
            if let Some((_, last)) = t.rsplit_once(" - ") {
                *counts.entry(last).or_default() += 1;
            }
        }
        let Some((suffix, n)) = counts.into_iter().max_by_key(|&(_, n)| n) else { return };
        if n < 3 || n * 10 < distinct.len() * 6 {
            return;
        }
        let tail = format!(" - {suffix}");
        for t in titles.iter_mut() {
            if let Some(head) = t.strip_suffix(&tail) {
                **t = head.to_string();
            }
        }
    }
}

struct Row {
    ev: usize,
    app: String,
    site: Option<String>,
    channel: Option<String>,
    title: String,
    ms: i64,
}

fn strip_by<K: std::hash::Hash + Eq>(rows: &mut [Row], key: impl Fn(&Row) -> K) {
    let mut groups: HashMap<K, Vec<&mut String>> = HashMap::new();
    for r in rows.iter_mut() {
        groups.entry(key(r)).or_default().push(&mut r.title);
    }
    for titles in groups.values_mut() {
        strip_common_suffixes(titles);
    }
}

type LineAcc = (i64, Vec<usize>);
type LineKey = (String, Option<String>, Option<String>, String);

const MIN_CHANNEL_MS: i64 = 10 * 60_000;
const ONE_SHOW_SHARE: f64 = 0.8;
const MAX_SHOW: usize = 20;

pub fn day_lines(events: &[Event], start_ms: i64, end_ms: i64) -> Day {
    let mut by_length: Vec<&Event> = events.iter().collect();
    by_length.sort_by_key(|e| e.end_ms - e.start_ms);
    let known: HashMap<&str, &str> = by_length.into_iter().filter_map(|e| Some((e.act.title.as_str(), e.act.channel.as_deref()?))).collect();
    let mut rows: Vec<Row> = Vec::new();
    for (ev, e) in events.iter().enumerate() {
        if e.act.is_away {
            continue;
        }
        let ms = e.end_ms.min(end_ms) - e.start_ms.max(start_ms);
        if ms <= 0 {
            continue;
        }
        let app = app_name(&e.act.process).to_string();
        let mut title = strip_noise(&e.act.title);
        let mut channel = known.get(e.act.title.as_str()).filter(|_| e.act.domain.is_some()).map(|c| c.to_string());
        if let Some((c, show)) = e.act.url.as_deref().and_then(|u| privatei_core::live_channel(u, &title)) {
            channel = Some(c.to_string());
            title = show.to_string();
        }
        rows.push(Row { ev, app, site: e.act.domain.clone(), channel, title, ms });
    }
    strip_by(&mut rows, |r| r.app.clone());
    strip_by(&mut rows, |r| (r.app.clone(), r.site.clone()));

    let mut merged: HashMap<LineKey, LineAcc> = HashMap::new();
    for Row { ev, app, site, channel, mut title, ms } in rows {
        if title.chars().count() > MAX_TITLE {
            title = title.chars().take(MAX_TITLE).collect::<String>() + "…";
        }
        let m = merged.entry((app, site, channel, title)).or_default();
        m.0 += ms;
        m.1.push(ev);
    }

    let mut all: Vec<(Line, Vec<usize>)> = merged.into_iter().map(|((app, site, channel, title), (ms, evs))| (Line { app, site, channel, title, ms }, evs)).collect();
    all.sort_by(|(a, _), (b, _)| b.ms.cmp(&a.ms).then_with(|| a.title.cmp(&b.title)));
    let keep = all.iter().take(MAX_LINES).take_while(|(l, _)| l.ms >= MIN_LINE_MS).count();
    let dropped_ms = all[keep..].iter().map(|(l, _)| l.ms).sum();
    all.truncate(keep);
    let mut event_line = vec![None; events.len()];
    for (i, (_, evs)) in all.iter().enumerate() {
        for &ev in evs {
            event_line[ev] = Some(i);
        }
    }
    Day { lines: all.into_iter().map(|(l, _)| l).collect(), dropped_ms, event_line }
}

const SYSTEM: &str = "너는 사용자의 하루 컴퓨터 활동 기록을 정리하는 도우미야.
각 줄은 `번호. 앱 | 사이트 | 창 제목 | 시간` 형식이야.
줄마다 `번호|대상|한 일` 한 줄을 써.
대상: 그 창이 무엇에 대한 것인지. 창 제목에 나온 고유한 이름을 그대로 써 (작품명, 게임명, 프로젝트명, 과목, 인물, 상품, 글 제목의 핵심어).
\"정보\", \"검색\", \"엔터테인먼트\", \"커뮤니티\", \"영상\" 같은 분야 이름은 대상이 아니야. 유튜브, 라프텔, 넷플릭스 같은 사이트 이름도 대상이 아니야.
영상 사이트에서는 제목에 나온 작품명, 방송 이름, 영상이 다루는 것이 대상이야. 제목을 통째로 옮기지 말고 핵심 이름만 짧게 쓰고, 회차 번호는 빼. 홈이나 목록 화면이면 대상에 -를 써.
같은 대상이면 앞에서 쓴 것과 글자까지 똑같이 써. 같은 대상을 영어, 한국어, 줄임말, 별명으로 다르게 부르면 처음 쓴 이름 하나로 통일해 (예: Stardew Valley와 스타듀 밸리, LoL과 리그 오브 레전드). 같은 게임의 클라이언트, 공략 사이트, 공략 영상은 모두 그 게임이 대상이야. 앱 이름이 다른 게임이면 다른 대상이야 (예: TFT와 리그 오브 레전드는 다른 게임). 같은 시리즈의 작품들도 하나의 대상이야.
한 일: 짧은 동사구 (플레이, 시청, 찾아보기, 공략 보기, 개발, 대화, 과제, 쇼핑).
제목만으로 대상을 알 수 없으면 대상에 -를 써.
예시:
3|해리 포터|찾아보기
4|운영체제 과제|과제
5|에어팟 프로|가격 비교
6|-|-";

const GRAMMAR: &str = r#"root ::= item{1,200}
item ::= [0-9]{1,3} "|" field "|" field "\n"
field ::= [^|\n]{1,30}
"#;

pub const PROMPT_VERSION: u32 = 10;

const MAX_KNOWN: usize = 60;

pub fn prompt(lines: &[Line], known: &[String]) -> String {
    let mut s = String::new();
    if !known.is_empty() {
        s += &format!(
            "다른 날에 쓴 주제 이름: {}\n같은 대상이면 위 이름의 대상 부분을 글자 그대로 써.\n\n",
            known.iter().take(MAX_KNOWN).map(String::as_str).collect::<Vec<_>>().join(", ")
        );
    }
    for (i, l) in lines.iter().enumerate() {
        let min = (l.ms + 30_000) / 60_000;
        s += &format!("{}. {} | {} | {} | {}분\n", i + 1, l.app, l.site.as_deref().unwrap_or("-"), l.title.replace('|', "/"), min);
    }
    s
}

fn subject_key(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect()
}

fn app_name(process: &str) -> &str {
    process.strip_suffix(".exe").unwrap_or(process)
}

const APP_TITLE_SHARE: f64 = 0.8;

fn names_match(app: &str, title: &str) -> bool {
    let (a, t) = (norm_name(app), norm_name(title));
    let prefix = a.chars().zip(t.chars()).take_while(|(x, y)| x == y).count();
    !t.is_empty() && (a.contains(&t) || t.contains(&a) || prefix >= 4)
}

fn norm_name(s: &str) -> String {
    s.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
}

fn clean_app_title(title: &str) -> String {
    let mut t = title.replace("(TM)", "").replace("(R)", "").replace(['™', '®'], "");
    for tail in [" Client", " Launcher"] {
        if let Some(head) = t.trim_end().strip_suffix(tail).filter(|h| h.split_whitespace().count() >= 2) {
            t = head.to_string();
        }
    }
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn app_titles(lines: &[Line]) -> HashMap<&str, String> {
    let mut by_app: HashMap<&str, HashMap<&str, i64>> = HashMap::new();
    for l in lines.iter().filter(|l| !privatei_core::is_browser(&format!("{}.exe", l.app))) {
        *by_app.entry(&l.app).or_default().entry(&l.title).or_default() += l.ms;
    }
    by_app
        .into_iter()
        .filter_map(|(app, titles)| {
            let total: i64 = titles.values().sum();
            let (title, ms) = titles.into_iter().max_by_key(|&(_, ms)| ms)?;
            let named = names_match(app, title) && !title.contains(" - ") && ms as f64 >= total as f64 * APP_TITLE_SHARE;
            named.then(|| (app, clean_app_title(title))).filter(|(_, t)| !t.is_empty())
        })
        .collect()
}

fn merge_same_game(mut titles: HashMap<&str, String>) -> HashMap<&str, String> {
    let names: Vec<String> = titles.values().cloned().collect();
    for name in titles.values_mut() {
        let n = norm_name(name);
        if let Some(shorter) = names.iter().filter(|m| m.len() < name.len() && !norm_name(m).is_empty() && n.contains(&norm_name(m))).min_by_key(|m| m.len()) {
            *name = shorter.clone();
        }
    }
    titles
}

fn site_name(line: &Line) -> Option<&'static str> {
    line.site.as_deref().and_then(privatei_core::video_site).map(|s| if s == "YouTube" { "유튜브" } else { s })
}

fn names_the_site(subject: &str, site: &str, line: &Line) -> bool {
    let key = subject_key(subject);
    key == subject_key(site) || line.site.as_deref().is_some_and(|d| d.split('.').any(|part| part == key) || d == key)
}

fn channel_subjects(lines: &[Line], label: &[Option<(String, String)>]) -> HashMap<(&'static str, String), String> {
    let mut shows: HashMap<(&'static str, &str), HashMap<&str, i64>> = HashMap::new();
    for (line, l) in lines.iter().zip(label) {
        if let (Some(site), Some(c)) = (site_name(line), line.channel.as_deref()) {
            *shows.entry((site, c)).or_default().entry(l.as_ref().map_or("", |(s, _)| s)).or_default() += line.ms;
        }
    }
    shows
        .into_iter()
        .map(|((site, c), shows)| {
            let total: i64 = shows.values().sum();
            let (show, ms) = shows.into_iter().max_by_key(|&(_, ms)| ms).unwrap_or_default();
            let (show_key, c_key) = (subject_key(show), subject_key(c));
            let one = !show.is_empty() && show.chars().count() <= MAX_SHOW && show_key != c_key && show != site && ms as f64 >= total as f64 * ONE_SHOW_SHARE;
            let subject = match one {
                true if show_key.contains(&c_key) => show.to_string(),
                true => format!("{c}의 {show}"),
                false => format!("{site}({c})"),
            };
            ((site, c.to_string()), subject)
        })
        .collect()
}

fn with_channels(topic: &Topic, lines: &[Line], shows: &[Option<String>]) -> String {
    let mut by: HashMap<&str, i64> = HashMap::new();
    for &i in &topic.lines {
        if let Some(c) = shows[i].as_deref() {
            *by.entry(c).or_default() += lines[i].ms;
        }
    }
    let total: i64 = topic.lines.iter().map(|&i| lines[i].ms).sum();
    if by.is_empty() || by.values().sum::<i64>() * 2 < total {
        return topic.name.clone();
    }
    let mut names: Vec<_> = by.into_iter().collect();
    names.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    let more = if names.len() > 2 { " 등" } else { "" };
    let shown: Vec<&str> = names.iter().take(2).map(|n| n.0).collect();
    format!("{}({}{more})", topic.name, shown.join(", "))
}

pub fn assign(lines: &[Line], raw: &str) -> Vec<Topic> {
    let app_titles = merge_same_game(app_titles(lines));
    let mut label: Vec<Option<(String, String)>> = vec![None; lines.len()];
    for row in raw.lines() {
        let mut parts = row.splitn(3, '|').map(str::trim);
        let (Some(n), Some(subject), Some(action)) = (parts.next(), parts.next(), parts.next()) else { continue };
        let Some(i) = n.parse::<usize>().ok().and_then(|n| n.checked_sub(1)).filter(|&i| i < lines.len()) else { continue };
        if label[i].is_some() || subject.is_empty() || subject == "-" || subject.starts_with("기타") {
            continue;
        }
        label[i] = Some((subject.to_string(), action.to_string()));
    }
    for (l, line) in label.iter_mut().zip(lines) {
        if let Some(title) = app_titles.get(line.app.as_str()) {
            *l = Some((title.to_string(), String::new()));
        }
    }
    let channels: Vec<String> = lines.iter().filter_map(|l| l.channel.as_ref()).map(|c| format!("{c}의 ")).collect();
    for ((subject, _), _) in label.iter_mut().zip(lines).filter_map(|(l, line)| Some((l.as_mut()?, line.channel.as_ref()?))) {
        if let Some(show) = channels.iter().find_map(|c| subject.strip_prefix(c.as_str())) {
            *subject = show.to_string();
        }
    }
    let subjects = channel_subjects(lines, &label);
    let mut shows: Vec<Option<String>> = vec![None; lines.len()];
    for ((l, show), line) in label.iter_mut().zip(&mut shows).zip(lines) {
        if let Some(site) = site_name(line) {
            let titled = l.take().map(|(s, _)| s).filter(|s| !names_the_site(s, site, line));
            let subject = match &line.channel {
                Some(c) => Some(subjects[&(site, c.clone())].clone()),
                None => titled.clone(),
            };
            *show = line.channel.clone().or(titled);
            *l = Some((subject.unwrap_or_else(|| site.to_string()), "시청".to_string()));
        }
    }

    let mut topics: Vec<Topic> = Vec::new();
    let mut folds: Vec<Option<String>> = Vec::new();
    let mut keys: Vec<String> = Vec::new();
    let mut rest = Vec::new();
    for (i, l) in label.iter().enumerate() {
        let Some((subject, action)) = l else {
            rest.push(i);
            continue;
        };
        let name = if action.is_empty() || action == "-" || subject.ends_with(action.as_str()) { subject.clone() } else { format!("{subject} {action}") };
        let site = site_name(&lines[i]);
        let key = format!("{}{}", site.unwrap_or_default(), subject_key(subject));
        match keys.iter().position(|k| *k == key).or_else(|| topics.iter().position(|t| t.name == name)) {
            Some(t) => topics[t].lines.push(i),
            None => {
                keys.push(key);
                folds.push(site.filter(|_| shows[i].is_some()).map(|s| format!("{s} 시청")));
                topics.push(Topic { name, lines: vec![i], ms: 0 });
            }
        }
    }
    let ms_of = |t: &Topic| t.lines.iter().map(|&i| lines[i].ms).sum::<i64>();
    for t in 0..topics.len() {
        let Some(target) = folds[t].clone().filter(|_| ms_of(&topics[t]) < MIN_CHANNEL_MS) else { continue };
        let moved = std::mem::take(&mut topics[t].lines);
        match topics.iter().position(|x| x.name == target) {
            Some(j) => topics[j].lines.extend(moved),
            None => {
                topics.push(Topic { name: target, lines: moved, ms: 0 });
                folds.push(None);
            }
        }
    }
    topics.retain(|t| !t.lines.is_empty());
    for t in &mut topics {
        if t.lines.iter().any(|&i| site_name(&lines[i]).is_some_and(|s| t.name == format!("{s} 시청"))) {
            t.name = with_channels(t, lines, &shows);
        }
    }
    if !rest.is_empty() {
        topics.push(Topic { name: "기타".into(), lines: rest, ms: 0 });
    }
    for t in &mut topics {
        t.ms = ms_of(t);
    }
    topics.sort_by_key(|t| std::cmp::Reverse(t.ms));
    topics
}

pub const MIN_TOPIC_MS: i64 = 3 * 60_000;

pub fn day_topics(events: &[Event], day: &Day, topics: &[Topic], start_ms: i64, end_ms: i64) -> Vec<DayTopic> {
    let mut line_topic = vec![usize::MAX; day.lines.len()];
    let mut out: Vec<DayTopic> = Vec::new();
    let mut other: Vec<usize> = Vec::new();
    for t in topics {
        if t.name == "기타" || t.ms < MIN_TOPIC_MS {
            other.extend(&t.lines);
            continue;
        }
        for &i in &t.lines {
            line_topic[i] = out.len();
        }
        out.push(DayTopic { name: t.name.clone(), ms: t.ms, detail: detail(&day.lines, &t.lines), spans: Vec::new() });
    }
    let other_ms: i64 = other.iter().map(|&i| day.lines[i].ms).sum::<i64>() + day.dropped_ms;
    let other_idx = out.len();
    for (i, e) in events.iter().enumerate() {
        if e.act.is_away {
            continue;
        }
        let s = e.start_ms.max(start_ms);
        let end = e.end_ms.min(end_ms);
        if end <= s {
            continue;
        }
        let t = day.event_line[i].map_or(other_idx, |l| if line_topic[l] == usize::MAX { other_idx } else { line_topic[l] });
        if t == other_idx {
            continue;
        }
        let spans = &mut out[t].spans;
        match spans.last_mut() {
            Some(last) if s - last.1 <= 60_000 => last.1 = last.1.max(end),
            _ => spans.push((s, end)),
        }
    }
    if other_ms > 0 {
        out.push(DayTopic { name: "기타".into(), ms: other_ms, detail: detail(&day.lines, &other), spans: Vec::new() });
    }
    out
}

fn detail(lines: &[Line], idx: &[usize]) -> String {
    let mut names: Vec<&str> = Vec::new();
    for &i in idx {
        let n = lines[i].site.as_deref().unwrap_or(&lines[i].app);
        if !names.contains(&n) {
            names.push(n);
        }
    }
    names.truncate(3);
    names.join(", ")
}

pub struct Run {
    pub topics: Vec<Topic>,
    pub raw: String,
    pub prompt_tokens: usize,
    pub output_tokens: usize,
    pub load_secs: f32,
    pub gen_secs: f32,
}

pub fn group(model_path: &Path, lines: &[Line], known: &[String], gpu_layers: u32, progress: &mut dyn FnMut(usize, usize)) -> Result<Run> {
    let t0 = std::time::Instant::now();
    progress(0, lines.len());
    let mut backend = LlamaBackend::init()?;
    backend.void_logs();
    let params = LlamaModelParams::default().with_n_gpu_layers(gpu_layers);
    let model = LlamaModel::load_from_file(&backend, model_path, &params)?;

    let tmpl = model.chat_template(None)?;
    let msgs = [LlamaChatMessage::new("system".into(), SYSTEM.into())?, LlamaChatMessage::new("user".into(), prompt(lines, known))?];
    let tmpl_src = tmpl.to_str()?;
    let mut text = if tmpl_src.contains("<|turn>") {
        format!("<|turn>system\n{SYSTEM}<turn|>\n<|turn>user\n{}<turn|>\n<|turn>model\n", prompt(lines, known))
    } else {
        model.apply_chat_template(&tmpl, &msgs, true)?
    };
    if tmpl_src.contains("<think>") {
        text += "<think>\n\n</think>\n\n";
    }
    let vocab = model.vocab();
    let tokens = vocab.tokenize(text.as_bytes(), true, true);
    if tokens.len() + MAX_OUTPUT > N_CTX as usize {
        return Err(format!("prompt too long: {} tokens", tokens.len()).into());
    }

    let threads = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).max(1)) as i32;
    let ctx_params = LlamaContextParams::default()
        .with_n_ctx(NonZeroU32::new(N_CTX))
        .with_n_batch(N_BATCH as u32)
        .with_n_threads(threads)
        .with_n_threads_batch(threads);
    let mut ctx = model.new_context(&backend, ctx_params)?;

    let load_secs = t0.elapsed().as_secs_f32();
    let t1 = std::time::Instant::now();
    let mut batch = LlamaBatch::new(N_BATCH, 1);
    for (c, chunk) in tokens.chunks(N_BATCH).enumerate() {
        batch.clear();
        for (j, &t) in chunk.iter().enumerate() {
            let pos = c * N_BATCH + j;
            batch.add(t, pos as i32, &[0], pos + 1 == tokens.len())?;
        }
        ctx.decode(&mut batch)?;
    }

    let mut sampler = LlamaSampler::chain_simple([LlamaSampler::top_k(64), LlamaSampler::grammar(&model, GRAMMAR, "root")?, LlamaSampler::greedy()]);
    let mut out = Vec::new();
    let mut pos = tokens.len();
    let mut n_out = 0;
    let mut n_lines = 0;
    while n_out < MAX_OUTPUT && n_lines < lines.len() {
        let tok = sampler.sample(&ctx, batch.n_tokens() - 1);
        if vocab.is_eog(tok) {
            break;
        }
        let piece = vocab.token_to_piece(tok, false, None);
        let new_lines = piece.iter().filter(|&&b| b == b'\n').count();
        if new_lines > 0 {
            n_lines += new_lines;
            progress(n_lines.min(lines.len()), lines.len());
        }
        out.extend(piece);
        n_out += 1;
        batch.clear();
        batch.add(tok, pos as i32, &[0], true)?;
        pos += 1;
        ctx.decode(&mut batch)?;
    }
    progress(lines.len(), lines.len());
    let raw = String::from_utf8_lossy(&out).into_owned();
    let topics = assign(lines, &raw);
    Ok(Run { topics, raw, prompt_tokens: tokens.len(), output_tokens: n_out, load_secs, gen_secs: t1.elapsed().as_secs_f32() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use privatei_core::Activity;

    fn ev(start: i64, end: i64, process: &str, title: &str, away: bool) -> Event {
        Event { id: 0, start_ms: start, end_ms: end, act: Activity { process: process.into(), title: title.into(), url: None, domain: None, channel: None, is_away: away } }
    }

    #[test]
    fn noise_is_stripped() {
        assert_eq!(strip_noise("(3) 받은편지함"), "받은편지함");
        assert_eq!(strip_noise("⠋ ✳ Claude Code"), "Claude Code");
        assert_eq!(strip_noise("● main.rs"), "main.rs");
        assert_eq!(strip_noise("(주)회사 공지"), "(주)회사 공지");
        assert_eq!(strip_noise("[PR] 리뷰"), "[PR] 리뷰");
    }

    #[test]
    fn lines_merge_suffixes_and_skip_away() {
        let m = 60_000;
        let events = [
            ev(0, 10 * m, "msedge.exe", "강의 노트 - 개인 - Microsoft\u{200b} Edge", false),
            ev(10 * m, 15 * m, "msedge.exe", "(2) 강의 노트 - 개인 - Microsoft Edge", false),
            ev(15 * m, 20 * m, "msedge.exe", "쇼핑 - 개인 - Microsoft Edge", false),
            ev(20 * m, 25 * m, "msedge.exe", "뉴스 - 개인 - Microsoft Edge", false),
            ev(25 * m, 90 * m, "LockApp.exe", "잠금", true),
            ev(90 * m, 90 * m + 1000, "notepad.exe", "메모", false),
        ];
        let day = day_lines(&events, 0, 100 * m);
        let titles: Vec<(&str, i64)> = day.lines.iter().map(|l| (l.title.as_str(), l.ms / m)).collect();
        assert_eq!(titles, [("강의 노트", 15), ("뉴스", 5), ("쇼핑", 5)]);
        assert_eq!(day.dropped_ms, 1000);
    }

    #[test]
    fn topics_get_spans_and_small_ones_fold() {
        let m = 60_000;
        let events = [
            ev(0, 10 * m, "code.exe", "x - Code", false),
            ev(10 * m, 12 * m, "notepad.exe", "y - Notepad", false),
            ev(12 * m, 20 * m, "code.exe", "x - Code", false),
            ev(20 * m, 30 * m, "LockApp.exe", "", true),
            ev(30 * m, 30 * m + 500, "a.exe", "z", false),
        ];
        let day = day_lines(&events, 0, 40 * m);
        let topics = assign(&day.lines, "1|X|일\n2|Y|일\n");
        let got = day_topics(&events, &day, &topics, 0, 40 * m);
        let want = [
            DayTopic { name: "X 일".into(), ms: 18 * m, detail: "code".into(), spans: vec![(0, 10 * m), (12 * m, 20 * m)] },
            DayTopic { name: "기타".into(), ms: 2 * m + 500, detail: "notepad".into(), spans: vec![] },
        ];
        assert_eq!(got, want);
    }

    #[test]
    fn assign_groups_by_subject() {
        let l = |ms| Line { app: "whale".into(), site: None, channel: None, title: "t".into(), ms };
        let mut lines = vec![l(10), l(20), l(30), l(40), l(50)];
        let yt = |ms, c: Option<&str>| Line { app: "whale".into(), site: Some("m.youtube.com".into()), channel: c.map(Into::into), title: "v".into(), ms };
        lines.extend([yt(5, None), yt(6, Some("짧은 채널")), yt(MIN_CHANNEL_MS, Some("슈카월드"))]);
        let raw = "1|해리 포터|찾아보기
2| 해리포터 |시청
2|다른 것|중복
3|-|-
9|범위 밖|x
6|슈카월드|시청
4|기타|x
5|운영체제 과제|과제
";
        let got: Vec<(String, Vec<usize>, i64)> = assign(&lines, raw).into_iter().map(|t| (t.name, t.lines, t.ms)).collect();
        assert_eq!(got, [("유튜브(슈카월드) 시청".into(), vec![7], MIN_CHANNEL_MS), ("기타".into(), vec![2, 3], 70), ("운영체제 과제".into(), vec![4], 50), ("해리 포터 찾아보기".into(), vec![0, 1], 30), ("유튜브 시청(짧은 채널, 슈카월드)".into(), vec![5, 6], 11)]);
    }

    #[test]
    fn one_show_on_a_channel_names_the_topic() {
        let m = 60_000;
        let line = |site: &str, c: Option<&str>, ms| Line { app: "whale".into(), site: Some(site.into()), channel: c.map(Into::into), title: "t".into(), ms: ms * m };
        let (cz, yt) = ("chzzk.naver.com", "youtube.com");
        let lines = [line(cz, Some("파카"), 290), line(cz, Some("괴물쥐"), 18), line(cz, None, 3), line(yt, Some("슈카"), 20), line(yt, Some("슈카"), 15), line(yt, Some("침착맨"), 12), line(cz, Some("가"), 4), line(cz, Some("나"), 3)];
        let raw = "1|괴물컵|시청\n2|파카의 괴물컵|시청\n3|-|-\n4|환율|시청\n5|반도체|시청\n6|침착맨|시청\n7|가|시청\n8|-|-\n";
        let got: Vec<(String, i64)> = assign(&lines, raw).into_iter().map(|t| (t.name, t.ms / m)).collect();
        assert_eq!(got, [("파카의 괴물컵 시청".to_string(), 290), ("유튜브(슈카) 시청".to_string(), 35), ("괴물쥐의 괴물컵 시청".to_string(), 18), ("유튜브(침착맨) 시청".to_string(), 12), ("치지직 시청(가, 나)".to_string(), 10)]);
    }

    #[test]
    fn a_show_without_a_channel_names_the_topic() {
        let line = |site: &str, min: i64| Line { app: "whale".into(), site: Some(site.into()), channel: None, title: "t".into(), ms: min * 60_000 };
        let lines = [line("laftel.net", 22), line("laftel.net", 2), line("laftel.net", 5), line("netflix.com", 6), line("netflix.com", 2), line("youtube.com", 60), line("youtube.com", 11), line("game.example", 12)];
        let raw = "1|투명한 밤|시청\n2|투명한 밤|시청\n3|라프텔|찾아보기\n4|에반게리온|시청\n5|-|-\n6|YouTube|시청\n7|롤|시청\n8|롤|플레이\n";
        let got: Vec<(String, i64)> = assign(&lines, raw).into_iter().map(|t| (t.name, t.ms / 60_000)).collect();
        assert_eq!(got, [("유튜브 시청".to_string(), 60), ("투명한 밤 시청".to_string(), 24), ("롤 플레이".to_string(), 12), ("롤 시청".to_string(), 11), ("Netflix 시청(에반게리온)".to_string(), 8), ("라프텔 시청".to_string(), 5)]);
    }

    #[test]
    fn live_titles_and_repeated_videos_get_a_channel() {
        let m = 60_000;
        let mut events = [
            ev(0, 10 * m, "whale.exe", "파카 - 괴물컵 - 결승 [제작지원] - CHZZK - Whale", false),
            ev(10 * m, 14 * m, "whale.exe", "영상 - YouTube - Whale", false),
            ev(14 * m, 15 * m, "whale.exe", "영상 - YouTube - Whale", false),
            ev(15 * m, 17 * m, "whale.exe", "파카 채널 - CHZZK - Whale", false),
        ];
        for (e, url) in events.iter_mut().zip(["chzzk.naver.com/live/x", "www.youtube.com/watch", "www.youtube.com/watch", "chzzk.naver.com/x"]) {
            e.act.url = Some(url.into());
            e.act.domain = Some(url.split('/').next().unwrap().trim_start_matches("www.").into());
        }
        events[2].act.channel = Some("조강현".into());
        let got: Vec<_> = day_lines(&events, 0, 60 * m).lines.into_iter().map(|l| (l.title, l.channel, l.ms / m)).collect();
        assert_eq!(got[0], ("괴물컵 - 결승 [제작지원]".into(), Some("파카".into()), 10));
        assert_eq!((got[1].1.as_deref(), got[1].2), (Some("조강현"), 5));
        assert_eq!(got[2].1, None);
    }

    #[test]
    fn prompt_lists_names_from_other_days() {
        let lines = [Line { app: "a".into(), site: None, channel: None, title: "x|y".into(), ms: 90_000 }];
        assert_eq!(prompt(&lines, &[]), "1. a | - | x/y | 2분\n");
        let p = prompt(&lines, &["엔드필드 플레이".into(), "TFT".into()]);
        assert!(p.starts_with("다른 날에 쓴 주제 이름: 엔드필드 플레이, TFT\n"));
        assert!(p.ends_with("1. a | - | x/y | 2분\n"));
    }

    #[test]
    fn apps_with_one_title_are_named_by_it() {
        let line = |app: &str, title: &str| Line { app: app.into(), site: None, channel: None, title: title.into(), ms: 10 };
        let lines = [line("TFTClient", "TFT"), line("Endfield", "Endfield"), line("Endfield", "Endfield"), line("Endfield", "Endfield"), line("Endfield", "Endfield"), line("Endfield", "UIPlatform"), line("Code", "a.rs - Visual Studio Code"), line("Discord", "일반 | MS"), line("whale", "뉴스")];
        let raw = "1|롤|플레이\n2|엔필드|플레이\n3|엔필드|플레이\n4|엔필드|플레이\n5|엔필드|플레이\n6|엔필드|플레이\n7|앱|개발\n8|디스코드|대화\n9|뉴스|읽기\n";
        let got: Vec<(String, i64)> = assign(&lines, raw).into_iter().map(|t| (t.name, t.ms)).collect();
        assert_eq!(got, [("Endfield".to_string(), 50), ("TFT".to_string(), 10), ("앱 개발".to_string(), 10), ("디스코드 대화".to_string(), 10), ("뉴스 읽기".to_string(), 10)]);
    }

    #[test]
    fn game_client_and_match_become_one_topic() {
        let line = |app: &str, title: &str, ms| Line { app: app.into(), site: None, channel: None, title: title.into(), ms };
        let lines = [line("League of Legends", "League of Legends (TM) Client", 70), line("LeagueClientUx", "League of Legends", 11), line("TFTClient", "TFT", 5)];
        let got: Vec<(String, i64)> = assign(&lines, "1|롤|플레이\n2|롤 클라이언트|대기\n3|롤|플레이\n").into_iter().map(|t| (t.name, t.ms)).collect();
        assert_eq!(got, [("League of Legends".to_string(), 81), ("TFT".to_string(), 5)]);
        assert_eq!(clean_app_title("Riot Client"), "Riot Client");
        assert_eq!(clean_app_title("Some Game™ Launcher"), "Some Game");
    }
}

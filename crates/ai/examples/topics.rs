use chrono::{Days, Local, NaiveDate, TimeZone};
use std::path::PathBuf;
use std::time::Instant;

fn hm(ms: i64) -> String {
    let m = (ms + 30_000) / 60_000;
    if m >= 60 { format!("{}시간 {}분", m / 60, m % 60) } else { format!("{m}분") }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(date) = args.first().and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()) else {
        eprintln!("usage: topics <YYYY-MM-DD> [model.gguf] [--gpu N] [--db path]");
        std::process::exit(2);
    };
    let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let model = args.get(1).filter(|a| !a.starts_with("--")).map(PathBuf::from);
    let gpu: u32 = flag("--gpu").and_then(|n| n.parse().ok()).unwrap_or(0);
    let db = flag("--db").map(PathBuf::from).unwrap_or_else(|| {
        let appdata = PathBuf::from(std::env::var("APPDATA").expect("APPDATA"));
        let new = appdata.join("PrivateI").join("privatei.db");
        if new.exists() { new } else { appdata.join("Meander").join("meander.db") }
    });

    let midnight = |d: NaiveDate| Local.from_local_datetime(&d.and_hms_opt(0, 0, 0).unwrap()).earliest().unwrap().timestamp_millis();
    let start = midnight(date);
    let end = midnight(date.checked_add_days(Days::new(1)).unwrap());

    let store = privatei_store::Store::open(&db).expect("open database");
    let events = store.events_between(start, end).expect("query");
    let day = privatei_ai::day_lines(&events, start, end);
    println!("{} events -> {} lines, {} left out (lines under 1 minute)\n", events.len(), day.lines.len(), hm(day.dropped_ms));
    let key = |d: NaiveDate| d.format("%Y-%m-%d").to_string();
    let known = store.topic_names(&key(date - Days::new(14)), &key(date + Days::new(14)), &key(date)).expect("names");

    let Some(model) = model else {
        print!("{}", privatei_ai::prompt(&day.lines, &known));
        return;
    };
    let t = Instant::now();
    let mut steps = Vec::new();
    let run = privatei_ai::group(&model, &day.lines, &known, gpu, &mut |done, total| steps.push((done, total))).expect("group");
    let secs = t.elapsed().as_secs_f32();
    let verbose = args.iter().any(|a| a == "-v");
    if verbose {
        println!("{}", run.raw);
        println!("progress: {} updates, first {:?}, last {:?}", steps.len(), steps.first(), steps.last());
    }
    for topic in &run.topics {
        let mut apps: Vec<&str> = Vec::new();
        for &i in &topic.lines {
            let a = day.lines[i].site.as_deref().unwrap_or(&day.lines[i].app);
            if !apps.contains(&a) {
                apps.push(a);
            }
        }
        apps.truncate(4);
        println!("{:>10}  {}  ({})", hm(topic.ms), topic.name, apps.join(", "));
        if verbose {
            for &i in &topic.lines {
                let l = &day.lines[i];
                println!("{:>14}  {} | {}", hm(l.ms), l.app, l.title);
            }
        }
    }
    println!(
        "\n{} | {:.1}s (load {:.1}s, run {:.1}s) | prompt {} tokens, output {} tokens",
        model.file_name().unwrap().to_string_lossy(),
        secs,
        run.load_secs,
        run.gen_secs,
        run.prompt_tokens,
        run.output_tokens
    );
}

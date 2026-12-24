use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    let hours: i64 = std::env::args().nth(1).and_then(|h| h.parse().ok()).unwrap_or(24);
    let path = std::path::PathBuf::from(std::env::var("APPDATA").expect("APPDATA")).join("PrivateI").join("privatei.db");
    let store = privatei_store::Store::open(&path).expect("open database");
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64;
    let events = store.events_between(now - hours * 3_600_000, now + 60_000).expect("query");
    println!("{} events in {}", events.len(), path.display());
    for e in events {
        let a = &e.act;
        println!(
            "#{:<5} {:>5}s ago  {:>6}s  {}{} | {} | {}",
            e.id,
            (now - e.end_ms) / 1000,
            (e.end_ms - e.start_ms) / 1000,
            if a.is_away { "[away] " } else { "" },
            a.process,
            a.title,
            a.url.as_deref().unwrap_or("-"),
        );
    }
}

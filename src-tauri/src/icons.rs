use privatei_store::{Error, Store};
use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

const ROUND: Duration = Duration::from_secs(30 * 60);

pub fn start(app: AppHandle, db_path: &Path) -> Result<(), Error> {
    let store = Store::open(db_path)?;
    std::thread::Builder::new()
        .name("icons".into())
        .spawn(move || {
            let mut failed = HashSet::new();
            loop {
                let apps = fill(store.missing_app_icons(), &mut failed, |n| privatei_platform::find_exe(n).and_then(|p| privatei_platform::exe_icon(&p)), |n, png| store.save_icon(n, png));
                let sites = fill(store.missing_site_icons(), &mut failed, privatei_platform::browser_favicon, |d, png| store.save_site_icon(d, png));
                if apps || sites {
                    let _ = app.emit("icons", ());
                }
                std::thread::sleep(ROUND);
            }
        })
        .expect("spawn icons thread");
    Ok(())
}

fn fill(
    missing: Result<Vec<String>, Error>,
    failed: &mut HashSet<String>,
    find: impl Fn(&str) -> Option<Vec<u8>>,
    save: impl Fn(&str, &[u8]) -> Result<(), Error>,
) -> bool {
    let mut saved = false;
    for name in missing.unwrap_or_default() {
        if failed.contains(&name) {
            continue;
        }
        match find(&name) {
            Some(png) => saved |= save(&name, &png).is_ok(),
            None => {
                failed.insert(name);
            }
        }
    }
    saved
}

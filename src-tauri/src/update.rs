use serde::Serialize;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tauri::{AppHandle, Emitter};

pub const REPO: &str = "nnhs7/private-i";

#[derive(Clone, Default, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Status {
    #[default]
    Idle,
    Checking,
    Latest,
    Available { version: String, size: u64 },
    Downloading { version: String, done: u64, size: u64 },
    Installing,
    Failed { error: String },
}

#[derive(Default)]
pub struct Update {
    status: Arc<Mutex<Status>>,
    release: Arc<Mutex<Option<privatei_net::Release>>>,
}

fn newer(latest: &str, current: &str) -> bool {
    let parse = |v: &str| v.split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    parse(latest) > parse(current)
}

impl Update {
    pub fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }

    fn set(&self, app: &AppHandle, s: Status) {
        *self.status.lock().unwrap() = s;
        let _ = app.emit("update", ());
    }

    pub fn check(&self, app: &AppHandle) {
        self.set(app, Status::Checking);
        let s = match privatei_net::latest_release(REPO) {
            Ok(Some(r)) if newer(&r.version, env!("CARGO_PKG_VERSION")) => {
                let s = Status::Available { version: r.version.clone(), size: r.size };
                *self.release.lock().unwrap() = Some(r);
                s
            }
            Ok(_) => Status::Latest,
            Err(e) => Status::Failed { error: e.to_string() },
        };
        self.set(app, s);
    }

    pub fn install(&self, app: AppHandle) -> Result<(), String> {
        let r = self.release.lock().unwrap().take().ok_or("no update to install")?;
        let (status, release) = (self.status.clone(), self.release.clone());
        std::thread::Builder::new()
            .name("update".into())
            .spawn(move || {
                let me = Update { status, release };
                let dest = std::env::temp_dir().join(format!("PrivateI_{}_x64-setup.exe", r.version));
                me.set(&app, Status::Downloading { version: r.version.clone(), done: 0, size: r.size });
                let mut last = Instant::now();
                let result = privatei_net::download(&r.url, &dest, r.size, &r.sha256, &AtomicBool::new(false), |done| {
                    if let Status::Downloading { done: d, .. } = &mut *me.status.lock().unwrap() {
                        *d = done;
                    }
                    if last.elapsed().as_millis() >= 500 {
                        last = Instant::now();
                        let _ = app.emit("update", ());
                    }
                })
                .and_then(|()| privatei_net::run_installer(&dest));
                match result {
                    Ok(()) => {
                        me.set(&app, Status::Installing);
                        app.exit(0);
                    }
                    Err(e) => {
                        *me.release.lock().unwrap() = Some(r);
                        me.set(&app, Status::Failed { error: e.to_string() });
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn versions_compare_numerically() {
        assert!(super::newer("0.10.0", "0.9.3"));
        assert!(super::newer("1.0", "0.9.9"));
        assert!(!super::newer("0.3.0", "0.3.0"));
        assert!(!super::newer("0.2.9", "0.3.0"));
    }
}

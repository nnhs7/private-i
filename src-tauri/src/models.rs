use privatei_store::Store;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tauri::{AppHandle, Emitter, Manager};

pub struct Model {
    pub id: &'static str,
    pub name: &'static str,
    pub note: &'static str,
    pub file: &'static str,
    url: &'static str,
    size: u64,
    sha256: &'static str,
}

pub const MODELS: &[Model] = &[
    Model {
        id: "qwen3.5-9b",
        name: "Qwen3.5 9B",
        note: "주제 이름이 가장 구체적이에요. 메모리 8GB 정도 필요해요.",
        file: "Qwen3.5-9B-Q4_K_M.gguf",
        url: "https://huggingface.co/unsloth/Qwen3.5-9B-GGUF/resolve/3885219b6810b007914f3a7950a8d1b469d598a5/Qwen3.5-9B-Q4_K_M.gguf",
        size: 5_680_522_464,
        sha256: "03b74727a860a56338e042c4420bb3f04b2fec5734175f4cb9fa853daf52b7e8",
    },
    Model {
        id: "gemma-4-e4b",
        name: "Gemma 4 E4B",
        note: "9B보다 빠르지만 이름이 조금 덜 구체적이에요. 메모리 7GB 정도 필요해요.",
        file: "gemma-4-E4B-it-Q4_K_M.gguf",
        url: "https://huggingface.co/unsloth/gemma-4-E4B-it-GGUF/resolve/bfc15c382204943c3a8fff0c750b94ae2364d7a3/gemma-4-E4B-it-Q4_K_M.gguf",
        size: 4_977_171_584,
        sha256: "85a896a047553e842f25297ee5b031d64ff30147d9c4af17b1e4b394cd1fab87",
    },
    Model {
        id: "qwen3.5-4b",
        name: "Qwen3.5 4B",
        note: "가장 가벼워요. 메모리가 8GB인 PC에 맞아요.",
        file: "Qwen3.5-4B-Q4_K_M.gguf",
        url: "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/e87f176479d0855a907a41277aca2f8ee7a09523/Qwen3.5-4B-Q4_K_M.gguf",
        size: 2_740_937_888,
        sha256: "00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4",
    },
];

const DEFAULT: &str = "qwen3.5-9b";
const GB: u64 = 1 << 30;

pub fn selected(store: &Store) -> &'static Model {
    let id = store.get("model").ok().flatten();
    MODELS.iter().find(|m| Some(m.id) == id.as_deref()).unwrap_or_else(|| find(DEFAULT).unwrap())
}

fn find(id: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.id == id)
}

fn recommended(ram: u64) -> &'static str {
    if ram >= 15 * GB { "qwen3.5-9b" } else { "qwen3.5-4b" }
}

#[derive(Clone, Serialize)]
pub struct Download {
    id: &'static str,
    done: u64,
    size: u64,
    error: Option<String>,
}

pub struct Models {
    pub dir: PathBuf,
    download: Arc<Mutex<Option<Download>>>,
    cancel: Arc<AtomicBool>,
}

#[derive(Serialize)]
pub struct ModelView {
    id: &'static str,
    name: &'static str,
    note: &'static str,
    size: u64,
    installed: bool,
    recommended: bool,
}

#[derive(Serialize)]
pub struct ModelsView {
    models: Vec<ModelView>,
    selected: &'static str,
    ram: u64,
    dir: String,
    download: Option<Download>,
}

impl Models {
    pub fn new(dir: PathBuf) -> Models {
        Models { dir, download: Default::default(), cancel: Default::default() }
    }

    pub fn path(&self, m: &Model) -> PathBuf {
        self.dir.join(m.file)
    }

    pub fn view(&self, store: &Store) -> ModelsView {
        let ram = privatei_platform::total_ram();
        let rec = recommended(ram);
        ModelsView {
            models: MODELS
                .iter()
                .map(|m| ModelView { id: m.id, name: m.name, note: m.note, size: m.size, installed: self.path(m).exists(), recommended: m.id == rec })
                .collect(),
            selected: selected(store).id,
            ram,
            dir: self.dir.display().to_string(),
            download: self.download.lock().unwrap().clone(),
        }
    }

    pub fn start(&self, app: AppHandle, id: &str) -> Result<(), String> {
        let m = find(id).ok_or("unknown model")?;
        let mut dl = self.download.lock().unwrap();
        if dl.as_ref().is_some_and(|d| d.error.is_none()) {
            return Err("a download is already running".into());
        }
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        *dl = Some(Download { id: m.id, done: 0, size: m.size, error: None });
        drop(dl);
        self.cancel.store(false, Ordering::Relaxed);
        let (download, cancel, dest) = (self.download.clone(), self.cancel.clone(), self.path(m));
        std::thread::Builder::new()
            .name("download".into())
            .spawn(move || run(app, m, &dest, download, cancel))
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

fn run(app: AppHandle, m: &'static Model, dest: &Path, download: Arc<Mutex<Option<Download>>>, cancel: Arc<AtomicBool>) {
    let mut last = Instant::now();
    let result = privatei_net::download(m.url, dest, m.size, m.sha256, &cancel, |done| {
        if let Some(d) = download.lock().unwrap().as_mut() {
            d.done = done;
        }
        if last.elapsed().as_millis() >= 500 {
            last = Instant::now();
            let _ = app.emit("models", ());
        }
    });
    let mut dl = download.lock().unwrap();
    match result {
        Ok(()) => {
            *dl = None;
            if let Some(db) = app.try_state::<crate::Db>() {
                let _ = db.0.lock().unwrap().set("model", m.id);
            }
        }
        Err(e) if e.to_string() == privatei_net::CANCELLED => *dl = None,
        Err(e) => {
            if let Some(d) = dl.as_mut() {
                d.error = Some(e.to_string());
            }
        }
    }
    drop(dl);
    let _ = app.emit("models", ());
    let _ = app.emit("topics", ());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_consistent() {
        assert!(find(DEFAULT).is_some());
        assert!(find(recommended(32 * GB)).is_some() && find(recommended(8 * GB)).is_some());
        for m in MODELS {
            assert_eq!(m.sha256.len(), 64);
            assert!(m.url.starts_with("https://huggingface.co/") && m.url.ends_with(m.file));
        }
    }
}

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod icons;
mod models;
mod topics;
mod tracker;
mod update;

use privatei_core::{DayView, Settings};
use privatei_store::Store;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

struct Paused(Arc<AtomicBool>);
struct Db(Mutex<Store>);

fn err(e: impl ToString) -> String {
    e.to_string()
}

#[tauri::command]
fn get_day(db: State<Db>, start_ms: i64, end_ms: i64) -> Result<DayView, String> {
    let s = db.0.lock().unwrap();
    let merge_ms = s.settings().map_err(err)?.merge_seconds as i64 * 1000;
    let events = s.events_between(start_ms, end_ms).map_err(err)?;
    Ok(privatei_core::build_day(&events, start_ms, end_ms, merge_ms))
}

#[tauri::command]
fn get_topics(db: State<Db>, t: State<topics::Topics>, day: String) -> Result<topics::TopicsView, String> {
    topics::view(&db.0.lock().unwrap(), &t, &day).map_err(err)
}

#[tauri::command]
fn is_paused(p: State<Paused>) -> bool {
    p.0.load(Ordering::Relaxed)
}

#[tauri::command]
fn get_icons(db: State<Db>) -> Result<privatei_store::Icons, String> {
    db.0.lock().unwrap().icons().map_err(err)
}

#[tauri::command]
fn run_topics(db: State<Db>, t: State<topics::Topics>, day: String) -> Result<(), String> {
    t.request(&db.0.lock().unwrap(), &day)
}

#[tauri::command]
fn rename_topic(db: State<Db>, from: String, to: String) -> Result<(), String> {
    let to = to.trim();
    if to.is_empty() || from == "기타" {
        return Err("invalid name".into());
    }
    db.0.lock().unwrap().rename_topic(&from, to).map_err(err)
}

#[derive(Serialize)]
struct UpdateView {
    version: &'static str,
    status: update::Status,
}

#[tauri::command]
fn get_update(u: State<update::Update>) -> UpdateView {
    UpdateView { version: env!("CARGO_PKG_VERSION"), status: u.status() }
}

#[tauri::command]
async fn check_update(app: AppHandle) {
    let _ = tauri::async_runtime::spawn_blocking(move || app.state::<update::Update>().check(&app)).await;
}

#[tauri::command]
fn install_update(app: AppHandle, u: State<update::Update>) -> Result<(), String> {
    u.install(app.clone())
}

#[tauri::command]
fn get_models(db: State<Db>, m: State<models::Models>) -> models::ModelsView {
    m.view(&db.0.lock().unwrap())
}

#[tauri::command]
fn select_model(db: State<Db>, id: String) -> Result<(), String> {
    if !models::MODELS.iter().any(|m| m.id == id) {
        return Err("unknown model".into());
    }
    db.0.lock().unwrap().set("model", &id).map_err(err)
}

#[tauri::command]
fn download_model(app: AppHandle, m: State<models::Models>, id: String) -> Result<(), String> {
    m.start(app.clone(), &id)
}

#[tauri::command]
fn cancel_download(m: State<models::Models>) {
    m.cancel();
}

#[derive(Serialize, Deserialize)]
struct UiSettings {
    #[serde(flatten)]
    core: Settings,
    autostart: bool,
}

#[tauri::command]
fn get_settings(app: AppHandle, db: State<Db>) -> Result<UiSettings, String> {
    let core = db.0.lock().unwrap().settings().map_err(err)?;
    Ok(UiSettings { core, autostart: app.autolaunch().is_enabled().unwrap_or(false) })
}

#[tauri::command]
fn save_settings(app: AppHandle, db: State<Db>, settings: UiSettings) -> Result<(), String> {
    let core = Settings {
        away_minutes: settings.core.away_minutes.clamp(1, 240),
        merge_seconds: settings.core.merge_seconds.min(600),
        day_start_hour: settings.core.day_start_hour.min(6),
    };
    db.0.lock().unwrap().save_settings(&core).map_err(err)?;
    let auto = app.autolaunch();
    if settings.autostart { auto.enable() } else { auto.disable() }.map_err(err)
}

fn show(app: &AppHandle) {
    let w = match app.get_webview_window("main") {
        Some(w) => w,
        None => match WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
            .title("Private I")
            .inner_size(1100.0, 780.0)
            .min_inner_size(720.0, 520.0)
            .build()
        {
            Ok(w) => w,
            Err(_) => return,
        },
    };
    let _ = w.unminimize();
    let _ = w.set_focus();
}

fn setup_tray(app: &App, paused: Arc<AtomicBool>, poke: std::sync::mpsc::Sender<()>) -> tauri::Result<()> {
    let pause = MenuItem::with_id(app, "pause", "추적 일시정지", true, None::<&str>)?;
    let today = MenuItem::with_id(app, "today", "오늘 회고 열기", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "종료", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&pause, &today, &quit])?;
    TrayIconBuilder::with_id("main")
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip("Private I: 기록 중")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                show(tray.app_handle());
            }
        })
        .on_menu_event(move |app, e| match e.id().as_ref() {
            "pause" => {
                let now_paused = !paused.fetch_xor(true, Ordering::Relaxed);
                let _ = pause.set_text(if now_paused { "추적 재개" } else { "추적 일시정지" });
                if let Some(tray) = app.tray_by_id("main") {
                    let _ = tray.set_tooltip(Some(if now_paused { "Private I: 일시정지됨" } else { "Private I: 기록 중" }));
                }
                let _ = poke.send(());
                let _ = app.emit("paused", now_paused);
            }
            "today" => {
                show(app);
                let _ = app.emit("open-today", ());
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)))
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec!["--hidden"])))
        .invoke_handler(tauri::generate_handler![is_paused, get_day, get_topics, run_topics, rename_topic, get_icons, get_update, check_update, install_update, get_models, select_model, download_model, cancel_download, get_settings, save_settings])
        .setup(|app| {
            let data = app.path().data_dir()?;
            let dir = data.join("PrivateI");
            let old = data.join("Meander");
            std::fs::create_dir_all(&dir)?;
            if !dir.join("privatei.db").exists() && old.join("meander.db").exists() {
                for ext in ["", "-wal", "-shm"] {
                    let f = old.join(format!("meander.db{ext}"));
                    if f.exists() {
                        std::fs::rename(&f, dir.join(format!("privatei.db{ext}")))?;
                    }
                }
                let _ = std::fs::remove_dir(&old);
            }
            let db_path = dir.join("privatei.db");
            let store = Store::open(&db_path)?;

            if !cfg!(debug_assertions) && store.get("autostart_initialized")?.is_none() {
                let _ = app.autolaunch().enable();
                store.set("autostart_initialized", "1")?;
            }

            let paused = Arc::new(AtomicBool::new(false));
            let poke = tracker::start(&db_path, paused.clone())?;
            app.manage(Db(Mutex::new(store)));
            app.manage(Paused(paused.clone()));
            app.manage(update::Update::default());
            let models_dir = dir.join("models");
            app.manage(models::Models::new(models_dir.clone()));
            let t = topics::Topics::new(models_dir);
            topics::start(app.handle().clone(), &db_path, &t)?;
            icons::start(app.handle().clone(), &db_path)?;
            app.manage(t);
            setup_tray(app, paused, poke)?;

            if !std::env::args().any(|a| a == "--hidden") {
                show(app.handle());
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while starting Private I")
        .run(|_, e| {
            if let RunEvent::ExitRequested { code: None, api, .. } = e {
                api.prevent_exit();
            }
        });
}

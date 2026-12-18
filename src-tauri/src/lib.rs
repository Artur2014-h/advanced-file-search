pub mod db;
pub mod extract;
pub mod indexer;
pub mod models;
pub mod ocr;
pub mod scanner;
pub mod search;
pub mod settings;
pub mod text;
pub mod watcher;

use db::Database;
use indexer::IndexManager;
use models::*;
use parking_lot::Mutex;
use settings::SettingsManager;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use tauri::{AppHandle, Manager, State};
use watcher::WatcherManager;

static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();

pub fn app_handle() -> Option<AppHandle> {
    APP_HANDLE.get().cloned()
}

pub struct AppState {
    pub db: Arc<Database>,
    pub indexer: Arc<IndexManager>,
    pub watcher: Arc<Mutex<WatcherManager>>,
    pub settings: Arc<SettingsManager>,
    pub app_data_dir: PathBuf,
}

type CmdResult<T> = Result<T, String>;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

#[tauri::command]
async fn get_settings(state: State<'_, AppState>) -> CmdResult<AppSettings> {
    Ok(state.settings.get())
}

#[tauri::command]
async fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: AppSettings,
) -> CmdResult<AppSettings> {
    let saved = state.settings.save(settings).map_err(err)?;
    let watcher_folders = if saved.indexing.auto_index_enabled {
        saved.indexing.watched_folders.clone()
    } else {
        Vec::new()
    };
    let _ = state
        .watcher
        .lock()
        .sync(&watcher_folders, &saved.indexing.excluded_folders);
    apply_tray_language(&app, &settings::effective_language(&saved));
    Ok(saved)
}

#[tauri::command]
async fn search_files(
    state: State<'_, AppState>,
    query: SearchQuery,
) -> CmdResult<SearchResponse> {
    let db = state.db.clone();
    let settings = state.settings.get();
    tauri::async_runtime::spawn_blocking(move || search::run_search(&db, &query, &settings))
        .await
        .map_err(err)?
        .map_err(err)
}

#[tauri::command]
async fn cancel_search() -> CmdResult<()> {
    search::cancel_search();
    Ok(())
}

#[tauri::command]
async fn start_indexing(
    state: State<'_, AppState>,
    app: AppHandle,
    folders: Option<Vec<String>>,
    full_rebuild: bool,
) -> CmdResult<String> {
    let settings = state.settings.get();
    let targets = folders.unwrap_or_else(|| settings.indexing.watched_folders.clone());
    if targets.is_empty() {
        let lang = settings::effective_language(&settings);
        return Err(if lang == "ru" {
            "Папки для индексации не выбраны. Добавьте папки в разделе «Индексация».".into()
        } else {
            "No folders configured for indexing. Add folders in Indexing.".into()
        });
    }
    state
        .indexer
        .start_indexing(app, targets, full_rebuild)
        .map_err(err)
}

#[tauri::command]
async fn pause_indexing(state: State<'_, AppState>) -> CmdResult<()> {
    state.indexer.pause();
    Ok(())
}

#[tauri::command]
async fn resume_indexing(state: State<'_, AppState>) -> CmdResult<()> {
    state.indexer.resume();
    Ok(())
}

#[tauri::command]
async fn stop_indexing(state: State<'_, AppState>) -> CmdResult<()> {
    state.indexer.stop();
    Ok(())
}

#[tauri::command]
async fn get_index_status(state: State<'_, AppState>) -> CmdResult<IndexStatus> {
    Ok(state.indexer.status())
}

#[tauri::command]
async fn get_index_stats(state: State<'_, AppState>) -> CmdResult<IndexStats> {
    let mut stats = state.db.get_index_stats().map_err(err)?;
    let status = state.indexer.status();
    let settings = state.settings.get();
    stats.pending = status.pending_files;
    stats.watched_folders = settings.indexing.watched_folders;
    Ok(stats)
}

#[tauri::command]
async fn get_search_history(
    state: State<'_, AppState>,
    limit: Option<i64>,
) -> CmdResult<Vec<SearchHistoryItem>> {
    state
        .db
        .get_search_history(limit.unwrap_or(100))
        .map_err(err)
}

#[tauri::command]
async fn clear_search_history(state: State<'_, AppState>) -> CmdResult<()> {
    state.db.clear_search_history().map_err(err)
}

#[tauri::command]
async fn delete_history_item(state: State<'_, AppState>, id: i64) -> CmdResult<()> {
    state.db.delete_history_item(id).map_err(err)
}

#[tauri::command]
async fn get_saved_searches(state: State<'_, AppState>) -> CmdResult<Vec<SavedSearch>> {
    state.db.get_saved_searches().map_err(err)
}

#[tauri::command]
async fn save_search(
    state: State<'_, AppState>,
    name: String,
    query: SearchQuery,
) -> CmdResult<SavedSearch> {
    state.db.save_search(&name, &query).map_err(err)
}

#[tauri::command]
async fn delete_saved_search(state: State<'_, AppState>, id: i64) -> CmdResult<()> {
    state.db.delete_saved_search(id).map_err(err)
}

#[tauri::command]
async fn update_saved_search(
    state: State<'_, AppState>,
    id: i64,
    name: String,
    query: SearchQuery,
) -> CmdResult<SavedSearch> {
    state
        .db
        .update_saved_search(id, &name, &query)
        .map_err(err)
}

#[tauri::command]
async fn open_file(path: String) -> CmdResult<()> {
    open::that_detached(&path).map_err(err)
}

#[tauri::command]
async fn open_file_location(path: String) -> CmdResult<()> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer.exe")
            .arg(format!("/select,{path}"))
            .spawn()
            .map_err(err)?;
        return Ok(());
    }
    #[allow(unreachable_code)]
    {
        let p = std::path::Path::new(&path);
        let dir = p.parent().unwrap_or(p);
        open::that_detached(dir).map_err(err)
    }
}

#[tauri::command]
async fn read_file_preview(
    path: String,
    max_chars: Option<usize>,
) -> CmdResult<FilePreview> {
    tauri::async_runtime::spawn_blocking(move || {
        extract::preview_file(&path, max_chars.unwrap_or(20_000))
    })
    .await
    .map_err(err)?
    .map_err(err)
}

#[tauri::command]
async fn pick_folders(app: AppHandle) -> CmdResult<Vec<String>> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = std::sync::mpsc::channel();
    app.dialog().file().pick_folders(move |folders| {
        let _ = tx.send(folders);
    });
    let res = rx.recv().map_err(err)?;
    Ok(res
        .map(|folders| {
            folders
                .into_iter()
                .filter_map(|p| p.into_path().ok().map(|path| path.to_string_lossy().to_string()))
                .collect()
        })
        .unwrap_or_default())
}

#[tauri::command]
async fn get_system_theme() -> CmdResult<String> {
    Ok(settings::system_theme())
}

#[tauri::command]
async fn export_diagnostics(state: State<'_, AppState>) -> CmdResult<String> {
    let stats = state.db.get_index_stats().map_err(err)?;
    let status = state.indexer.status();
    let settings = state.settings.get();
    let payload = serde_json::json!({
        "stats": stats,
        "status": status,
        "settings": settings,
        "version": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
    });
    serde_json::to_string_pretty(&payload).map_err(err)
}

fn tray_labels(lang: &str) -> (&'static str, &'static str) {
    if lang == "ru" {
        ("Показать", "Выход")
    } else {
        ("Show", "Quit")
    }
}

fn build_tray_menu(app: &AppHandle, lang: &str) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{Menu, MenuItem};
    let (show_label, quit_label) = tray_labels(lang);
    let show = MenuItem::with_id(app, "show", show_label, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", quit_label, true, None::<&str>)?;
    Menu::with_items(app, &[&show, &quit])
}

fn apply_tray_language(app: &AppHandle, lang: &str) {
    if let Some(tray) = app.tray_by_id("main") {
        if let Ok(menu) = build_tray_menu(app, lang) {
            let _ = tray.set_menu(Some(menu));
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let app_data_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
            std::fs::create_dir_all(&app_data_dir).map_err(|e| e.to_string())?;
            let db_path = app_data_dir.join("index.db");
            let settings_path = app_data_dir.join("settings.json");
            let db = Arc::new(Database::new(&db_path).map_err(|e| e.to_string())?);
            let settings =
                Arc::new(SettingsManager::new(settings_path).map_err(|e| e.to_string())?);
            let indexer = Arc::new(IndexManager::new(db.clone(), settings.clone()));
            let watcher = Arc::new(Mutex::new(WatcherManager::new(indexer.clone())));
            let _ = APP_HANDLE.set(app.handle().clone());

            // Sync watcher with saved settings.
            let current_settings = settings.get();
            if current_settings.indexing.auto_index_enabled {
                let _ = watcher.lock().sync(
                    &current_settings.indexing.watched_folders,
                    &current_settings.indexing.excluded_folders,
                );
            } else {
                let _ = watcher.lock().sync(&[], &[]);
            }

            // Tray icon and menu.
            #[cfg(desktop)]
            {
                use tauri::tray::TrayIconBuilder;
                let ui_lang = settings::effective_language(&settings.get());
                let menu = build_tray_menu(app.handle(), &ui_lang)?;
                let mut tray_builder = TrayIconBuilder::with_id("main")
                    .menu(&menu)
                    .tooltip("Advanced File Search")
                    .on_menu_event(|app, event| match event.id.as_ref() {
                        "show" => {
                            if let Some(window) = app.get_webview_window("main") {
                                let _ = window.show();
                                let _ = window.set_focus();
                            }
                        }
                        "quit" => {
                            app.exit(0);
                        }
                        _ => {}
                    })
                    .on_tray_icon_event(|tray, event| {
                        if let tauri::tray::TrayIconEvent::Click {
                            button: tauri::tray::MouseButton::Left,
                            ..
                        } = event
                        {
                            let app = tray.app_handle();
                            if let Some(window) = app.get_webview_window("main") {
                                let _ = window.show();
                                let _ = window.set_focus();
                            }
                        }
                    });
                if let Some(icon) = app.default_window_icon() {
                    tray_builder = tray_builder.icon(icon.clone());
                }
                let _tray = tray_builder.build(app)?;
            }

            let state = AppState {
                db,
                indexer: indexer.clone(),
                watcher: watcher.clone(),
                settings: settings.clone(),
                app_data_dir,
            };
            app.manage(state);

            // Auto-start indexing if enabled.
            let latest = settings.get();
            if latest.indexing.auto_index_enabled
                && latest.indexing.index_on_startup
                && !latest.indexing.watched_folders.is_empty()
            {
                let app_handle = app.handle().clone();
                let folders = latest.indexing.watched_folders.clone();
                let idx = indexer.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    let _ = idx.start_indexing(app_handle, folders, false);
                });
            }

            // Close to tray + autostart with --minimized starts hidden.
            if let Some(window) = app.get_webview_window("main") {
                let win = window.clone();
                let settings_clone = settings.clone();
                window.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        let s = settings_clone.get();
                        if s.general.minimize_to_tray {
                            api.prevent_close();
                            let _ = win.hide();
                        }
                    }
                });
                if std::env::args().any(|a| a == "--minimized") {
                    let _ = window.hide();
                }
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            search_files,
            cancel_search,
            start_indexing,
            pause_indexing,
            resume_indexing,
            stop_indexing,
            get_index_status,
            get_index_stats,
            get_search_history,
            clear_search_history,
            delete_history_item,
            get_saved_searches,
            save_search,
            delete_saved_search,
            update_saved_search,
            open_file,
            open_file_location,
            read_file_preview,
            pick_folders,
            get_system_theme,
            export_diagnostics,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

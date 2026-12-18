use parking_lot::Mutex;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

use crate::db::Database;
use crate::models::*;
use crate::settings::SettingsManager;
use crate::{extract, ocr, scanner};

const PROGRESS_EMIT_INTERVAL: Duration = Duration::from_millis(80);

pub struct IndexManager {
    db: Arc<Database>,
    settings: Arc<SettingsManager>,
    status: Arc<Mutex<IndexStatus>>,
    stop_flag: Arc<AtomicBool>,
    pause_flag: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
}

impl IndexManager {
    pub fn new(db: Arc<Database>, settings: Arc<SettingsManager>) -> Self {
        Self {
            db,
            settings,
            status: Arc::new(Mutex::new(IndexStatus::default())),
            stop_flag: Arc::new(AtomicBool::new(false)),
            pause_flag: Arc::new(AtomicBool::new(false)),
            running: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn status(&self) -> IndexStatus {
        self.status.lock().clone()
    }

    pub fn pause(&self) {
        if !self.running.load(Ordering::SeqCst) {
            return;
        }
        self.pause_flag.store(true, Ordering::SeqCst);
        let mut status = self.status.lock();
        if status.state != "stopping" {
            status.state = "paused".into();
            status.message = Some("Indexing paused".into());
            status.last_update = Some(now_iso());
        }
    }

    pub fn resume(&self) {
        self.pause_flag.store(false, Ordering::SeqCst);
        let mut status = self.status.lock();
        if status.state == "paused" {
            status.state = "indexing".into();
            status.message = Some("Indexing resumed".into());
        }
        status.last_update = Some(now_iso());
    }

    pub fn stop(&self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        self.pause_flag.store(false, Ordering::SeqCst);
        let mut status = self.status.lock();
        if status.state == "indexing" || status.state == "paused" {
            status.state = "stopping".into();
            status.message = Some("Stopping...".into());
            status.last_update = Some(now_iso());
        }
    }

    pub fn start_indexing(
        &self,
        app: AppHandle,
        folders: Vec<String>,
        full_rebuild: bool,
    ) -> Result<String, String> {
        if self.running.swap(true, Ordering::SeqCst) {
            return Err("Indexing is already running".into());
        }
        self.stop_flag.store(false, Ordering::SeqCst);
        self.pause_flag.store(false, Ordering::SeqCst);

        let initial_snapshot = {
            let mut status = self.status.lock();
            *status = IndexStatus {
                state: "indexing".into(),
                last_update: Some(now_iso()),
                message: Some("Scanning folders...".into()),
                ..Default::default()
            };
            status.clone()
        };
        let _ = app.emit("index-status", initial_snapshot);

        let db = self.db.clone();
        let settings = self.settings.clone();
        let stop = self.stop_flag.clone();
        let pause = self.pause_flag.clone();
        let running = self.running.clone();
        let status = self.status.clone();

        std::thread::spawn(move || {
            let result = run_index_job(
                &app,
                &db,
                &settings,
                &folders,
                full_rebuild,
                &stop,
                &pause,
                &status,
            );
            let snapshot = {
                let mut s = status.lock();
                match result {
                    Ok(message) => {
                        s.state = "idle".into();
                        s.message = Some(message);
                        s.progress = 100.0;
                    }
                    Err(err) => {
                        s.state = "error".into();
                        s.message = Some(format!("Indexing error: {err}"));
                    }
                }
                s.current_path = None;
                s.last_update = Some(now_iso());
                s.clone()
            };
            running.store(false, Ordering::SeqCst);
            let _ = app.emit("index-status", snapshot);
        });

        Ok("Indexing started".into())
    }

    pub fn index_single_path(&self, app: &AppHandle, path: PathBuf) {
        // Lightweight background update; skip if full indexing is running.
        if self.running.load(Ordering::SeqCst) {
            return;
        }
        let db = self.db.clone();
        let settings = self.settings.get();
        let app = app.clone();
        std::thread::spawn(move || {
            let path_s = path.to_string_lossy().to_string();
            if !path.exists() {
                let _ = db.remove_file(&path_s);
                let _ = app.emit(
                    "index-updated",
                    serde_json::json!({"path": path_s, "action": "removed"}),
                );
                return;
            }
            let Ok(meta) = scanner::file_meta(&path) else {
                return;
            };
            if meta.is_dir {
                return;
            }
            match index_one_file(&db, &path, &meta, &settings, false) {
                Ok(true) => {
                    let _ = app.emit(
                        "index-updated",
                        serde_json::json!({"path": path_s, "action": "updated"}),
                    );
                }
                Ok(false) => {}
                Err(err) => {
                    db.log_error(&path_s, &format!("Watcher index error: {err}"));
                }
            }
        });
    }

    pub fn remove_path(&self, app: &AppHandle, path: String) {
        let db = self.db.clone();
        let app = app.clone();
        std::thread::spawn(move || {
            let _ = db.remove_file(&path);
            let _ = app.emit(
                "index-updated",
                serde_json::json!({"path": path, "action": "removed"}),
            );
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn run_index_job(
    app: &AppHandle,
    db: &Arc<Database>,
    settings_mgr: &Arc<SettingsManager>,
    folders: &[String],
    full_rebuild: bool,
    stop: &Arc<AtomicBool>,
    pause: &Arc<AtomicBool>,
    status: &Arc<Mutex<IndexStatus>>,
) -> anyhow::Result<String> {
    let settings = settings_mgr.get();
    if full_rebuild {
        let _ = db.clear_errors();
    }
    emit_status(app, status, |s| {
        s.state = "indexing".into();
        s.message = Some("Scanning files...".into());
    });

    let files = Arc::new(scanner::scan_folders(folders, &settings));
    let total = files.len() as u64;
    emit_status(app, status, |s| {
        s.pending_files = total;
        s.processed_files = 0;
        s.indexed_files = 0;
        s.errors = 0;
        s.progress = 0.0;
        s.message = Some(format!("Found {total} files"));
    });

    let processed = AtomicU64::new(0);
    let indexed = AtomicU64::new(0);
    let errors = AtomicU64::new(0);
    let next_index = AtomicUsize::new(0);
    let last_emit = Mutex::new(Instant::now() - PROGRESS_EMIT_INTERVAL);

    let thread_count = settings
        .performance
        .max_threads
        .clamp(1, 16)
        .min(files.len().max(1));

    std::thread::scope(|scope| {
        for _ in 0..thread_count {
            let db = db.clone();
            let settings = settings.clone();
            let stop = stop.clone();
            let pause = pause.clone();
            let app = app.clone();
            let status = status.clone();
            let files = files.clone();
            let processed = &processed;
            let indexed = &indexed;
            let errors = &errors;
            let next_index = &next_index;
            let last_emit = &last_emit;
            scope.spawn(move || loop {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                let index = next_index.fetch_add(1, Ordering::Relaxed);
                let Some(path) = files.get(index) else {
                    break;
                };

                while pause.load(Ordering::SeqCst) {
                    if stop.load(Ordering::SeqCst) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(120));
                }
                if stop.load(Ordering::SeqCst) {
                    break;
                }

                let path_str = path.to_string_lossy().to_string();
                match scanner::file_meta(path) {
                    Ok(meta) => match index_one_file(&db, path, &meta, &settings, full_rebuild) {
                        Ok(true) => {
                            indexed.fetch_add(1, Ordering::SeqCst);
                        }
                        Ok(false) => {}
                        Err(err) => {
                            errors.fetch_add(1, Ordering::SeqCst);
                            db.log_error(&meta.path, &err.to_string());
                        }
                    },
                    Err(err) => {
                        errors.fetch_add(1, Ordering::SeqCst);
                        db.log_error(&path_str, &err.to_string());
                    }
                }

                let done = processed.fetch_add(1, Ordering::SeqCst) + 1;
                let indexed_now = indexed.load(Ordering::SeqCst);
                let errors_now = errors.load(Ordering::SeqCst);
                let now = Instant::now();
                let should_emit = {
                    let mut last = last_emit.lock();
                    if done >= total || now.duration_since(*last) >= PROGRESS_EMIT_INTERVAL {
                        *last = now;
                        true
                    } else {
                        false
                    }
                };
                if should_emit {
                    let snapshot = {
                        let mut s = status.lock();
                        s.current_path = Some(path_str);
                        s.processed_files = done;
                        s.indexed_files = indexed_now;
                        s.errors = errors_now;
                        s.pending_files = total.saturating_sub(done);
                        s.progress = if total == 0 {
                            100.0
                        } else {
                            (done as f32 / total as f32) * 100.0
                        };
                        s.last_update = Some(now_iso());
                        s.state = if stop.load(Ordering::SeqCst) {
                            "stopping".into()
                        } else if pause.load(Ordering::SeqCst) {
                            "paused".into()
                        } else {
                            "indexing".into()
                        };
                        s.clone()
                    };
                    let _ = app.emit("index-status", snapshot);
                }

                if settings.performance.indexing_throttle_ms > 0 {
                    std::thread::sleep(Duration::from_millis(
                        settings.performance.indexing_throttle_ms,
                    ));
                }
            });
        }
    });

    if stop.load(Ordering::SeqCst) {
        return Ok(format!(
            "Indexing stopped. Processed {}, indexed {}, errors {}.",
            processed.load(Ordering::SeqCst),
            indexed.load(Ordering::SeqCst),
            errors.load(Ordering::SeqCst)
        ));
    }

    emit_status(app, status, |s| {
        s.message = Some("Cleaning removed files...".into());
        s.current_path = None;
    });
    let all_paths = db.all_indexed_paths().unwrap_or_default();
    let mut removed = 0u64;
    for path in all_paths {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        if !Path::new(&path).exists() {
            let _ = db.remove_file(&path);
            removed += 1;
        }
    }

    Ok(format!(
        "Indexing complete. Processed {} files, indexed {}, errors {}, removed {} missing.",
        processed.load(Ordering::SeqCst),
        indexed.load(Ordering::SeqCst),
        errors.load(Ordering::SeqCst),
        removed
    ))
}

fn emit_status(
    app: &AppHandle,
    status: &Arc<Mutex<IndexStatus>>,
    update: impl FnOnce(&mut IndexStatus),
) {
    let snapshot = {
        let mut s = status.lock();
        update(&mut s);
        s.last_update = Some(now_iso());
        s.clone()
    };
    let _ = app.emit("index-status", snapshot);
}

fn index_one_file(
    db: &Database,
    path: &Path,
    meta: &FileMeta,
    settings: &AppSettings,
    force: bool,
) -> anyhow::Result<bool> {
    let ext = meta.extension.to_lowercase();
    if settings
        .indexing
        .excluded_extensions
        .iter()
        .any(|e| e.trim().trim_start_matches('.').eq_ignore_ascii_case(&ext))
    {
        return Ok(false);
    }
    let max_bytes = settings
        .indexing
        .max_file_size_mb
        .saturating_mul(1024 * 1024);
    if max_bytes > 0 && meta.size > max_bytes {
        return Ok(false);
    }
    let fingerprint = format!("{}|{}", meta.size, meta.modified.clone().unwrap_or_default());
    if !force {
        if db.get_file_fingerprint(&meta.path)?.as_deref() == Some(fingerprint.as_str()) {
            return Ok(false);
        }
    }

    let is_image = extract::is_image_extension(&ext);
    let mut content = String::new();
    let mut ocr_text: Option<String> = None;

    if is_image {
        if settings.ocr.enabled {
            let max_img = settings.ocr.max_image_size_mb.saturating_mul(1024 * 1024);
            if max_img == 0 || meta.size <= max_img {
                match ocr::ocr_image(path, &settings.ocr) {
                    Ok(text) => {
                        if !text.trim().is_empty() {
                            ocr_text = Some(text);
                        }
                    }
                    Err(err) => {
                        db.log_error(&meta.path, &format!("OCR: {err}"));
                    }
                }
            }
        }
    } else if extract::supported_for_content(&ext) || !scanner::is_probably_binary(path) {
        match extract::extract_text(path, settings.performance.max_text_chars) {
            Ok(text) => content = text,
            Err(err) => {
                // Scanned PDFs have no text layer: rasterize pages and OCR them
                // locally when OCR is enabled.
                let mut handled = false;
                if ext == "pdf" && settings.ocr.enabled && settings.ocr.ocr_pdfs {
                    match ocr::ocr_pdf(path, &settings.ocr, 25) {
                        Ok(text) => {
                            content = text;
                            handled = true;
                        }
                        Err(ocr_err) => {
                            db.log_error(&meta.path, &format!("Extract: {err}; OCR: {ocr_err}"));
                            handled = true;
                        }
                    }
                }
                if !handled {
                    db.log_error(&meta.path, &format!("Extract: {err}"));
                }
            }
        }
    }

    db.upsert_file(meta, &fingerprint, &content, ocr_text.as_deref(), is_image)?;
    Ok(true)
}

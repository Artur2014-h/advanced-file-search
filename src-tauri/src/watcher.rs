use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::indexer::IndexManager;
use crate::scanner::ExclusionRules;

const DEBOUNCE_WINDOW: Duration = Duration::from_secs(2);

pub struct WatcherManager {
    watcher: Option<RecommendedWatcher>,
    indexer: Arc<IndexManager>,
}

impl WatcherManager {
    pub fn new(indexer: Arc<IndexManager>) -> Self {
        Self {
            watcher: None,
            indexer,
        }
    }

    pub fn sync(&mut self, folders: &[String], excluded: &[String]) -> anyhow::Result<()> {
        // Dropping the previous watcher closes its event channel and stops the
        // accompanying debounce worker thread.
        self.watcher = None;
        if folders.is_empty() {
            return Ok(());
        }

        let rules = Arc::new(ExclusionRules::new(excluded, &[]));
        let (tx, rx) = mpsc::channel::<PathBuf>();

        let mut watcher = RecommendedWatcher::new(
            move |res: Result<Event, notify::Error>| {
                let Ok(event) = res else { return };
                let relevant = matches!(
                    event.kind,
                    EventKind::Create(_)
                        | EventKind::Modify(_)
                        | EventKind::Remove(_)
                        | EventKind::Any
                );
                if !relevant {
                    return;
                }
                for path in event.paths {
                    if !is_ignored_path(&path, &rules) {
                        let _ = tx.send(path);
                    }
                }
            },
            Config::default().with_poll_interval(Duration::from_secs(1)),
        )?;

        for folder in folders {
            let path = PathBuf::from(folder);
            if path.exists() {
                // A single unavailable folder should not disable the watcher
                // for all other folders.
                let _ = watcher.watch(&path, RecursiveMode::Recursive);
            }
        }

        let indexer = self.indexer.clone();
        let app_handle = crate::app_handle();
        let _ = std::thread::Builder::new()
            .name("afs-watcher-debounce".into())
            .spawn(move || debounce_loop(rx, indexer, app_handle));

        self.watcher = Some(watcher);
        Ok(())
    }
}

fn is_ignored_path(path: &Path, rules: &ExclusionRules) -> bool {
    if rules.is_excluded(path) {
        return true;
    }
    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        if name.starts_with("~$") {
            return true;
        }
    }
    let lower = path.to_string_lossy().to_lowercase();
    lower.ends_with(".tmp")
        || lower.ends_with('~')
        || lower.ends_with(".crdownload")
        || lower.ends_with(".part")
        || lower.ends_with(".partial")
}

fn debounce_loop(
    rx: Receiver<PathBuf>,
    indexer: Arc<IndexManager>,
    app_handle: Option<tauri::AppHandle>,
) {
    let mut pending: HashMap<String, (PathBuf, Instant)> = HashMap::new();
    loop {
        let next_due = pending
            .values()
            .map(|(_, due)| due.saturating_duration_since(Instant::now()))
            .min();
        let received = match next_due {
            Some(wait) => rx.recv_timeout(wait),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match received {
            Ok(path) => {
                let key = path.to_string_lossy().to_string();
                pending.insert(key, (path, Instant::now() + DEBOUNCE_WINDOW));
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }

        let now = Instant::now();
        let due: Vec<String> = pending
            .iter()
            .filter(|(_, (_, due_at))| *due_at <= now)
            .map(|(key, _)| key.clone())
            .collect();
        for key in due {
            let Some((path, _)) = pending.remove(&key) else {
                continue;
            };
            let Some(app) = app_handle.as_ref() else {
                continue;
            };
            if path.is_file() {
                indexer.index_single_path(app, path);
            } else if !path.exists() {
                indexer.remove_path(app, key);
            }
            // Existing directories are ignored; their files produce own events.
        }
    }
}

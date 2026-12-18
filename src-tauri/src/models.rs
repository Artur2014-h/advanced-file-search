use chrono::Utc;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct SearchQuery {
    pub text: String,
    pub mode: SearchMode,
    pub scope: SearchScope,
    pub folders: Vec<String>,
    pub file_name_only: bool,
    pub content_only: bool,
    pub name_and_content: bool,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub use_regex: bool,
    pub extensions: Vec<String>,
    pub exclude_extensions: Vec<String>,
    pub exclude_folders: Vec<String>,
    pub min_size: Option<u64>,
    pub max_size: Option<u64>,
    pub modified_from: Option<String>,
    pub modified_to: Option<String>,
    pub created_from: Option<String>,
    pub created_to: Option<String>,
    pub max_results: Option<usize>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SearchMode {
    #[default]
    Instant,
    Live,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SearchScope {
    #[default]
    SelectedFolders,
    WholeComputer,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SearchResultItem {
    pub path: String,
    pub name: String,
    pub extension: String,
    pub size: u64,
    pub modified: Option<String>,
    pub created: Option<String>,
    pub match_count: usize,
    pub snippet: String,
    pub score: f64,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SearchResponse {
    pub results: Vec<SearchResultItem>,
    pub total: usize,
    pub scanned: usize,
    pub elapsed_ms: u128,
    pub truncated: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FilePreview {
    pub path: String,
    pub name: String,
    pub extension: String,
    pub size: u64,
    pub modified: Option<String>,
    pub is_image: bool,
    pub text: String,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FileMeta {
    pub path: String,
    pub name: String,
    pub extension: String,
    pub size: u64,
    pub modified: Option<String>,
    pub created: Option<String>,
    pub is_dir: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexStatus {
    pub state: String,
    pub current_path: Option<String>,
    pub indexed_files: u64,
    pub pending_files: u64,
    pub processed_files: u64,
    pub errors: u64,
    pub last_update: Option<String>,
    pub progress: f32,
    pub message: Option<String>,
}

impl Default for IndexStatus {
    fn default() -> Self {
        Self {
            state: "idle".into(),
            current_path: None,
            indexed_files: 0,
            pending_files: 0,
            processed_files: 0,
            errors: 0,
            last_update: None,
            progress: 0.0,
            message: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct IndexStats {
    pub total_indexed: u64,
    pub pending: u64,
    pub errors: u64,
    pub last_indexed_at: Option<String>,
    pub db_size_bytes: u64,
    pub watched_folders: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHistoryItem {
    pub id: i64,
    pub query: SearchQuery,
    pub created_at: String,
    pub result_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedSearch {
    pub id: i64,
    pub name: String,
    pub query: SearchQuery,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AppSettings {
    pub general: GeneralSettings,
    pub search: SearchSettings,
    pub indexing: IndexingSettings,
    pub ocr: OcrSettings,
    pub appearance: AppearanceSettings,
    pub performance: PerformanceSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GeneralSettings {
    pub minimize_to_tray: bool,
    pub run_on_startup: bool,
    pub show_notifications: bool,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            minimize_to_tray: true,
            run_on_startup: false,
            show_notifications: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SearchSettings {
    pub max_results: usize,
    pub snippet_length: usize,
    pub default_mode: SearchMode,
    pub show_previews: bool,
}

impl Default for SearchSettings {
    fn default() -> Self {
        Self {
            max_results: 500,
            snippet_length: 220,
            default_mode: SearchMode::Instant,
            show_previews: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct IndexingSettings {
    pub watched_folders: Vec<String>,
    pub excluded_folders: Vec<String>,
    pub excluded_extensions: Vec<String>,
    pub auto_index_enabled: bool,
    pub index_on_startup: bool,
    pub max_file_size_mb: u64,
    pub parse_archives: bool,
}

impl Default for IndexingSettings {
    fn default() -> Self {
        Self {
            watched_folders: Vec::new(),
            excluded_folders: default_excluded_folders(),
            excluded_extensions: vec![
                "exe".into(),
                "dll".into(),
                "sys".into(),
                "bin".into(),
                "iso".into(),
            ],
            auto_index_enabled: true,
            index_on_startup: true,
            max_file_size_mb: 50,
            parse_archives: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct OcrSettings {
    pub enabled: bool,
    pub languages: String,
    pub tesseract_path: Option<String>,
    pub max_image_size_mb: u64,
    pub ocr_pdfs: bool,
}

impl Default for OcrSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            languages: "eng+rus".into(),
            tesseract_path: None,
            max_image_size_mb: 20,
            ocr_pdfs: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AppearanceSettings {
    pub theme: String,
    pub accent_color: String,
    pub compact_mode: bool,
    pub language: String,
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            theme: "system".into(),
            accent_color: "#0078D4".into(),
            compact_mode: false,
            language: "system".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PerformanceSettings {
    pub max_threads: usize,
    pub indexing_throttle_ms: u64,
    pub max_text_chars: usize,
}

impl Default for PerformanceSettings {
    fn default() -> Self {
        Self {
            max_threads: default_thread_count(),
            indexing_throttle_ms: 15,
            max_text_chars: 2_000_000,
        }
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            general: GeneralSettings::default(),
            search: SearchSettings::default(),
            indexing: IndexingSettings::default(),
            ocr: OcrSettings::default(),
            appearance: AppearanceSettings::default(),
            performance: PerformanceSettings::default(),
        }
    }
}

fn default_thread_count() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get() / 2)
        .unwrap_or(2)
        .max(2)
}

pub fn default_excluded_folders() -> Vec<String> {
    let mut folders = vec![
        "C:\\Windows".into(),
        "C:\\$Recycle.Bin".into(),
        "C:\\System Volume Information".into(),
        "C:\\Program Files\\WindowsApps".into(),
    ];
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        if !local.trim().is_empty() {
            folders.push(format!("{}\\Temp", local.trim_end_matches(['\\', '/'])));
        }
    }
    folders
}

pub fn now_iso() -> String {
    Utc::now().to_rfc3339()
}

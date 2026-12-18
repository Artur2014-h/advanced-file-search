use anyhow::{Context, Result};
use std::io::Read;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

use crate::models::{AppSettings, FileMeta};

/// Pre-normalized folder/extension exclusions so a scan does not allocate and
/// lowercase the same strings for every file on disk.
pub struct ExclusionRules {
    folders: Vec<String>,
    extensions: Vec<String>,
}

impl ExclusionRules {
    pub fn new(folders: &[String], extensions: &[String]) -> Self {
        Self {
            folders: folders
                .iter()
                .map(|f| normalize_path_string(f))
                .filter(|f| !f.is_empty())
                .collect(),
            extensions: extensions
                .iter()
                .map(|e| e.trim().trim_start_matches('.').to_lowercase())
                .filter(|e| !e.is_empty())
                .collect(),
        }
    }

    pub fn from_settings(settings: &AppSettings) -> Self {
        Self::new(
            &settings.indexing.excluded_folders,
            &settings.indexing.excluded_extensions,
        )
    }

    pub fn is_excluded(&self, path: &Path) -> bool {
        let normalized = normalize_path_string(&path.to_string_lossy());
        if self.folders.iter().any(|f| is_under(&normalized, f)) {
            return true;
        }
        is_windows_noise(&normalized)
    }

    pub fn is_excluded_extension(&self, path: &Path) -> bool {
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            return false;
        };
        let ext = ext.to_lowercase();
        self.extensions.iter().any(|excluded| excluded == &ext)
    }
}

pub fn scan_folders(folders: &[String], settings: &AppSettings) -> Vec<PathBuf> {
    let rules = ExclusionRules::from_settings(settings);
    let mut files = Vec::new();
    for folder in folders {
        let root = PathBuf::from(folder);
        if !root.exists() {
            continue;
        }
        let walker = WalkDir::new(&root)
            .follow_links(false)
            .into_iter()
            .filter_entry(|entry| !rules.is_excluded(entry.path()));
        for entry in walker {
            let Ok(entry) = entry else { continue };
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            if rules.is_excluded_extension(path) {
                continue;
            }
            files.push(path.to_path_buf());
        }
    }
    files
}

pub fn is_excluded(path: &Path, excluded_folders: &[String]) -> bool {
    ExclusionRules::new(excluded_folders, &[]).is_excluded(path)
}

pub fn normalize_path_string(value: &str) -> String {
    value
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

pub fn is_under(normalized_path: &str, normalized_folder: &str) -> bool {
    normalized_path == normalized_folder
        || normalized_path
            .strip_prefix(normalized_folder)
            .map(|rest| rest.starts_with('\\'))
            .unwrap_or(false)
}

fn is_windows_noise(normalized_path: &str) -> bool {
    const MARKERS: [&str; 6] = [
        "\\$recycle.bin\\",
        "\\$recycle.bin",
        "\\system volume information\\",
        "\\system volume information",
        "\\appdata\\local\\temp\\",
        "\\appdata\\local\\temp",
    ];
    MARKERS
        .iter()
        .any(|marker| normalized_path.contains(marker))
}

pub fn file_meta(path: &Path) -> Result<FileMeta> {
    let metadata = std::fs::metadata(path)
        .with_context(|| format!("metadata failed for {}", path.display()))?;
    let modified = metadata
        .modified()
        .ok()
        .map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339());
    let created = metadata
        .created()
        .ok()
        .map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339());
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_string();
    let extension = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_lowercase();
    Ok(FileMeta {
        path: path.to_string_lossy().to_string(),
        name,
        extension,
        size: metadata.len(),
        modified,
        created,
        is_dir: metadata.is_dir(),
    })
}

pub fn is_probably_binary(path: &Path) -> bool {
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut buffer = [0u8; 1024];
    let Ok(read) = file.read(&mut buffer) else {
        return false;
    };
    if read == 0 {
        return false;
    }
    let sample = &buffer[..read];
    let nul_count = sample.iter().filter(|&&b| b == 0).count();
    nul_count > 0 && nul_count > read / 10
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excluded_folder_check_is_case_insensitive() {
        let excluded = vec!["C:\\Windows".to_string()];
        assert!(is_excluded(
            Path::new("c:\\windows\\System32\\file.dll"),
            &excluded
        ));
        assert!(is_excluded(Path::new("C:\\Windows"), &excluded));
        assert!(!is_excluded(
            Path::new("C:\\WindowsApps2\\file.txt"),
            &excluded
        ));
        assert!(!is_excluded(
            Path::new("C:\\Users\\demo\\document.txt"),
            &excluded
        ));
    }

    #[test]
    fn extension_exclusion_is_case_and_dot_insensitive() {
        let rules = ExclusionRules::new(&[], &["EXE".into(), ".Dll".into()]);
        assert!(rules.is_excluded_extension(Path::new("C:\\app\\tool.Exe")));
        assert!(rules.is_excluded_extension(Path::new("C:\\app\\lib.dll")));
        assert!(!rules.is_excluded_extension(Path::new("C:\\app\\readme.txt")));
    }
}

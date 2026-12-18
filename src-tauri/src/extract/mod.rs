use anyhow::{anyhow, Result};
use std::path::Path;

use crate::models::FilePreview;

mod office;
mod pdf;
mod text;

pub const TRUNCATION_SUFFIX: &str = "\n...[truncated]";

const TEXT_EXTENSIONS: &[&str] = &[
    "txt", "md", "log", "csv", "json", "xml", "yaml", "yml", "toml", "ini", "cfg", "conf",
    "config", "env", "gitignore", "rs", "c", "cpp", "cc", "cxx", "h", "hpp", "hh", "py", "js",
    "ts", "jsx", "tsx", "java", "go", "php", "rb", "cs", "swift", "kt", "kts", "scala", "html",
    "htm", "css", "scss", "sass", "less", "sql", "sh", "bash", "zsh", "bat", "cmd", "ps1", "psm1",
    "r", "lua", "pl", "vue", "svelte",
];

const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "bmp", "tif", "tiff", "webp", "gif"];

const DOC_EXTENSIONS: &[&str] = &[
    "pdf", "docx", "doc", "xlsx", "xls", "pptx", "ppt", "rtf", "odt", "ods", "odp",
];

pub fn is_text_extension(ext: &str) -> bool {
    TEXT_EXTENSIONS.contains(&ext.to_lowercase().as_str())
}

pub fn is_image_extension(ext: &str) -> bool {
    IMAGE_EXTENSIONS.contains(&ext.to_lowercase().as_str())
}

pub fn is_doc_extension(ext: &str) -> bool {
    DOC_EXTENSIONS.contains(&ext.to_lowercase().as_str())
}

pub fn supported_for_content(ext: &str) -> bool {
    is_text_extension(ext) || is_doc_extension(ext) || is_image_extension(ext)
}

pub fn extract_text(path: &Path, max_chars: usize) -> Result<String> {
    let max_chars = max_chars.max(1);
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let text = match ext.as_str() {
        ext if is_text_extension(ext) => text::read_text_file(path, max_chars)?,
        "pdf" => pdf::extract_pdf(path, max_chars)?,
        "docx" => office::extract_docx(path, max_chars)?,
        "xlsx" | "xls" | "ods" => office::extract_spreadsheet(path, max_chars)?,
        "pptx" => office::extract_pptx(path, max_chars)?,
        "odt" | "odp" => office::extract_opendocument(path, max_chars)?,
        "rtf" => text::extract_rtf(path, max_chars)?,
        "doc" => text::extract_doc_legacy(path, max_chars)?,
        "ppt" => text::extract_binary_office(path, max_chars)?,
        _ => {
            if crate::scanner::is_probably_binary(path) {
                return Err(anyhow!("Unsupported format: .{}", ext));
            }
            text::read_text_file(path, max_chars)?
        }
    };
    Ok(truncate_chars(&normalize_text(&text), max_chars))
}

pub fn preview_file(path_str: &str, max_chars: usize) -> Result<FilePreview> {
    let path = Path::new(path_str);
    let meta = crate::scanner::file_meta(path)?;
    let extension = meta.extension.clone();
    let is_image = is_image_extension(&extension);
    let max_chars = max_chars.clamp(256, 500_000);
    let (text, truncated) = if is_image {
        (String::new(), false)
    } else {
        let extracted = extract_text(path, max_chars)?;
        let truncated = extracted.ends_with(TRUNCATION_SUFFIX);
        (extracted, truncated)
    };
    Ok(FilePreview {
        path: meta.path,
        name: meta.name,
        extension,
        size: meta.size,
        modified: meta.modified,
        is_image,
        text,
        truncated,
    })
}

fn normalize_text(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\0', " ")
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars).collect();
    out.push_str(TRUNCATION_SUFFIX);
    out
}

pub(super) fn byte_budget(max_chars: usize) -> usize {
    max_chars
        .saturating_mul(4)
        .clamp(64 * 1024, 32 * 1024 * 1024)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join(name)
    }

    #[test]
    fn extracts_utf8_russian_fixture() {
        let text = extract_text(&fixture("sample_ru.txt"), 1000).expect("extract text");
        assert!(text.contains("Привет"));
        assert!(text.contains("Ёлка"));
    }

    #[test]
    fn extracts_json_fixture() {
        let text = extract_text(&fixture("sample.json"), 1000).expect("extract json");
        assert!(text.contains("поиск"));
    }

    #[test]
    fn respects_max_chars() {
        let text = extract_text(&fixture("sample_ru.txt"), 6).expect("extract text");
        assert!(text.starts_with("Привет"));
        assert!(text.contains("truncated"));
    }

    #[test]
    fn image_extensions_include_gif() {
        assert!(is_image_extension("gif"));
        assert!(is_image_extension("PNG"));
        assert!(!is_image_extension("pdf"));
    }
}

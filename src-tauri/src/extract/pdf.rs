use anyhow::{anyhow, Result};
use std::io::Read;
use std::path::Path;

use super::byte_budget;

pub(super) fn extract_pdf(path: &Path, max_chars: usize) -> Result<String> {
    let doc = lopdf::Document::load(path).map_err(|e| anyhow!("PDF parse error: {e}"))?;
    let limit = byte_budget(max_chars);
    let mut out = String::new();
    let mut pages: Vec<u32> = doc.get_pages().keys().copied().collect();
    pages.sort_unstable();
    for page_num in pages {
        if out.len() >= limit {
            break;
        }
        if let Ok(text) = doc.extract_text(&[page_num]) {
            if !text.trim().is_empty() {
                out.push_str(&text);
                out.push('\n');
            }
        }
    }
    if out.trim().is_empty() {
        // Fallback: loosely decode parenthesized text tokens.
        out = extract_pdf_fallback(path, limit).unwrap_or_default();
    }
    if out.trim().is_empty() {
        return Err(anyhow!(
            "No extractable text found in PDF (it may be scanned; enable OCR for PDFs)."
        ));
    }
    Ok(out)
}

fn extract_pdf_fallback(path: &Path, max_bytes: usize) -> Result<String> {
    let file = std::fs::File::open(path)?;
    let mut bytes = Vec::new();
    file.take(max_bytes as u64).read_to_end(&mut bytes)?;
    let s = String::from_utf8_lossy(&bytes);
    let mut out = String::new();
    let mut current = String::new();
    let mut in_paren = false;
    let mut escaped = false;
    for ch in s.chars() {
        if in_paren {
            if escaped {
                current.push(ch);
                escaped = false;
                continue;
            }
            match ch {
                '\\' => escaped = true,
                ')' => {
                    in_paren = false;
                    if current.len() > 2 {
                        out.push_str(&current);
                        out.push(' ');
                    }
                    current.clear();
                    if out.len() >= max_bytes {
                        break;
                    }
                }
                _ => current.push(ch),
            }
        } else if ch == '(' {
            in_paren = true;
            current.clear();
        }
    }
    Ok(out)
}

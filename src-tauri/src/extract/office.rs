use anyhow::{anyhow, Result};
use std::io::Read;
use std::path::Path;

use super::byte_budget;

pub(super) fn extract_docx(path: &Path, max_chars: usize) -> Result<String> {
    let file = std::fs::File::open(path)?;
    let mut zip = zip::ZipArchive::new(file)?;
    let limit = byte_budget(max_chars);
    let f = zip
        .by_name("word/document.xml")
        .map_err(|e| anyhow!("DOCX missing document.xml: {e}"))?;
    let xml = read_zip_entry(f, limit)?;
    let out = extract_text_from_xml(&xml);
    if out.trim().is_empty() {
        return Err(anyhow!("No text extracted from DOCX"));
    }
    Ok(out)
}

pub(super) fn extract_spreadsheet(path: &Path, max_chars: usize) -> Result<String> {
    use calamine::{open_workbook_auto, Reader};
    let mut workbook =
        open_workbook_auto(path).map_err(|e| anyhow!("Spreadsheet parse error: {e}"))?;
    let limit = byte_budget(max_chars);
    let mut out = String::new();
    let sheets = workbook.sheet_names().to_owned();
    for sheet in sheets.iter().take(20) {
        if out.len() >= limit {
            break;
        }
        if let Ok(range) = workbook.worksheet_range(sheet) {
            out.push_str(&format!("# {}\n", sheet));
            for row in range.rows().take(5000) {
                if out.len() >= limit {
                    break;
                }
                let mut line = Vec::new();
                for cell in row.iter().take(100) {
                    let value = cell.to_string();
                    if !value.is_empty() {
                        line.push(value);
                    }
                }
                if !line.is_empty() {
                    out.push_str(&line.join("\t"));
                    out.push('\n');
                }
            }
            out.push('\n');
        }
    }
    if out.trim().is_empty() {
        return Err(anyhow!("No text extracted from spreadsheet"));
    }
    Ok(out)
}

pub(super) fn extract_pptx(path: &Path, max_chars: usize) -> Result<String> {
    let file = std::fs::File::open(path)?;
    let mut zip = zip::ZipArchive::new(file)?;
    let limit = byte_budget(max_chars);
    let mut names: Vec<String> = zip
        .file_names()
        .filter(|name| name.starts_with("ppt/slides/slide") && name.ends_with(".xml"))
        .map(str::to_string)
        .collect();
    names.sort();
    let mut out = String::new();
    for name in names {
        if out.len() >= limit {
            break;
        }
        let f = zip.by_name(&name)?;
        let xml = read_zip_entry(f, limit)?;
        out.push_str(&extract_text_from_xml(&xml));
        out.push('\n');
    }
    if out.trim().is_empty() {
        return Err(anyhow!("No text extracted from PPTX"));
    }
    Ok(out)
}

pub(super) fn extract_opendocument(path: &Path, max_chars: usize) -> Result<String> {
    let file = std::fs::File::open(path)?;
    let mut zip = zip::ZipArchive::new(file)?;
    let limit = byte_budget(max_chars);
    let f = zip
        .by_name("content.xml")
        .map_err(|e| anyhow!("OpenDocument missing content.xml: {e}"))?;
    let xml = read_zip_entry(f, limit)?;
    let text = extract_text_from_xml(&xml);
    if text.trim().is_empty() {
        return Err(anyhow!("No text extracted from OpenDocument"));
    }
    Ok(text)
}

fn read_zip_entry(entry: zip::read::ZipFile<'_>, max_bytes: usize) -> Result<String> {
    let mut bytes = Vec::new();
    entry.take(max_bytes as u64).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn extract_text_from_xml(xml: &str) -> String {
    use quick_xml::events::Event;
    use quick_xml::Reader;

    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();
    let mut out = String::new();

    let push_newline = |out: &mut String| {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
    };

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Text(e)) => {
                if let Ok(text) = e.unescape() {
                    let text = text.trim();
                    if !text.is_empty() {
                        out.push_str(text);
                        out.push(' ');
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_ascii_lowercase();
                if name.ends_with(":tc") || name == "tc" {
                    if !out.ends_with('\t') {
                        out.push('\t');
                    }
                } else if name.ends_with(":p")
                    || name == "p"
                    || name.ends_with(":br")
                    || name.ends_with(":line-break")
                    || name.ends_with(":tr")
                    || name.ends_with(":line")
                {
                    push_newline(&mut out);
                } else if name.ends_with(":tab") {
                    out.push('\t');
                }
            }
            Ok(Event::Empty(ref e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_ascii_lowercase();
                if name.ends_with(":br") || name.ends_with(":line") || name.ends_with(":line-break") {
                    push_newline(&mut out);
                } else if name.ends_with(":tab") {
                    out.push('\t');
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    out
}

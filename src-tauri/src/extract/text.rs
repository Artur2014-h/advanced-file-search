use anyhow::{anyhow, Result};
use std::fs::File;
use std::io::Read;
use std::path::Path;

use super::byte_budget;

fn read_limited(path: &Path, max_bytes: usize) -> Result<Vec<u8>> {
    let file = File::open(path)?;
    let mut bytes = Vec::new();
    file.take(max_bytes as u64).read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn decode_bytes(bytes: &[u8]) -> String {
    // BOM checks first.
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = rest
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&units);
    }

    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(err) => {
            // A large file may have been cut in the middle of a UTF-8 sequence.
            if err.error_len().is_none() {
                if let Ok(prefix) = std::str::from_utf8(&bytes[..err.valid_up_to()]) {
                    return prefix.to_string();
                }
            }
            // Legacy encoding (e.g. Windows-1251): detect locally.
            let mut detector = chardetng::EncodingDetector::new();
            detector.feed(bytes, true);
            let encoding = detector.guess(None, true);
            let (decoded, _, _) = encoding.decode(bytes);
            decoded.into_owned()
        }
    }
}

pub(super) fn read_text_file(path: &Path, max_chars: usize) -> Result<String> {
    let bytes = read_limited(path, byte_budget(max_chars))?;
    Ok(decode_bytes(&bytes))
}

/// Windows-1251 upper half (0x80..=0xFF) used by legacy RTF hex escapes.
const CP1251_HIGH: [char; 128] = [
    'Ђ', 'Ѓ', '‚', 'ѓ', '„', '…', '†', '‡', '€', '‰', 'Љ', '‹', 'Њ', 'Ќ', 'Ћ', 'Џ',
    'ђ', '‘', '’', '“', '”', '•', '–', '—', '\u{FFFD}', '™', 'љ', '›', 'њ', 'ќ', 'ћ', 'џ',
    '\u{00A0}', 'Ў', 'ў', 'Ј', '¤', 'Ґ', '¦', '§', 'Ё', '©', 'Є', '«', '¬', '\u{00AD}', '®', 'Ї',
    '°', '±', 'І', 'і', 'ґ', 'µ', '¶', '·', 'ё', '№', 'є', '»', 'ј', 'Ѕ', 'ѕ', 'ї',
    'А', 'Б', 'В', 'Г', 'Д', 'Е', 'Ж', 'З', 'И', 'Й', 'К', 'Л', 'М', 'Н', 'О', 'П',
    'Р', 'С', 'Т', 'У', 'Ф', 'Х', 'Ц', 'Ч', 'Ш', 'Щ', 'Ъ', 'Ы', 'Ь', 'Э', 'Ю', 'Я',
    'а', 'б', 'в', 'г', 'д', 'е', 'ж', 'з', 'и', 'й', 'к', 'л', 'м', 'н', 'о', 'п',
    'р', 'с', 'т', 'у', 'ф', 'х', 'ц', 'ч', 'ш', 'щ', 'ъ', 'ы', 'ь', 'э', 'ю', 'я',
];

fn push_cp1251_byte(out: &mut String, byte: u8) {
    if byte < 0x80 {
        out.push(byte as char);
    } else {
        out.push(CP1251_HIGH[(byte - 0x80) as usize]);
    }
}

pub(super) fn extract_rtf(path: &Path, max_chars: usize) -> Result<String> {
    let bytes = read_limited(path, byte_budget(max_chars))?;
    let raw = decode_bytes(&bytes);
    let mut out = String::new();
    // Each entry is the skip flag for the current group level.
    let mut groups: Vec<bool> = vec![false];
    let mut skip_fallback = false;
    let mut chars = raw.chars().peekable();

    while let Some(ch) = chars.next() {
        match ch {
            '{' => {
                let parent = *groups.last().unwrap_or(&false);
                groups.push(parent);
            }
            '}' => {
                if groups.len() > 1 {
                    groups.pop();
                }
            }
            '\\' => {
                let Some(&next) = chars.peek() else { break };
                if next == '\'' {
                    chars.next();
                    let h1 = chars.next();
                    let h2 = chars.next();
                    let mut byte = 0u8;
                    if let (Some(a), Some(b)) = (h1.and_then(|c| c.to_digit(16)), h2.and_then(|c| c.to_digit(16))) {
                        byte = ((a << 4) | b) as u8;
                    }
                    if skip_fallback {
                        skip_fallback = false;
                        continue;
                    }
                    if !*groups.last().unwrap_or(&false) {
                        push_cp1251_byte(&mut out, byte);
                    }
                    continue;
                }
                if !next.is_ascii_alphabetic() {
                    // Control symbol such as \\, \{, \}, \~, \-, \_.
                    chars.next();
                    if skip_fallback {
                        skip_fallback = false;
                        continue;
                    }
                    if *groups.last().unwrap_or(&false) {
                        continue;
                    }
                    match next {
                        '\\' => out.push('\\'),
                        '{' => out.push('{'),
                        '}' => out.push('}'),
                        '~' => out.push('\u{00A0}'),
                        '_' => out.push('-'),
                        '*' => {
                            if let Some(last) = groups.last_mut() {
                                *last = true;
                            }
                        }
                        _ => {}
                    }
                    continue;
                }

                let mut word = String::new();
                while let Some(&c) = chars.peek() {
                    if c.is_ascii_alphabetic() {
                        word.push(c);
                        chars.next();
                    } else {
                        break;
                    }
                }
                let mut param = String::new();
                if let Some(&c) = chars.peek() {
                    if c == '-' {
                        param.push(c);
                        chars.next();
                    }
                }
                while let Some(&c) = chars.peek() {
                    if c.is_ascii_digit() {
                        param.push(c);
                        chars.next();
                    } else {
                        break;
                    }
                }
                // A single space terminates a control word and is not text.
                if let Some(&c) = chars.peek() {
                    if c == ' ' {
                        chars.next();
                    }
                }

                if skip_fallback && word != "u" {
                    // Fallback for a previous \uN escape was a control word;
                    // do not treat it as visible text.
                    skip_fallback = false;
                }

                let skipped = *groups.last().unwrap_or(&false);
                match word.as_str() {
                    "fonttbl" | "colortbl" | "stylesheet" | "info" | "pict" | "header"
                    | "footer" | "footnote" | "annotation" | "listtable"
                    | "listoverridetable" | "rsidtbl" | "generator" | "xmlnstbl"
                    | "themedata" | "colorschememapping" | "datastore" | "latentstyles"
                    | "fldinst" => {
                        if let Some(last) = groups.last_mut() {
                            *last = true;
                        }
                    }
                    "par" | "line" | "sect" | "page" => {
                        if !skipped && !out.ends_with('\n') {
                            out.push('\n');
                        }
                    }
                    "tab" => {
                        if !skipped {
                            out.push('\t');
                        }
                    }
                    "u" => {
                        if !skipped {
                            if let Ok(code) = param.parse::<i32>() {
                                let value = if code < 0 { code + 65536 } else { code } as u32;
                                if let Some(c) = char::from_u32(value) {
                                    out.push(c);
                                }
                            }
                        }
                        skip_fallback = true;
                    }
                    _ => {}
                }
            }
            '\r' | '\n' => {}
            _ => {
                if skip_fallback {
                    skip_fallback = false;
                    continue;
                }
                if !*groups.last().unwrap_or(&false) {
                    out.push(ch);
                }
            }
        }
    }

    let cleaned = out
        .replace("\\{", "{")
        .replace("\\}", "}")
        .replace("\\\\", "\\");
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        return Err(anyhow!("No text extracted from RTF"));
    }
    Ok(cleaned.to_string())
}

pub(super) fn extract_doc_legacy(path: &Path, max_chars: usize) -> Result<String> {
    // Best-effort: pull readable strings from a binary .doc container.
    let bytes = read_limited(path, byte_budget(max_chars))?;
    let mut out = String::new();

    // ASCII / single-byte runs.
    let mut current = String::new();
    for &b in &bytes {
        if b == 0x0A || b == 0x0D || b == 0x09 || (0x20..=0x7E).contains(&b) {
            current.push(b as char);
        } else {
            if current.trim().chars().count() >= 4 {
                out.push_str(current.trim());
                out.push('\n');
            }
            current.clear();
        }
    }
    if current.trim().chars().count() >= 4 {
        out.push_str(current.trim());
        out.push('\n');
    }

    // UTF-16LE runs (Word stores Cyrillic text this way).
    let mut units = String::new();
    let flush_units = |units: &mut String, out: &mut String| {
        if units.trim().chars().count() >= 4 {
            out.push_str(units.trim());
            out.push('\n');
        }
        units.clear();
    };
    let mut i = 0usize;
    while i + 1 < bytes.len() {
        let lo = bytes[i];
        let hi = bytes[i + 1];
        // Two printable ASCII bytes are ordinary single-byte text, not a
        // UTF-16LE code unit (which would otherwise decode into CJK garbage).
        let printable_ascii_pair = (0x20..=0x7E).contains(&lo) && (0x20..=0x7E).contains(&hi);
        let unit = u16::from_le_bytes([lo, hi]);
        let valid = !printable_ascii_pair
            && (unit == 0x09
                || unit == 0x0A
                || unit == 0x0D
                || (unit >= 0x20 && unit != 0xFFFF && unit != 0xFFFE));
        if valid {
            if let Some(c) = char::from_u32(unit as u32) {
                if c.is_control() && c != '\n' && c != '\r' && c != '\t' {
                    flush_units(&mut units, &mut out);
                } else {
                    units.push(c);
                }
            } else {
                flush_units(&mut units, &mut out);
            }
        } else {
            flush_units(&mut units, &mut out);
        }
        i += 2;
    }
    flush_units(&mut units, &mut out);

    let cleaned: String = out
        .lines()
        .map(str::trim)
        .filter(|line| line.chars().count() >= 3)
        .take(5000)
        .collect::<Vec<_>>()
        .join("\n");
    if cleaned.trim().is_empty() {
        return Err(anyhow!(
            "Legacy .doc extraction is limited on this system. Convert to DOCX/TXT for best results."
        ));
    }
    Ok(cleaned)
}

pub(super) fn extract_binary_office(path: &Path, max_chars: usize) -> Result<String> {
    // Basic readable-string extraction for old binary formats.
    let bytes = read_limited(path, byte_budget(max_chars))?;
    let mut out = String::new();
    let mut current = String::new();
    for &b in &bytes {
        if b == b'\t' || (0x20..=0x7E).contains(&b) {
            current.push(b as char);
        } else {
            if current.len() >= 5 {
                out.push_str(&current);
                out.push('\n');
            }
            current.clear();
        }
    }
    if current.len() >= 5 {
        out.push_str(&current);
        out.push('\n');
    }
    if out.trim().is_empty() {
        return Err(anyhow!("No text extracted"));
    }
    Ok(out)
}

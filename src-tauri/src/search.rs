use anyhow::{anyhow, Result};
use regex::RegexBuilder;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;
use walkdir::WalkDir;

use crate::db::Database;
use crate::models::*;
use crate::text::fold;
use crate::{extract, ocr, scanner};

static CANCEL_SEARCH: AtomicBool = AtomicBool::new(false);

pub fn cancel_search() {
    CANCEL_SEARCH.store(true, Ordering::SeqCst);
}

fn is_cancelled() -> bool {
    CANCEL_SEARCH.load(Ordering::SeqCst)
}

struct SearchHits {
    items: Vec<SearchResultItem>,
    truncated: bool,
}

pub fn run_search(
    db: &Database,
    query: &SearchQuery,
    settings: &AppSettings,
) -> Result<SearchResponse> {
    let started = Instant::now();
    CANCEL_SEARCH.store(false, Ordering::SeqCst);

    let q = query.text.trim();
    if q.is_empty() {
        return Err(anyhow!("Search query is empty"));
    }
    let max_results = query
        .max_results
        .unwrap_or(settings.search.max_results)
        .max(1)
        .min(50_000);

    let hits = match query.mode {
        SearchMode::Instant => {
            let indexed = db.indexed_count().unwrap_or(0);
            if indexed == 0 {
                // Friendly fallback: if folders are available, run a live search
                // instead of returning nothing from an empty index.
                let has_folders = match query.scope {
                    SearchScope::WholeComputer => true,
                    SearchScope::SelectedFolders => !query.folders.is_empty(),
                };
                if has_folders {
                    search_live(query, q, max_results, settings)?
                } else {
                    return Err(anyhow!(
                        "Index is empty. Add folders on the Indexing page and build the index, or switch to Live mode and choose folders."
                    ));
                }
            } else {
                search_instant(db, query, q, max_results)?
            }
        }
        SearchMode::Live => search_live(query, q, max_results, settings)?,
    };

    let cancelled = is_cancelled();
    let mut results = hits.items;
    results.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.modified.cmp(&a.modified))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    let total = results.len();
    let _ = db.add_history(query, total);
    Ok(SearchResponse {
        results,
        total,
        scanned: 0,
        elapsed_ms: started.elapsed().as_millis(),
        truncated: hits.truncated,
        error: if cancelled {
            Some("cancelled".into())
        } else {
            None
        },
    })
}

fn match_flags(query: &SearchQuery) -> (bool, bool) {
    let name_match = query.name_and_content
        || query.file_name_only
        || (!query.content_only && !query.file_name_only);
    let content_match = query.name_and_content
        || query.content_only
        || (!query.content_only && !query.file_name_only);
    (name_match, content_match)
}

fn search_instant(
    db: &Database,
    query: &SearchQuery,
    q: &str,
    max_results: usize,
) -> Result<SearchHits> {
    let filters = PreparedFilters::new(query);
    let (name_match, content_match) = match_flags(query);
    let mut out: Vec<SearchResultItem> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut truncated = false;

    // Name matches over indexed metadata.
    if name_match {
        let records = db.all_file_records()?;
        for mut item in records {
            if is_cancelled() {
                break;
            }
            if !filters.matches(&item.path) {
                continue;
            }
            if let Some((count, snippet)) = match_text(&item.name, q, query) {
                if out.len() >= max_results {
                    truncated = true;
                    break;
                }
                if seen.insert(item.path.clone()) {
                    item.match_count = count;
                    item.snippet = snippet;
                    item.score = 100.0 + count as f64;
                    item.source = "name".into();
                    out.push(item);
                }
            }
        }
    }

    if content_match && !is_cancelled() {
        let fts_query = if query.use_regex || query.case_sensitive || query.whole_word {
            String::new()
        } else {
            build_fts_query_with(q, !query.content_only)
        };

        if fts_query.is_empty() {
            // Regex / case-sensitive / whole-word queries and punctuation-only
            // queries are matched against indexed content directly.
            scan_indexed_content(db, query, q, &filters, max_results, &mut out, &mut seen, &mut truncated);
        } else {
            let fts_limit = max_results.saturating_mul(5).max(max_results);
            match db.search_fts(&fts_query, fts_limit) {
                Ok(rows) => {
                    for (mut item, raw_snippet) in rows {
                        if is_cancelled() {
                            break;
                        }
                        if !filters.matches(&item.path) {
                            continue;
                        }
                        let cleaned = clean_snippet(&raw_snippet);
                        let count = count_occurrences(&cleaned, q).max(1);
                        if let Some(existing) = out.iter_mut().find(|x| x.path == item.path) {
                            existing.match_count += count;
                            if existing.snippet.is_empty() {
                                existing.snippet = cleaned;
                            }
                            existing.score += 20.0;
                            existing.source = "name+content".into();
                        } else {
                            if out.len() >= max_results {
                                truncated = true;
                                break;
                            }
                            if seen.insert(item.path.clone()) {
                                item.match_count = count;
                                item.snippet = cleaned;
                                item.score = 60.0 + count as f64;
                                item.source = "content".into();
                                out.push(item);
                            }
                        }
                    }
                }
                Err(_) => {
                    // FTS syntax error (for example unusual punctuation):
                    // fall back to scanning indexed content with literal matching.
                    scan_indexed_content(
                        db,
                        query,
                        q,
                        &filters,
                        max_results,
                        &mut out,
                        &mut seen,
                        &mut truncated,
                    );
                }
            }
        }
    }

    Ok(SearchHits {
        items: out,
        truncated,
    })
}

#[allow(clippy::too_many_arguments)]
fn scan_indexed_content(
    db: &Database,
    query: &SearchQuery,
    q: &str,
    filters: &PreparedFilters<'_>,
    max_results: usize,
    out: &mut Vec<SearchResultItem>,
    seen: &mut HashSet<String>,
    truncated: &mut bool,
) {
    let Ok(records) = db.all_file_records() else {
        return;
    };
    for mut item in records {
        if is_cancelled() {
            break;
        }
        if seen.contains(&item.path) || !filters.matches(&item.path) {
            continue;
        }
        let indexed_content = db.get_indexed_content(&item.path).unwrap_or(None);
        let text = match indexed_content {
            Some(t) if !t.trim().is_empty() => t,
            _ => {
                let path = Path::new(&item.path);
                let ext = path
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                if extract::is_image_extension(&ext) {
                    continue;
                }
                match extract::extract_text(path, 1_000_000) {
                    Ok(t) => t,
                    Err(_) => continue,
                }
            }
        };
        if let Some((count, snippet)) = match_text(&text, q, query) {
            if out.len() >= max_results {
                *truncated = true;
                break;
            }
            if seen.insert(item.path.clone()) {
                item.match_count = count;
                item.snippet = snippet;
                item.score = 50.0 + (count.min(50)) as f64;
                item.source = "content".into();
                out.push(item);
            }
        }
    }
}

fn search_live(
    query: &SearchQuery,
    q: &str,
    max_results: usize,
    settings: &AppSettings,
) -> Result<SearchHits> {
    let filters = PreparedFilters::new(query);
    let folders = resolve_folders(query);
    if folders.is_empty() {
        return Err(anyhow!(
            "No folders selected. Choose folders or switch scope to Whole computer."
        ));
    }
    let (name_match, content_match) = match_flags(query);
    let exclusion = scanner::ExclusionRules::new(&query.exclude_folders, &[]);
    let mut out = Vec::new();
    let mut truncated = false;

    'folders: for folder in folders {
        let root = PathBuf::from(&folder);
        if !root.exists() {
            continue;
        }
        let walker = WalkDir::new(&root)
            .follow_links(false)
            .into_iter()
            .filter_entry(|entry| !exclusion.is_excluded(entry.path()));
        for entry in walker {
            if is_cancelled() {
                break 'folders;
            }
            let entry = match entry {
                Ok(e) => e,
                Err(_) => continue,
            };
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let path_str = path.to_string_lossy();
            if !filters.matches(&path_str) {
                continue;
            }

            let name = entry.file_name().to_string_lossy().into_owned();
            let mut matched = false;
            let mut total_count = 0usize;
            let mut snippet = String::new();
            let mut source = String::new();

            if name_match {
                if let Some((count, snip)) = match_text(&name, q, query) {
                    matched = true;
                    total_count += count;
                    snippet = snip;
                    source = "name".into();
                }
            }
            if content_match {
                let char_cap = if matched { 200_000 } else { 500_000 };
                let limit = settings.performance.max_text_chars.min(char_cap);
                if let Some(text) = extract_for_search(path, settings, limit) {
                    if let Some((count, snip)) = match_text(&text, q, query) {
                        total_count += count;
                        if matched {
                            source = "name+content".into();
                        } else {
                            matched = true;
                            snippet = snip;
                            source = "content".into();
                        }
                    }
                }
            }

            if matched {
                if out.len() >= max_results {
                    truncated = true;
                    break 'folders;
                }
                if let Some(mut item) = file_record_from_path(path) {
                    item.match_count = total_count;
                    item.snippet = snippet;
                    item.score = total_count as f64;
                    item.source = source;
                    out.push(item);
                }
            }
        }
    }

    Ok(SearchHits {
        items: out,
        truncated,
    })
}

fn extract_for_search(path: &Path, settings: &AppSettings, max_chars: usize) -> Option<String> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    if extract::is_image_extension(&ext) {
        if !settings.ocr.enabled {
            return None;
        }
        let max_img = settings.ocr.max_image_size_mb.saturating_mul(1024 * 1024);
        let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        if max_img > 0 && size > max_img {
            return None;
        }
        return ocr::ocr_image(path, &settings.ocr)
            .ok()
            .filter(|t| !t.trim().is_empty());
    }
    match extract::extract_text(path, max_chars) {
        Ok(t) => Some(t),
        Err(_) if ext == "pdf" && settings.ocr.enabled && settings.ocr.ocr_pdfs => {
            ocr::ocr_pdf(path, &settings.ocr, 10)
                .ok()
                .filter(|t| !t.trim().is_empty())
        }
        Err(_) => None,
    }
}

fn resolve_folders(query: &SearchQuery) -> Vec<String> {
    match query.scope {
        SearchScope::WholeComputer => {
            let mut roots = Vec::new();
            for letter in b'A'..=b'Z' {
                let root = format!("{}:\\", letter as char);
                if Path::new(&root).exists() {
                    roots.push(root);
                }
            }
            roots
        }
        SearchScope::SelectedFolders => query.folders.clone(),
    }
}

/// Precomputed filter data for a single search, avoiding repeated allocations
/// and filesystem metadata calls for every candidate file.
struct PreparedFilters<'a> {
    restrict_folders: bool,
    folders: Vec<String>,
    excluded_folders: Vec<String>,
    wanted_ext: Vec<String>,
    excluded_ext: Vec<String>,
    min_size: Option<u64>,
    max_size: Option<u64>,
    modified_from: Option<&'a str>,
    modified_to: Option<&'a str>,
    created_from: Option<&'a str>,
    created_to: Option<&'a str>,
    needs_metadata: bool,
}

impl<'a> PreparedFilters<'a> {
    fn new(query: &'a SearchQuery) -> Self {
        let clean_ext = |list: &[String]| -> Vec<String> {
            list.iter()
                .map(|e| e.trim().trim_start_matches('.').to_lowercase())
                .filter(|e| !e.is_empty())
                .collect()
        };
        let min_size = query.min_size;
        let max_size = query.max_size;
        let modified_from = query.modified_from.as_deref();
        let modified_to = query.modified_to.as_deref();
        let created_from = query.created_from.as_deref();
        let created_to = query.created_to.as_deref();
        let needs_metadata = min_size.is_some()
            || max_size.is_some()
            || modified_from.is_some()
            || modified_to.is_some()
            || created_from.is_some()
            || created_to.is_some();
        Self {
            restrict_folders: matches!(query.scope, SearchScope::SelectedFolders)
                && !query.folders.is_empty(),
            folders: query
                .folders
                .iter()
                .map(|f| normalize_path(f))
                .filter(|f| !f.is_empty())
                .collect(),
            excluded_folders: query
                .exclude_folders
                .iter()
                .map(|f| normalize_path(f))
                .filter(|f| !f.is_empty())
                .collect(),
            wanted_ext: clean_ext(&query.extensions),
            excluded_ext: clean_ext(&query.exclude_extensions),
            min_size,
            max_size,
            modified_from,
            modified_to,
            created_from,
            created_to,
            needs_metadata,
        }
    }

    fn matches(&self, path: &str) -> bool {
        let norm = normalize_path(path);
        if self.restrict_folders && !self.folders.iter().any(|folder| is_under(&norm, folder)) {
            return false;
        }
        if self.excluded_folders.iter().any(|folder| is_under(&norm, folder)) {
            return false;
        }

        let ext = Path::new(path)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        if !self.wanted_ext.is_empty() && !self.wanted_ext.iter().any(|w| w == &ext) {
            return false;
        }
        if self.excluded_ext.iter().any(|w| w == &ext) {
            return false;
        }

        if self.needs_metadata {
            if let Ok(meta) = scanner::file_meta(Path::new(path)) {
                if let Some(min) = self.min_size {
                    if meta.size < min {
                        return false;
                    }
                }
                if let Some(max) = self.max_size {
                    if meta.size > max {
                        return false;
                    }
                }
                if let Some(from) = self.modified_from {
                    if !date_gte(meta.modified.as_deref(), Some(from)) {
                        return false;
                    }
                }
                if let Some(to) = self.modified_to {
                    if !date_lte(meta.modified.as_deref(), Some(to)) {
                        return false;
                    }
                }
                if let Some(from) = self.created_from {
                    if !date_gte(meta.created.as_deref(), Some(from)) {
                        return false;
                    }
                }
                if let Some(to) = self.created_to {
                    if !date_lte(meta.created.as_deref(), Some(to)) {
                        return false;
                    }
                }
            }
        }
        true
    }
}

fn normalize_path(s: &str) -> String {
    s.replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

fn is_under(norm_path: &str, norm_folder: &str) -> bool {
    norm_path == norm_folder
        || norm_path
            .strip_prefix(norm_folder)
            .map(|rest| rest.starts_with('\\'))
            .unwrap_or(false)
}

fn parse_date(s: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(s) {
        return Some(dt.with_timezone(&chrono::Utc));
    }
    if let Ok(d) = chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return d
            .and_hms_opt(0, 0, 0)
            .map(|nd| chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(nd, chrono::Utc));
    }
    None
}

fn date_gte(value: Option<&str>, bound: Option<&str>) -> bool {
    let Some(bound) = bound else { return true };
    let Some(b) = parse_date(bound) else {
        return true;
    };
    let Some(value) = value else { return false };
    let Some(v) = parse_date(value) else {
        return false;
    };
    v >= b
}

fn date_lte(value: Option<&str>, bound: Option<&str>) -> bool {
    let Some(bound) = bound else { return true };
    let Some(b) = parse_date(bound) else {
        return true;
    };
    let Some(value) = value else { return false };
    let Some(v) = parse_date(value) else {
        return false;
    };
    // Include the whole day when the bound is date-only.
    if bound.len() == 10 {
        if let Ok(d) = chrono::NaiveDate::parse_from_str(bound, "%Y-%m-%d") {
            if let Some(end) = d.and_hms_milli_opt(23, 59, 59, 999) {
                let end =
                    chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(end, chrono::Utc);
                return v <= end;
            }
        }
    }
    v <= b
}

fn fold_regex_pattern(pattern: &str) -> String {
    pattern
        .chars()
        .map(|c| match c {
            'ё' => 'е',
            'Ё' => 'Е',
            other => other,
        })
        .collect()
}

/// Remove surrounding double quotes from a user-supplied literal phrase.
fn unquote(needle: &str) -> &str {
    let trimmed = needle.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        trimmed[1..trimmed.len() - 1].trim()
    } else {
        trimmed
    }
}

fn match_text(haystack: &str, needle: &str, query: &SearchQuery) -> Option<(usize, String)> {
    if needle.is_empty() {
        return None;
    }
    let hay = fold(haystack, query.case_sensitive);

    if query.use_regex {
        let pattern = fold_regex_pattern(needle);
        let re = RegexBuilder::new(&pattern)
            .case_insensitive(!query.case_sensitive)
            .multi_line(true)
            .build()
            .ok()?;
        let mut count = 0usize;
        let mut first: Option<(usize, usize)> = None;
        for m in re.find_iter(&hay) {
            if first.is_none() {
                first = Some((m.start(), m.end()));
            }
            count += 1;
            if count > 500 {
                break;
            }
        }
        if let Some((s, e)) = first {
            return Some((count, make_snippet(haystack, s, e)));
        }
        return None;
    }

    let trimmed = needle.trim();
    let quoted = trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"');
    let literal = if quoted { unquote(trimmed) } else { trimmed };
    if literal.is_empty() {
        return None;
    }
    let nee = fold(literal, query.case_sensitive);

    if query.whole_word {
        let pattern = format!(r"\b{}\b", regex::escape(&nee));
        let re = RegexBuilder::new(&pattern)
            .case_insensitive(false)
            .multi_line(true)
            .build()
            .ok()?;
        let mut count = 0usize;
        let mut first: Option<(usize, usize)> = None;
        for m in re.find_iter(&hay) {
            if first.is_none() {
                first = Some((m.start(), m.end()));
            }
            count += 1;
            if count > 500 {
                break;
            }
        }
        if let Some((s, e)) = first {
            return Some((count, make_snippet(haystack, s, e)));
        }
        return None;
    }

    // A quoted phrase must appear contiguously.
    if quoted {
        let pos = hay.find(&nee)?;
        let count = hay.match_indices(&nee).count();
        return Some((count, make_snippet(haystack, pos, pos + nee.len())));
    }

    // Multiple words: all terms must be present.
    let terms: Vec<&str> = nee.split_whitespace().filter(|t| !t.is_empty()).collect();
    if terms.len() > 1 {
        for term in &terms {
            if !hay.contains(term) {
                return None;
            }
        }
        let pos = hay.find(terms[0])?;
        let mut count = 0usize;
        for term in &terms {
            count += hay.match_indices(term).count();
        }
        return Some((
            count,
            make_snippet(haystack, pos, pos + terms[0].len()),
        ));
    }

    let pos = hay.find(&nee)?;
    let count = hay.match_indices(&nee).count();
    Some((count, make_snippet(haystack, pos, pos + nee.len())))
}

fn count_occurrences(haystack: &str, needle: &str) -> usize {
    let needle = unquote(needle);
    if needle.is_empty() {
        return 0;
    }
    let hay = fold(haystack, false);
    let nee = fold(needle, false);
    let terms: Vec<&str> = nee.split_whitespace().filter(|t| !t.is_empty()).collect();
    if terms.len() > 1 {
        return terms
            .iter()
            .map(|term| hay.match_indices(term).count())
            .sum();
    }
    hay.match_indices(&nee).count()
}

fn floor_char_boundary(s: &str, mut index: usize) -> usize {
    index = index.min(s.len());
    while index > 0 && !s.is_char_boundary(index) {
        index -= 1;
    }
    index
}

fn make_snippet(text: &str, start: usize, end: usize) -> String {
    let start = floor_char_boundary(text, start);
    let end = floor_char_boundary(text, end).max(start);

    // 90 characters of context before and 140 after the match.
    let mut from = start;
    for (idx, _) in text[..start].char_indices().rev().take(90) {
        from = idx;
    }
    let mut to = end;
    let mut taken = 0usize;
    for (idx, ch) in text[end..].char_indices() {
        if taken >= 140 {
            break;
        }
        to = end + idx + ch.len_utf8();
        taken += 1;
    }

    let mut snippet: String = text[from..to].to_string();
    snippet = snippet.split_whitespace().collect::<Vec<_>>().join(" ");
    if from > 0 {
        snippet = format!("…{snippet}");
    }
    if to < text.len() {
        snippet.push('…');
    }
    snippet
}

fn clean_snippet(s: &str) -> String {
    s.replace("[[", "")
        .replace("]]", "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn fts_terms(q: &str) -> Vec<String> {
    let trimmed = q.trim();
    let quoted = trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"');
    let terms: Vec<String> = if quoted {
        let inner = trimmed.trim_matches('"').trim();
        if inner.is_empty() {
            Vec::new()
        } else {
            vec![inner.to_string()]
        }
    } else {
        trimmed
            .split_whitespace()
            .map(|t| t.trim_matches(|c: char| !c.is_alphanumeric() && c != '_' && c != '-'))
            .filter(|t| !t.is_empty() && t.chars().any(|c| c.is_alphanumeric()))
            .map(str::to_string)
            .collect()
    };
    terms
}

/// FTS5's unicode61 tokenizer folds case but treats `ё` and `е` as different
/// tokens. Expand each `е`/`ё` position into both variants so raw text columns
/// can be queried directly, which in turn makes FTS5 snippets center on the
/// actual match and preserve the original letter case.
const MAX_FTS_VARIANTS: usize = 128;

fn yo_variants(term: &str) -> Option<Vec<String>> {
    let mut variants = vec![String::new()];
    for ch in term.chars() {
        if matches!(ch, 'е' | 'Е' | 'ё' | 'Ё') {
            if variants.len().saturating_mul(2) > MAX_FTS_VARIANTS {
                return None;
            }
            let mut next = Vec::with_capacity(variants.len() * 2);
            for variant in variants {
                let mut with_e = variant.clone();
                with_e.push('е');
                next.push(with_e);
                let mut with_yo = variant;
                with_yo.push('ё');
                next.push(with_yo);
            }
            variants = next;
        } else {
            let lower: String = ch.to_lowercase().collect();
            for variant in &mut variants {
                variant.push_str(&lower);
            }
        }
    }
    Some(variants)
}

fn phrase_expr(column: &str, variant: &str) -> String {
    format!("{column}:\"{}\"", variant.replace('"', "\"\""))
}

#[cfg(test)]
fn build_fts_query(q: &str) -> String {
    build_fts_query_with(q, true)
}

fn build_fts_query_with(q: &str, include_name: bool) -> String {
    let terms = fts_terms(q);
    if terms.is_empty() {
        return String::new();
    }
    let mut groups = Vec::with_capacity(terms.len());
    for term in &terms {
        let Some(variants) = yo_variants(term) else {
            // Extremely rare query word with too many е/ё positions: let the
            // caller fall back to direct content scanning.
            return String::new();
        };
        if variants.is_empty() {
            return String::new();
        }
        let mut parts = Vec::with_capacity(variants.len() * 2);
        if include_name {
            for variant in &variants {
                parts.push(phrase_expr("name", variant));
            }
        }
        for variant in &variants {
            parts.push(phrase_expr("content", variant));
        }
        groups.push(format!("({})", parts.join(" OR ")));
    }
    groups.join(" AND ")
}

fn file_record_from_path(path: &Path) -> Option<SearchResultItem> {
    let meta = scanner::file_meta(path).ok()?;
    Some(SearchResultItem {
        path: meta.path,
        name: meta.name,
        extension: meta.extension,
        size: meta.size,
        modified: meta.modified,
        created: meta.created,
        match_count: 0,
        snippet: String::new(),
        score: 0.0,
        source: String::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn literal_query(text: &str) -> SearchQuery {
        SearchQuery {
            text: text.to_string(),
            mode: SearchMode::Instant,
            scope: SearchScope::SelectedFolders,
            name_and_content: true,
            ..Default::default()
        }
    }

    #[test]
    fn fts_query_expands_yo_variants_on_raw_columns() {
        let q = build_fts_query("Ёлка");
        assert_eq!(
            q,
            "(name:\"елка\" OR name:\"ёлка\" OR content:\"елка\" OR content:\"ёлка\")"
        );
        assert_eq!(
            build_fts_query_with("Ёлка", false),
            "(content:\"елка\" OR content:\"ёлка\")"
        );
    }

    #[test]
    fn literal_match_treats_yo_as_e() {
        let q = literal_query("елка");
        assert!(match_text("Ёлка стоит в лесу", "елка", &q).is_some());
        assert!(match_text("Елка стоит в лесу", "ёлка", &q).is_some());
    }

    #[test]
    fn whole_word_match_handles_yo() {
        let mut q = literal_query("ёжик");
        q.whole_word = true;
        assert!(match_text("Ёжик бежит по тропинке", "ёжик", &q).is_some());
        assert!(match_text("Ёжики бегут", "ёжик", &q).is_none());
    }

    #[test]
    fn case_sensitive_still_normalizes_yo_case_preserving() {
        let mut q = literal_query("Елка");
        q.case_sensitive = true;
        assert!(match_text("Ёлка", "Елка", &q).is_some());
        assert!(match_text("елка", "Елка", &q).is_none());
    }

    #[test]
    fn indexed_content_finds_yo_through_fts() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let db_path = std::env::temp_dir().join(format!(
            "afs_test_{}_{}.db",
            std::process::id(),
            unique
        ));
        let db = Database::new(&db_path).expect("create db");
        let meta = FileMeta {
            path: "C:\\fixture\\note.txt".into(),
            name: "note.txt".into(),
            extension: "txt".into(),
            size: 20,
            modified: None,
            created: None,
            is_dir: false,
        };
        db.upsert_file(&meta, "hash", "Ёлка и ёжик", None, false)
            .expect("upsert");
        let rows = db
            .search_fts(&build_fts_query("елка"), 10)
            .expect("fts search");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0.path, meta.path);
        let rows2 = db
            .search_fts(&build_fts_query("ёжик"), 10)
            .expect("fts search yo");
        assert_eq!(rows2.len(), 1);
        drop(db);
        let _ = std::fs::remove_file(&db_path);
        let _ = std::fs::remove_file(db_path.with_extension("db-wal"));
        let _ = std::fs::remove_file(db_path.with_extension("db-shm"));
    }

    fn make_test_engine(tag: &str) -> (Database, AppSettings, std::path::PathBuf) {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        // Keep test fixtures outside %TEMP% because the scanner intentionally
        // skips AppData\Local\Temp noise.
        let base = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("it-tests");
        let dir = base.join(format!("afs_it_{tag}_{}_{}", std::process::id(), unique));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let db = Database::new(&dir.join("index.db")).expect("create db");
        (db, AppSettings::default(), dir)
    }

    #[test]
    fn live_search_finds_yo_equivalent_in_files() {
        let (db, mut settings, dir) = make_test_engine("live");
        let content_dir = dir.join("docs");
        std::fs::create_dir_all(&content_dir).expect("docs dir");
        std::fs::write(content_dir.join("report.txt"), "Проект Ёлка: ёжик и поиск")
            .expect("write report");
        std::fs::write(content_dir.join("other.md"), "Елка без ё").expect("write other");
        settings.performance.max_text_chars = 10_000;

        let query = SearchQuery {
            text: "елка".into(),
            mode: SearchMode::Live,
            scope: SearchScope::SelectedFolders,
            folders: vec![content_dir.to_string_lossy().to_string()],
            name_and_content: true,
            ..Default::default()
        };
        let resp = run_search(&db, &query, &settings).expect("live search");
        let names: Vec<&str> = resp.results.iter().map(|r| r.name.as_str()).collect();
        assert!(names.contains(&"report.txt"), "results: {names:?}");
        assert!(names.contains(&"other.md"), "results: {names:?}");
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn instant_search_uses_indexed_content() {
        let (db, settings, dir) = make_test_engine("instant");
        let meta = FileMeta {
            path: "C:\\fixture\\indexed.txt".into(),
            name: "indexed.txt".into(),
            extension: "txt".into(),
            size: 20,
            modified: None,
            created: None,
            is_dir: false,
        };
        db.upsert_file(&meta, "hash", "Содержимое про Ёлку и поиск", None, false)
            .expect("upsert");
        let query = SearchQuery {
            text: "елку".into(),
            mode: SearchMode::Instant,
            scope: SearchScope::WholeComputer,
            name_and_content: true,
            ..Default::default()
        };
        let resp = run_search(&db, &query, &settings).expect("instant search");
        assert_eq!(resp.total, 1);
        assert_eq!(resp.results[0].name, "indexed.txt");
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn instant_snippet_shows_context_around_match() {
        let (db, settings, dir) = make_test_engine("snippet");
        let meta = FileMeta {
            path: "C:\\fixture\\long.txt".into(),
            name: "long.txt".into(),
            extension: "txt".into(),
            size: 500,
            modified: None,
            created: None,
            is_dir: false,
        };
        let mut content = "начало ".repeat(120);
        content.push_str("уникальноеслово ");
        content.push_str(&"конец ".repeat(80));
        db.upsert_file(&meta, "hash", &content, None, false)
            .expect("upsert");
        let query = SearchQuery {
            text: "уникальноеслово".into(),
            mode: SearchMode::Instant,
            scope: SearchScope::WholeComputer,
            name_and_content: true,
            ..Default::default()
        };
        let resp = run_search(&db, &query, &settings).expect("instant search");
        assert_eq!(resp.total, 1);
        let snippet = &resp.results[0].snippet;
        assert!(
            snippet.contains("уникальноеслово"),
            "snippet should contain the match: {snippet}"
        );
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn raw_fts_columns_match_case_insensitively_and_snippet_near_match() {
        let (db, _settings, dir) = make_test_engine("rawfts");
        let meta = FileMeta {
            path: "C:\\fixture\\raw.txt".into(),
            name: "raw.txt".into(),
            extension: "txt".into(),
            size: 500,
            modified: None,
            created: None,
            is_dir: false,
        };
        let mut content = "начало ".repeat(120);
        content.push_str("УникальноеСлово ");
        content.push_str(&"конец ".repeat(80));
        db.upsert_file(&meta, "hash", &content, None, false)
            .expect("upsert");
        let rows = db
            .search_fts("content:\"уникальноеслово\"", 10)
            .expect("raw fts");
        assert_eq!(rows.len(), 1, "raw content column should be case-insensitive");
        eprintln!("RAW SNIPPET = {}", rows[0].1);
        assert!(rows[0].1.contains("УникальноеСлово") || rows[0].1.to_lowercase().contains("уникальноеслово"), "snippet = {}", rows[0].1);
        let yo = FileMeta {
            path: "C:\\fixture\\yo.txt".into(),
            name: "Ёлка.txt".into(),
            extension: "txt".into(),
            size: 20,
            modified: None,
            created: None,
            is_dir: false,
        };
        db.upsert_file(&yo, "hash", "Ёлка и ёжик", None, false).expect("upsert yo");
        let rows_yo = db
            .search_fts("(name:\"елка\" OR name:\"ёлка\" OR content:\"елка\" OR content:\"ёлка\")", 10)
            .expect("yo variants");
        assert_eq!(rows_yo.len(), 1, "yo variants should match");
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn content_only_skips_name_only_matches() {
        let (db, settings, dir) = make_test_engine("content_only");
        let meta = FileMeta {
            path: "C:\\fixture\\elka.txt".into(),
            name: "elka.txt".into(),
            extension: "txt".into(),
            size: 20,
            modified: None,
            created: None,
            is_dir: false,
        };
        db.upsert_file(&meta, "hash", "совершенно другой текст", None, false)
            .expect("upsert");
        let query = SearchQuery {
            text: "elka".into(),
            mode: SearchMode::Instant,
            scope: SearchScope::WholeComputer,
            content_only: true,
            ..Default::default()
        };
        let resp = run_search(&db, &query, &settings).expect("instant search");
        assert_eq!(resp.total, 0);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn punctuation_query_falls_back_to_content_scan() {
        let (db, settings, dir) = make_test_engine("punct");
        let meta = FileMeta {
            path: "C:\\fixture\\price.txt".into(),
            name: "price.txt".into(),
            extension: "txt".into(),
            size: 20,
            modified: None,
            created: None,
            is_dir: false,
        };
        db.upsert_file(&meta, "hash", "цена 100 рублей!!!", None, false)
            .expect("upsert");
        let query = SearchQuery {
            text: "!!!".into(),
            mode: SearchMode::Instant,
            scope: SearchScope::WholeComputer,
            name_and_content: true,
            ..Default::default()
        };
        let resp = run_search(&db, &query, &settings).expect("instant search");
        assert_eq!(resp.total, 1);
        assert_eq!(resp.results[0].name, "price.txt");
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

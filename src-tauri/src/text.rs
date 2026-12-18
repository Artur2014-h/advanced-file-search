//! Shared text normalization for Russian/Cyrillic search.
//!
//! `ё`/`Ё` are treated as equivalent to `е`/`Е` both in the FTS index and in
//! live search comparisons. Case-insensitive mode lowercases the text while
//! preserving the `ё -> е` folding.

pub fn fold(text: &str, case_sensitive: bool) -> String {
    if case_sensitive {
        let mut out = String::with_capacity(text.len());
        for ch in text.chars() {
            out.push(match ch {
                'ё' => 'е',
                'Ё' => 'Е',
                other => other,
            });
        }
        out
    } else {
        let mut out = String::with_capacity(text.len());
        for ch in text.to_lowercase().chars() {
            out.push(if ch == 'ё' { 'е' } else { ch });
        }
        out
    }
}

pub fn normalize_for_fts(text: &str) -> String {
    fold(text, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_yo_case_insensitively() {
        assert_eq!(fold("Ёлка ёжик Ель", false), "елка ежик ель");
        assert_eq!(fold("Ёлка ёжик Ель", true), "Елка ежик Ель");
    }

    #[test]
    fn keeps_non_russian_text() {
        assert_eq!(normalize_for_fts("Hello World 123"), "hello world 123");
        assert_eq!(fold("Straße ЁЖ", false), "straße еж");
    }
}

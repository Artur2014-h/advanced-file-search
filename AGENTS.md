# AGENTS.md - Advanced File Search

## Project
- Name: **Advanced File Search**
- Goal: Full-featured Windows 10/11 desktop app for fast filename + full-text search across documents, source code, and images (with OCR).
- Stack: Tauri 2 + Rust backend + React/TypeScript frontend + SQLite/FTS5.

## Non-negotiable rules
- Implement real functionality (no fake/mock search results, no stub buttons).
- Keep the app fully local/private: never send files, extracted text, or OCR results to external servers.
- Do not delete/overwrite user files. Read-only access for indexed content.
- Preserve existing working features when adding new ones.
- Prefer modular architecture; add formats/features via handlers/modules, not rewrites.
- Full Russian localization is required (RU default on Russian Windows, EN secondary). No mixed RU/EN UI except accepted tech names.
- Support Russian search correctly (Cyrillic case-insensitive, Ё/Е equivalence normalization, UTF-8 everywhere).
- Save progress after each completed stage (update PROGRESS.md). Update PROJECT_CONTEXT.md on architecture changes.
- Before starting work: read AGENTS.md, PROGRESS.md, PROJECT_CONTEXT.md and verify actual code state.
- Do not mark tasks complete unless verified (build/test/manual check as applicable).

## Architecture (modules)
- `db` (SQLite schema + FTS5 + queries; raw `name`/`content` FTS columns with query-side `Ё/Е` expansion; legacy schema migration)
- `scanner` (filesystem walk, case-insensitive exclusions, metadata)
- `extract/` (`mod.rs` entry + `text.rs`/`pdf.rs`/`office.rs` format handlers)
- `ocr` (Tesseract integration + scanned PDF rasterize+OCR, local)
- `indexer` (index build/update, progress, throttling, OCR pipeline)
- `watcher` (filesystem changes -> incremental index updates)
- `search` (instant/live search, `PreparedFilters`, ranking, snippets)
- `text` (case + Ё/Е normalization shared by index and search)
- `settings` (persisted JSON settings, autostart/theme/language)
- `lib/main` (Tauri commands, app state, tray)
- `src/pages`, `src/components`, `src/lib`, `src/i18n` (React UI modules)
- `scripts/`, `docs/` (tooling, docs)

## Dev/test rules
- Use test fixtures (not real user documents).
- Handle access-denied/corrupt files gracefully (log, continue).
- Avoid loading whole large files into memory; cap extracted text.
- Keep UI responsive (async commands, background indexing thread).
- Verify after each stage: `cargo check` (backend), frontend typecheck/build when toolchain available.

## Progress system
- `AGENTS.md` = permanent rules (this file).
- `PROGRESS.md` = current status, completed/remaining, issues, next step.
- `PROJECT_CONTEXT.md` = technical context/decisions/structure.

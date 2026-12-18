# PROJECT_CONTEXT — Advanced File Search

## Overview
- Desktop app: **Advanced File Search** (Windows 10/11)
- Stack: **Tauri 2 + Rust backend + React/TypeScript frontend**
- DB: **SQLite + FTS5** (app data: `index.db`, `settings.json`)
- OCR: **Tesseract CLI** (local, optional) + **Poppler `pdftoppm` / MuPDF `mutool`** для сканированных PDF
- Логотип/иконка: синяя плитка с белой буквой **s**
- Версия: `0.1.0`

## Structure
- `src-tauri/src/`
  - `lib.rs` — Tauri-команды, состояние, трей (RU/EN через `apply_tray_language`), закрытие в трей, `--minimized`
  - `main.rs` — точка входа
  - `models.rs` — модели `SearchQuery`, `AppSettings` и др.; `#[serde(default)]` для совместимости со старыми JSON/историей
  - `db.rs` — SQLite, миграции, FTS5 (`path UNINDEXED, name, content`), история, сохранённые запросы; транзакционные `upsert_file`/`remove_file`; 1 тест миграции
  - `scanner.rs` — обход файлов, регистронезависимые исключения, метаданные, эвристика бинарности; 2 теста
  - `extract/` — `mod.rs` (точка входа, предпросмотр, лимит символов; 4 теста), `text.rs` (текст/код, кодировки BOM/UTF-8/chardetng, RTF, DOC best-effort), `pdf.rs` (PDF через lopdf + fallback), `office.rs` (DOCX через zip + quick-xml, таблицы calamine, PPTX/ODT/ODP, XML)
  - `ocr.rs` — Tesseract для изображений; `ocr_pdf` (рендер `pdftoppm`/`mutool` во временный каталог + Tesseract, до 25 страниц)
  - `indexer.rs` — индексация, прогресс/пауза/стоп, OCR изображений и сканированных PDF, ошибки, точечные обновления watcher
  - `watcher.rs` — наблюдение (`notify`), debounce 2 сек, фильтр временных файлов и исключений
  - `search.rs` — instant/live поиск, `PreparedFilters`, фильтры, сниппеты, сортировка, отмена; fallback на live при пустом индексе; 11 тестов
  - `text.rs` — `fold` (`lowercase` + `ё→е`; case-sensitive: `ё→е`, `Ё→Е`), `normalize_for_fts`; 2 теста
  - `settings.rs` — настройки, системная тема/язык Windows (реестр), автозапуск (HKCU Run)
- `src/`
  - `App.tsx` — bootstrap, тема (`data-theme`), язык (`html lang`), провайдер i18n, страницы, подписка на `index-status`, `matchMedia`
  - `components/` — `NavItem`, `SettingsRow`, `Toggle`
  - `pages/` — `SearchPage` (фильтры, предпросмотр, сохранение, очередь запросов), `IndexingPage` (настройки индексации + статистика), `QueriesPage` (saved+history), `SettingsPage` (тема/язык сохраняются сразу), `AboutPage` (диагностика)
  - `i18n/` — `ru.ts`, `en.ts` (227 ключей), провайдер, `detectLangFromSystemLocale`
  - `lib/` — `tauri.ts`, `errors.ts`, `statusMessage.ts`, `format.ts`
  - `styles/index.css` — Fluent-подобные стили (Windows 10 Fluent)
- `src-tauri/tests/fixtures/` — тестовые фикстуры (`sample_ru.txt`, `sample.json`)
- `src-tauri/icons/` — PNG/ICO/ICNS с буквой `s`; `public/icon.svg` — favicon
- `.github/workflows/` — `ci.yml` (проверки на Windows) и `release.yml` (сборка MSI/NSIS и GitHub Release по тегу `v*` / вручную)
- `.gitignore`, `.gitattributes` — исключение сборочных артефактов и правила переводов строк
- `scripts/` — `check-i18n.mjs`, `collect-release.ps1`, `smoke-test-release.ps1`
- `docs/` — `USER_GUIDE.md`, `ARCHITECTURE.md`, `BUILD.md`, `TZ.md`, `RELEASE_NOTES_v0.1.0.md`
- `release/` — локальные установщики и `SHA256SUMS.txt`
- `README.md`, `CHANGELOG.md`, `PROGRESS.md`, `PROJECT_CONTEXT.md`

## Key decisions
- **Тема/язык**: в `SettingsPage` выбор языка/темы сразу вызывает `onSave`; `App` применяет `data-theme`, `--accent`, `lang`; системная тема синхронизируется через `matchMedia`, меню трея пересобирается в `save_settings`.
- **Ё/Е в FTS**: FTS5 `unicode61` не приравнивает `ё` к `е`. Индекс `file_fts` хранит оригинальные `name`/`content` (сниппеты и подсветка получают реальный регистр и контекст). При построении запроса (не в тестах) `yo_variants` разворачивает каждую позицию `е/ё` в оба варианта (лимит 128 комбинаций, иначе fallback на чтение контента). Колонки `name_norm`/`content_norm` больше не используются.
- **Миграция БД**: при открытии старые таблицы `files` дополняются недостающими колонками, устаревшие индексы `idx_files_*` удаляются, устаревший `file_fts` (включая схему с `*_norm`) пересоздаётся и перезаполняется из `files.content`/`ocr_text` в транзакции.
- **Поиск**: `PreparedFilters` заранее нормализует папки/расширения; метаданные ФС читаются только при фильтрах размера/даты. Case-sensitive/whole-word/regex и пунктуационные запросы идут в scan по сохранённому контенту/файлам. Fallback: пустой индекс + выбранные папки → live.
- **OCR PDF**: при отсутствии текстового слоя в PDF и включённых `ocr.enabled` + `ocr.ocr_pdfs` выполняется локальный рендер страниц (до 25 при индексации, до 10 в live) через `pdftoppm` или `mutool` и Tesseract; при отсутствии рендерера ошибка логируется без остановки индексации.
- **Локализация**: backend возвращает статусы/ошибки на английском как технические строки, frontend локализует известные сообщения (`statusMessage.ts`, `errors.ts`); меню трея и часть ошибок backend локализуются по языку настроек/системы. UI-строки — только через `t()`.
- **Безопасность**: файлы только читаются; сетевые сервисы не используются; при ошибках доступа/парсинга индексация продолжается.
- **Зависимости**: удалены прямые `once_cell` (используется `std::sync::OnceLock`), `docx-rs` (DOCX через `zip` + `quick-xml`), `num_cpus` (`available_parallelism`), `tauri-plugin-shell` (и его capability/JS-пакет), frontend `@tauri-apps/plugin-dialog` и `@tauri-apps/plugin-shell`; оставлен `tauri-plugin-dialog` для `pick_folders`. `zip` закреплён `=2.1.6` для совместимости.
- **Сборка**: workspace-профиль release в корневом `Cargo.toml` (`thin LTO`, `codegen-units = 4`, `opt-level = "s"`, `strip`, `panic = "abort"`). `package-lock.json` синхронизирован с `package.json`. Скрипты `build:installers` и `tauri` используют локальный CLI из `@tauri-apps/cli` (`tauri build --bundles msi,nsis`). `release/` в `.gitignore` и не коммитится — артефакты публикуются через GitHub Actions в GitHub Release.

## Build/deploy
- Frontend build: `npm.cmd run build`
- i18n check: `npm.cmd run check:i18n`
- Backend: `npm.cmd run check:rust`, `npm.cmd run test:rust`
- Dev: `npm.cmd run tauri -- dev` (Vite на `http://127.0.0.1:1420`)
- Installers: `npm.cmd run build:installers` → `target/release/bundle/{msi,nsis}/`; `npm.cmd run collect:release` → `release/`; `npm.cmd run smoke:release`
- GitHub: `CI` workflow проверяет push/PR в `main`; `Release` workflow по тегу `v*` (совпадающему с версией в `tauri.conf.json`) собирает установщики, `SHA256SUMS.txt` и публикует GitHub Release; ручной `workflow_dispatch` даёт артефакты без релиза. `release/` не коммитится.
- Сборка и проверки выполняются полностью локально (Git/CI не требуются для работы приложения).

## Update
- Last updated: 2026-12-18

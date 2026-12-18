# PROGRESS — Advanced File Search

## Project
- Name: Advanced File Search
- Last update: 2026-12-18
- Current stage: **Stage 16 — подготовка к публикации на GitHub**: код переписан и оптимизирован, структура упорядочена, тесты и сборки пройдены, установщики MSI/NSIS пересобраны и проверены, документация обновлена, добавлены Git/GitHub Actions файлы для CI и релизов.

## Completed
- [x] Tauri 2 + Rust + React/TS + SQLite/FTS5; модули `db/scanner/extract/ocr/indexer/watcher/search/text/settings/models`.
- [x] Мгновенный (FTS5) и live-поиск, фильтры, сортировка, предпросмотр, действия с файлами, отмена поиска.
- [x] Индексация с прогрессом/паузой/стопом, автоиндексация, watcher с учётом исключений.
- [x] Извлечение текста из текстовых/кодовых форматов, PDF, DOCX, XLS/XLSX/ODS, PPTX, ODT/ODP, RTF, DOC (best-effort).
- [x] OCR изображений (Tesseract, локально, включая GIF) и пайплайн OCR сканированных PDF (`pdftoppm`/`mutool` + Tesseract).
- [x] Русская локализация RU/EN: полные словари (227 ключей), паритет ключей, локализация трея/статусов/типовых ошибок, экрана загрузки и ошибки выбора папок; RU по умолчанию на русской Windows.
- [x] Исправлен mojibake-символ в строке поиска (заменён на логотип `s`).
- [x] Переключение темы и языка применяется сразу, сохраняется, системная тема отслеживает изменения ОС.
- [x] Логотип и иконки приложения: синяя плитка с белой буквой **s** (PNG, ICO, ICNS, SVG favicon, sidebar и иконка поиска).
- [x] Сохранённые запросы и история объединены во вкладке «Запросы» (`QueriesPage`).
- [x] Настройки индексации перенесены в раздел «Индексация»; исправлен интерфейс раздела (прокрутка, адаптивная раскладка, сохранение полей ввода).
- [x] Нормализация `Ё/Е` в live-поиске, regex/whole-word, подсветке (включая case-sensitive `е/Е` ↔ `ё/Ё`) и FTS-индексе: сырые колонки `name`/`content`, развёртка вариантов в FTS-запросе, миграция старых БД (включая схему с `*_norm`).
- [x] Исправлены фильтры размера (единые байты в состоянии/истории, КБ в полях ввода), подпись режима поиска, повторный запуск того же сохранённого запроса.
- [x] Оптимизации: `PreparedFilters` (фильтры один раз на запрос, метаданные ФС только при фильтрах размера/даты), транзакционные `upsert_file`/`remove_file`, WAL + `synchronous=NORMAL` + `mmap_size=256MB`, регистронезависимые исключения сканера/watcher, удаление неиспользуемых зависимостей и мёртвого кода.
- [x] Структура: `extract/{mod,text,pdf,office}.rs`, `src/components/`, `src/lib/{format,errors,statusMessage}.ts`, `scripts/`, `docs/`, `public/`, `release/`.
- [x] Rust unit/интеграционные тесты (20 шт.): `text.rs` (2), `scanner.rs` (2), `extract/mod.rs` (4), `db.rs` (1 — миграция старой схемы), `search.rs` (11 — FTS/live/instant, сниппеты, `ё/е`, миграция/сырые колонки); `cargo test` — PASS (20/20).
- [x] `scripts/check-i18n.mjs`: паритет ключей RU/EN 227/227 + mojibake-скан; PASS.
- [x] Frontend build `npm run build` — PASS; `cargo check` — PASS (без предупреждений).
- [x] Release-сборка Tauri (`thin LTO`, `codegen-units = 4`, `opt-level = "s"`, `strip`, `panic = "abort"`) — PASS (12m 11s на 2 ядрах), в exe включены актуальные ассеты `dist`.
- [x] Установщики пересобраны и собраны в `release/`:
  - `release/Advanced File Search_0.1.0_x64_en-US.msi` (3 600 384 байт, SHA-256 `bc5b0952b5b25dd2be8904472668af1ded42e3a394d6201513bc0d0466eade3f`);
  - `release/Advanced File Search_0.1.0_x64-setup.exe` (2 640 392 байт, SHA-256 `8e16526bcfebc47d2a74b9bfc25efa75bc46a9aa8810354cecdb5e74889bf692`);
  - `release/advanced-file-search-portable.exe` (7 707 648 байт, SHA-256 `6824a6651a968ac464222bb90f9f7136f5283fc3c97f06a42a4d99051951c4c8`);
  - `release/SHA256SUMS.txt`.
- [x] Проверка работоспособности release:
  - `scripts/smoke-test-release.ps1`: release-exe запущен и прожил 6+ сек — OK;
  - NSIS-установщик (новая сборка): тихая установка в `%LOCALAPPDATA%\Advanced File Search` (exit 0), запуск установленного exe — жив 6+ сек, тихое удаление (exit 0) — папка удалена;
  - MSI (новая сборка) проверен через Windows Installer API: ProductName `Advanced File Search`, ProductVersion `0.1.0`, Manufacturer `Advanced File Search`.
- [x] Документация обновлена: `README.md`, `CHANGELOG.md`, `AGENTS.md`, `PROJECT_CONTEXT.md`, `PROGRESS.md`, `docs/{USER_GUIDE,ARCHITECTURE,BUILD,TZ,RELEASE_NOTES_v0.1.0}.md`.
- [x] Очистка проекта: удалены служебные файлы, не относящиеся к работе приложения — `.git`, `.github/`, `.gitignore`, `.gitattributes`, `.editorconfig`; все `.md` файлы сохранены.
- [x] Подготовка к GitHub: добавлены `.gitignore` (`node_modules`, `dist`, `target`, `release`, логи/IDE), `.gitattributes`, `.github/workflows/ci.yml` (Windows: `npm ci`, `check:i18n`, `npm run build`, `cargo check/test --locked`) и `.github/workflows/release.yml` (тег `v*` или ручной запуск: проверка версии, сборка MSI/NSIS, `SHA256SUMS.txt`, артефакты run, публикация GitHub Release).
- [x] `package.json`: `build:installers` и `tauri` переведены на локальный CLI `@tauri-apps/cli` (`tauri build --bundles msi,nsis`), глобальный `cargo-tauri` не требуется; проверено `npm.cmd run tauri -- --version` (2.13.1).
- [x] Проверки команд CI локально: `npm run check:i18n` PASS, `npm run build` PASS, `cargo check --locked` PASS, `cargo test --locked` PASS (20/20).
- [x] Инструкция по публикации на GitHub добавлена в `docs/BUILD.md` и `README.md`; Git/GitHub CLI в окружении отсутствуют, поэтому `git init`/push не выполнялись.

## Remaining / requires environment
- [~] Проверка на чистой Windows 10/11 (или ВМ) — установщики собраны и проверены на текущей машине; чистая ВМ недоступна.
- [~] Ручной smoke-test OCR на реальных изображениях/PDF требует установленных Tesseract и Poppler/MuPDF (в окружении сборки отсутствуют).

## Known notes
- Dev-режим использует `http://127.0.0.1:1420`; release использует локальные ассеты (`frontendDist: ../dist`) и не требует интернета.
- PowerShell может блокировать `npm.ps1` — используйте `npm.cmd`.
- Для сборки установщиков кэш инструментов WiX/NSIS находится в `%LOCALAPPDATA%\tauri` (WixTools-3.14.1, NSIS-3.13, NSIS-plugins/nsis_tauri_utils-0.6.1).
- Тестовые БД/временные каталоги создаются под `target/it-tests`, т.к. сканер пропускает `AppData\Local\Temp` как системный шум.

## Last verified state
- `npm run check:i18n`: PASS (227 EN / 227 RU, mojibake не найден).
- `npm run build`: PASS.
- `cargo check --locked`: PASS (без предупреждений).
- `cargo test --locked`: PASS (20/20).
- `npm run tauri -- --version`: PASS (tauri-cli 2.13.1 из локального `@tauri-apps/cli`).
- `npm run build:installers`: PASS (12m 11s); MSI + NSIS пересобраны.
- `npm run collect:release`: PASS (после остановки зависшего старого portable-процесса, блокировавшего файл).
- `npm run smoke:release`: PASS (release exe жив 6 сек).
- NSIS install → launch → uninstall (новая сборка): PASS.
- MSI metadata (новая сборка): PASS.
- Очистка проекта: PASS (`.git`, `.github`, `.gitignore`, `.gitattributes`, `.editorconfig` удалены; `.md` файлы на месте).

## Next concrete step
1. Опционально: проверить установку на чистой Windows 10/11.
2. Опционально: проверить OCR с установленными Tesseract и Poppler/MuPDF.

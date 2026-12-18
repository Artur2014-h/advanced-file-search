# Advanced File Search (Windows 10/11)

Локальное desktop-приложение для быстрого поиска по именам файлов и содержимому (включая OCR) на Windows 10/11.

Стек: **Tauri 2 + Rust + React/TypeScript + SQLite/FTS5**. Все данные обрабатываются локально: файлы, извлечённый текст и результаты OCR не отправляются на внешние серверы.

## Установка

Готовые установщики лежат в папке `release/` (собираются локально) и прикрепляются к GitHub Release автоматически при пуше тега `v*` (см. [docs/BUILD.md](docs/BUILD.md#публикация-на-github)):

- `Advanced File Search_0.1.0_x64_en-US.msi` — MSI-установщик (WiX);
- `Advanced File Search_0.1.0_x64-setup.exe` — EXE-установщик (NSIS, установка для текущего пользователя, языки мастера: русский/английский);
- `advanced-file-search-portable.exe` — portable-версия без установки (опционально);
- `SHA256SUMS.txt` — контрольные суммы SHA-256.

Установите приложение одним из установщиков, запустите ярлык **Advanced File Search** и перейдите в раздел **Индексация**, чтобы добавить папки. Подробная инструкция — в [docs/USER_GUIDE.md](docs/USER_GUIDE.md).

## Возможности

- Поиск по имени файла и содержимому в двух режимах: **Мгновенный (индекс)** и **По файлам (без индекса)**.
- Индексация папок с прогрессом, паузой, возобновлением и остановкой; фоновая автоматическая индексация и наблюдатель за изменениями.
- Фильтры: расширения, размер, дата изменения, учёт регистра, целое слово, регулярные выражения, исключения папок и расширений.
- История поиска и сохранённые запросы в одной вкладке **«Запросы»**.
- Предпросмотр текста, открытие файла/папки, копирование пути, контекстное меню.
- Извлечение текста из популярных форматов: TXT/MD/LOG/CSV/JSON/XML/YAML/INI, исходный код, PDF, DOCX, XLS/XLSX/ODS, PPTX, ODT/ODP, RTF, DOC (best-effort).
- OCR изображений (PNG/JPG/TIFF/BMP/WEBP/GIF) через локальный **Tesseract**; OCR сканированных PDF через локальный рендер `pdftoppm`/`mutool` + Tesseract.
- Русский/English интерфейс (RU по умолчанию на русской Windows, переключение языка и темы применяется сразу и сохраняется).
- Корректный русский поиск: регистронезависимость, эквивалентность `Ё/Е` (в live-поиске, подсветке и FTS-индексе), UTF-8.
- Иконка и логотип приложения: синяя плитка с белой буквой **s**.
- Трей, автозапуск, настройки, диагностика, страница «О программе» со справкой.

## Важно о localhost

- **Dev-режим** (`npm.cmd run tauri -- dev`) использует локальный dev-сервер `http://127.0.0.1:1420` (требование Tauri для frontend-разработки).
- **Release-сборка** использует локальные ресурсы приложения (`frontendDist: ../dist`) и не требует localhost/интернета для работы.

## Требования для разработки

- Windows 10/11 x64
- Rust (stable) и Cargo
- Node.js 22+ и npm
- WebView2 Runtime (обычно уже установлен в Windows 10/11)
- Tesseract OCR (опционально, только для OCR; путь и языки задаются в настройках)
- Poppler `pdftoppm` или MuPDF `mutool` (опционально, для OCR сканированных PDF)

## Запуск (dev)

```powershell
cd C:\Users\arthu\Desktop\prg3
npm.cmd install
npm.cmd run tauri -- dev
```

Если PowerShell блокирует `npm.ps1`, используйте `npm.cmd` (как выше).

## Сборка, проверки и установщики

```powershell
# Frontend build
npm.cmd run build

# Проверка локализации и отсутствия mojibake
npm.cmd run check:i18n

# Backend check и тесты
npm.cmd run check:rust
npm.cmd run test:rust

# Сборка MSI + NSIS установщиков, сбор артефактов в release/ и smoke-проверка
npm.cmd run build:installers
npm.cmd run collect:release
npm.cmd run smoke:release
```

Артефакты Tauri: `target/release/bundle/msi/*.msi`, `target/release/bundle/nsis/*.exe`, `target/release/advanced-file-search.exe`.
После `collect:release` готовые файлы и `SHA256SUMS.txt` лежат в `release/`.

## Структура проекта

- `src/` — React/TypeScript UI
  - `src/pages/` — страницы: Поиск, Индексация, Запросы, Настройки, О программе
  - `src/components/` — общие компоненты (`NavItem`, `SettingsRow`, `Toggle`)
  - `src/i18n/` — локализация RU/EN
  - `src/lib/` — Tauri API, локализация ошибок/статусов, форматирование (`format.ts`)
  - `src/styles/` — стили в духе Windows 10 Fluent
- `src-tauri/` — Rust backend
  - `src/db.rs` — SQLite + FTS5 (`name`/`content`, развёртка `ё/е` в запросе, миграция старых БД, транзакции)
  - `src/scanner.rs` — обход файлов и регистронезависимые исключения
  - `src/extract/` — извлечение текста: `mod.rs`, `text.rs`, `pdf.rs`, `office.rs`
  - `src/ocr.rs` — Tesseract и OCR сканированных PDF
  - `src/indexer.rs`, `src/watcher.rs` — индексация и наблюдение за файлами (debounce)
  - `src/search.rs`, `src/text.rs` — поиск (`PreparedFilters`, FTS/live/instant) и нормализация `Ё/Е`
  - `src/settings.rs`, `src/models.rs`, `src/lib.rs`, `src/main.rs` — настройки, модели, команды Tauri, трей
  - `tests/fixtures/` — тестовые фикстуры
  - `icons/` — иконки приложения (буква **s** на синем фоне)
- `public/icon.svg` — favicon/логотип
- `.github/workflows/` — `ci.yml` (проверки) и `release.yml` (сборка и публикация GitHub Release по тегу `v*`)
- `.gitignore`, `.gitattributes` — правила Git для исходников и релизных артефактов
- `scripts/` — `check-i18n.mjs`, `collect-release.ps1`, `smoke-test-release.ps1`
- `docs/` — `USER_GUIDE.md`, `ARCHITECTURE.md`, `BUILD.md`, `TZ.md`, `RELEASE_NOTES_v0.1.0.md`
- `release/` — локальные артефакты установщиков и `SHA256SUMS.txt`
- `PROGRESS.md`, `PROJECT_CONTEXT.md`, `CHANGELOG.md`

## Локальная сборка релиза

Проект собирается и запускается полностью локально, без обязательного использования Git или внешних CI-сервисов (GitHub Actions опциональны для публикации релизов — см. [docs/BUILD.md](docs/BUILD.md#публикация-на-github)):

```powershell
npm.cmd run build:installers
npm.cmd run collect:release
npm.cmd run smoke:release
```

Готовые MSI/NSIS-установщики, portable-версия и `SHA256SUMS.txt` появляются в `release/`.

## Документация

- [Руководство пользователя](docs/USER_GUIDE.md)
- [Архитектура и оптимизации](docs/ARCHITECTURE.md)
- [Сборка, проверка и релиз](docs/BUILD.md)
- [Соответствие ТЗ](docs/TZ.md)
- [Release Notes 0.1.0](docs/RELEASE_NOTES_v0.1.0.md)
- [История изменений](CHANGELOG.md)

## Примечания

- OCR работает только при установленном Tesseract и корректном пути/языках в настройках (`Настройки → OCR / Интеграции`).
- Для OCR сканированных PDF установите Poppler (`pdftoppm` в PATH или переменная `PDFTOPPM_PATH`) либо MuPDF (`mutool`).
- Для быстрого поиска сначала постройте индекс в разделе «Индексация».
- Приложение не изменяет и не удаляет пользовательские файлы; доступ к содержимому только на чтение.

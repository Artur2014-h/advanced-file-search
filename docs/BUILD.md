# Сборка, проверка и релиз

## Требования
- Windows 10/11 x64
- Rust stable (`rustup default stable`)
- Node.js 22+ / npm
- WebView2 Runtime (обычно уже установлен)
- (опционально) Tesseract OCR — для OCR изображений и сканированных PDF
- (опционально) Poppler `pdftoppm` или MuPDF `mutool` — для рендера сканированных PDF

## Dev-запуск
```powershell
npm.cmd install
npm.cmd run tauri -- dev
```
Для сборки/запуска используется локальный Tauri CLI из `@tauri-apps/cli` (`node_modules/.bin/tauri`), глобальный `cargo-tauri` не требуется. Dev-сервер поднимается на `http://127.0.0.1:1420` (см. `vite.config.ts` и `src-tauri/tauri.conf.json`).

## Проверки перед сборкой
```powershell
npm.cmd run check:i18n
npm.cmd run build
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
```

Что покрывают проверки:
- `check:i18n` — паритет ключей RU/EN (227/227) и отсутствие mojibake в исходниках и документации;
- `collect:release` — копирует установщики в `release/` и считает SHA-256 через .NET (`SHA256.Create`), без зависимости от `Get-FileHash` (работает и в Windows PowerShell 5.1, и в pwsh 7);
- `npm run build` — TypeScript strict + Vite production-сборка;
- `cargo check` — компиляция Rust backend (без предупреждений);
- `cargo test` — 20 unit/интеграционных тестов: нормализация `Ё/Е` (2), исключения сканера (2), извлечение текста из фикстур и лимит символов (4), поиск FTS/live/instant, сниппеты, миграция старой схемы БД (1 + 11 = 12).

## Release-сборка установщиков

```powershell
# 1) Сборка MSI + NSIS (Tauri сам запускает frontend build)
npm.cmd run build:installers

# 2) Копирование установщиков и SHA256SUMS.txt в release/
npm.cmd run collect:release

# 3) Smoke-test release-исполняемого файла
npm.cmd run smoke:release
```

Также работает прямой вызов: `npm.cmd run tauri -- build --bundles msi,nsis`.

Результат:
- `target/release/bundle/msi/Advanced File Search_0.1.0_x64_en-US.msi` — MSI-установщик (WiX, ярлыки и установка в Program Files);
- `target/release/bundle/nsis/Advanced File Search_0.1.0_x64-setup.exe` — EXE-установщик (NSIS, установка для текущего пользователя без прав администратора, языки Russian/English);
- `target/release/advanced-file-search.exe` — само приложение (portable-запуск без установки).

Для удобства готовые файлы копируются в `release/` вместе с `SHA256SUMS.txt` скриптом `scripts/collect-release.ps1`.

Release-профиль (`thin LTO`, `codegen-units = 4`, `opt-level = "s"`, `strip`, `panic = "abort"`) задан в корневом `Cargo.toml` (workspace).

Зависимости backend: `tauri` (tray-icon), `tauri-plugin-dialog` (только для выбора папок), `rusqlite` (bundled SQLite/FTS5), `walkdir`, `regex`, `notify`, `chrono`, `anyhow`, `parking_lot`, `open`, `calamine`, `lopdf`, `quick-xml`, `chardetng`, `zip` (`=2.1.6`), `windows`. Удалены прямые `once_cell`, `docx-rs`, `num_cpus`, `tauri-plugin-shell`; соответствующие capability-разрешения и JS-пакеты (`@tauri-apps/plugin-dialog`, `@tauri-apps/plugin-shell`) убраны. `settings.json`/`index.db` создаются в каталоге app data (%APPDATA%\\com.advancedfilesearch.app).

## Локальный цикл проверки
1. `npm.cmd run check:i18n` — паритет ключей RU/EN (227/227), отсутствие mojibake.
2. `npm.cmd run build` — TypeScript strict + Vite production-сборка.
3. `cargo check --manifest-path src-tauri/Cargo.toml` — компиляция Rust backend.
4. `cargo test --manifest-path src-tauri/Cargo.toml` — 20 тестов (нормализация `Ё/Е`, FTS/live/instant-поиск, сниппеты, миграция старой БД, извлечение текста, исключения сканера).
5. `npm.cmd run build:installers` → `npm.cmd run collect:release` → `npm.cmd run smoke:release`.

## Иконки и метаданные
- Иконки в `src-tauri/icons` (синяя плитка с белой буквой `s`), `public/icon.svg` — favicon.
- Издатель, описания и copyright заданы в `src-tauri/tauri.conf.json`.
- Языки NSIS-установщика: Russian (по умолчанию на русской Windows) и English.

## Публикация на GitHub

В проекте подготовлены файлы для публикации исходников и автоматической сборки релизов:

- `.gitignore` — исключает `node_modules/`, `dist/`, `target/`, `release/` и служебные файлы;
- `.gitattributes` — единые переводы строк и бинарные типы;
- `.github/workflows/ci.yml` — проверки на `push`/`pull_request` в `main`: `npm ci`, `check:i18n`, `npm run build`, `cargo check --locked`, `cargo test --locked`;
- `.github/workflows/release.yml` — запускается при пуше тега `v*` или вручную (`workflow_dispatch`): проверяет соответствие тега версии из `src-tauri/tauri.conf.json`, собирает MSI/NSIS, формирует `release/SHA256SUMS.txt`, загружает артефакты в run и публикует GitHub Release (только для тега).

### Первая публикация репозитория

1. Установите Git для Windows и создайте на GitHub пустой репозиторий **без** README, `.gitignore` и лицензии.
2. В корне проекта выполните:

```powershell
git init -b main
git config user.name "Ваше Имя"
git config user.email "you@example.com"
git add .
git status
git commit -m "Initial commit: Advanced File Search 0.1.0"
git remote add origin https://github.com/<USER>/<REPO>.git
git push -u origin main
```

После пуша ветки `main` автоматически запустится workflow **CI**.

### Автоматический релиз

Тег должен совпадать с версией в `src-tauri/tauri.conf.json` (с префиксом `v`):

```powershell
git tag v0.1.0
git push origin v0.1.0
```

После этого workflow **Release** соберёт установщики и опубликует GitHub Release с файлами `.msi`, `-setup.exe`, portable `.exe` и `SHA256SUMS.txt`. Если запустить **Release** вручную через вкладку **Actions → Release → Run workflow** без тега, готовые файлы будут доступны как артефакты запуска, но GitHub Release создаваться не будет.

Если публикация релиза завершается с ошибкой доступа (`403`), включите в настройках репозитория **Settings → Actions → General → Workflow permissions → Read and write permissions**.

## Ручная проверка после сборки
1. Установить MSI и EXE-установщик на чистую Windows 10/11 (или ВМ).
2. Запустить приложение без Node/Rust/интернета.
3. Проверить: логотип `s`, отсутствие `вНъ` в строке поиска, переключение темы/языка, индексацию тестовой папки, поиск с `Ё/Е`, live-режим, «Запросы», трей, автозапуск.
4. Проверить удаление через «Параметры → Приложения» и отсутствие ошибок в журнале.

# Playlist Player PC — Native Rust

Нативный порт Playlist Player для Windows. Эта ветка изолирована от стабильной Electron-версии: **все изменения Rust-порта выполняются только в rust-pc-port**.

Цель переноса — сохранить функциональность, поведение, визуальный стиль, пользовательские данные и интеграции существующей PC-версии, заменив Electron/Chromium на нативное приложение на Rust. Интерфейс компилируется из Slint и работает через Winit + FemtoVG; HTML, CSS, JavaScript renderer и WebView в нативном приложении не используются.

> **Статус: code-level перенос основных подсистем выполнен; продолжается визуальная доводка и acceptance-проверка.** В Rust/Slint перенесены библиотека, импорт, очередь/история, VK/Yandex streaming и offline downloads, Yandex/Spotify account flows, EQ/DSP/FFT, системные интеграции и updater. Обязательный CI сейчас проверяет `cargo fmt`, все Rust/UI-тесты, Clippy, собирает debug UI для screenshot capture, сравнивает 86 состояний с Electron и проверяет performance budget. Release packaging job (Release EXE и Inno Setup installer) пока отключён, поэтому успешный CI не означает сборку нового установочного пакета. Последняя опубликованная `pc-rust-latest` может отставать от текущей ветки. Реальные Windows acceptance-проверки (аккаунты, SMTC, drag-and-drop, аудиопроизводительность, установка/обновление и SmartScreen) остаются отдельным этапом.

## Проверка обновлений

В настройках доступна ручная проверка rolling native release `pc-rust-latest`. Приложение показывает версию и release notes, выбирает Setup EXE для установленной версии или portable EXE для portable-запуска, загружает артефакт в фоне с прогрессом (лимит 500 MiB) и проверяет SHA-256 по метаданным GitHub Release. После загрузки требуется отдельное подтверждение. Setup запускается как обычный установщик; portable-файл заменяется helper-процессом после завершения текущего приложения. При ошибке загрузки или несовпадении хеша файл не применяется. Authenticode/SmartScreen и фактический сценарий обновления требуют проверки на Windows.

## Скачать

Актуальная предварительная сборка публикуется в отдельном релизе для нативной версии:

**[Playlist Player для Windows — нативная версия на Rust](https://github.com/pohib/playlist-player/releases/tag/pc-rust-latest)**

> Важно: release job сейчас отключён. Assets по этой ссылке могут относиться к более раннему коммиту и не подтверждают состояние текущего `rust-pc-port`.

В Assets будут доступны два самостоятельных EXE-файла:

| Файл | Назначение |
|---|---|
| **Playlist Player PC Rust Setup.exe** | Установщик для Windows. Устанавливает приложение в пользовательский каталог, создаёт ярлыки и добавляет запись деинсталляции |
| **Playlist Player PC Rust.exe** | Portable-версия. Запускается напрямую без установки |

Оба файла собираются из одного и того же Release-бинарника. ZIP-архив не используется как основной релизный формат. Сборка предназначена для Windows x64.

Не удаляйте стабильную версию Playlist Player PC и не переносите в неё данные из native-версии вручную. Текущая миграция данных односторонняя и не изменяет исходное хранилище Electron.

## Текущая реализация

- Нативное окно Windows на Rust + Slint; EXE и установщик используют оригинальную иконку Electron-версии.
- GUI-бинарник собран с Windows GUI subsystem: отдельное консольное окно при запуске не создаётся.
- Список плейлистов и экран содержимого выбранного плейлиста.
- Чтение существующей библиотеки из data/library.json.
- Безопасный импорт библиотеки и отдельных документов настроек, эквалайзера и истории.
- Сохранение неизвестных полей JSON при импорте, чтобы не терять данные будущих версий.
- Независимый каталог native-данных; исходный Electron userData остаётся нетронутым.
- CI: форматирование, Rust/UI-тесты, Clippy, debug-сборка для визуального захвата, Electron screenshot diff и performance gate; Release EXE/installer job временно отключён.

## Матрица переноса подсистем

Состояния отражают фактическую связность реализации, а не только наличие отдельных модулей или прототипов.

| Подсистема | Состояние | Что уже работает | Что осталось |
|---|---|---|---|
| Нативный UI (Rust + Slint) | Функциональность подключена; визуальный этап следующий | Рабочие экраны библиотеки, плейлиста, менеджера, настроек и импорта | Полная визуальная переработка, адаптивность, анимации и native/Electron screenshot diff |
| Модель библиотеки и CRUD | Реализовано в коде | CRUD плейлистов/треков, сортировка, избранное, синхронизация провайдеров, multi-select, bulk copy/move/delete, очередь → плейлист, безопасное копирование managed offline assets | Ручные файловые acceptance-тесты на Windows |
| Импорт библиотеки и настроек | Реализовано в коде | Retry-safe миграция library/prefs/EQ/history, offline playlist audio и artwork в отдельный native data directory; неизвестные поля сохраняются, legacy source не меняется | Ручная проверка миграции на копии реального userData |
| Локальные файлы | Реализовано в коде | Multi-file/folder import, recursive scan без symlink traversal, metadata/duration/artwork extraction, SHA-256 artwork cache, idempotent re-import | Ручная проверка поддерживаемых форматов и нестандартных файлов на Windows |
| Локальное воспроизведение | Реализовано в коде | Rodio, play/pause, очередь, переходы, repeat/shuffle, seek, volume, speed, sleep timer, play history и weekly stats | Ручные acceptance-тесты audio device switching, restore/resume и сложных queue states |
| Парсер ссылок VK / Яндекс | Реализовано | Ссылки на отдельные треки и публичные плейлисты; профильные ссылки VK намеренно не поддерживаются | Тесты реальных вариантов URL |
| VK: импорт метаданных | Реализовано в коде | Anonymous API/session, track/public playlist import, provider IDs/order, vk.cc safe resolution, metadata fallback and stream URL reload | Ручная проверка публичных ссылок и изменений API |
| Яндекс: импорт метаданных | Реализовано в коде | Публичные треки/плейлисты, разреженные ответы, пакетное получение метаданных с сохранением порядка, UUID-плейлисты и аккаунтные подборки | Ручная проверка API на реальном аккаунте и дополнительные mock tests |
| Яндекс: аккаунт | Реализовано в коде | Device Flow, Credential Manager, refresh token, импорт «Мне нравится», список аккаунтных плейлистов, multi-select и пакетный импорт, копирование кода и открытие verification URL | Ручная проверка на реальном аккаунте и дополнительные mock API/OAuth tests |
| VK / Яндекс: воспроизведение | Реализовано в коде | Direct/HLS streaming через growing disk spool, Symphonia + Rodio, PCM buffering, concurrent offline cache, seek с ожиданием producer, retry и cancellation | Ручная проверка реальных сетей/аккаунтов и оптимизация дальнего HLS seek через прямое переключение на целевой сегмент |
| VK / Яндекс: загрузки | Реализовано в коде | Одиночные и пакетные загрузки, прогресс, отмена, retry сетевых ошибок, отчёт ошибок, восстановление, HLS AES-128/MPEG-TS, localPath, очистка orphan assets | Ручная проверка реальных сетевых сбоев |
| Офлайн-библиотека | Реализовано в коде | Миграция Electron offline audio и covers, offline playback, retry, failed downloads, удаление offline-копий, orphan cleanup с защитой используемых ресурсов | Ручная проверка миграции на копии реального userData |
| Spotify | Реализовано в коде | OAuth 2.0 PKCE, refresh token, Credential Manager, пагинация, saved tracks, public links, multi-select/bulk import, thumbnails всех аккаунтных плейлистов с SHA-256 cache и валидацией HTTPS/MIME/signature/size | Дополнительные mock API/OAuth tests и ручная проверка крупных аккаунтов; streaming/download не поддерживаются и в Electron |
| DSP / EQ / FFT / визуализаторы | Реализовано в коде | 16-band realtime DSP, 8 типов фильтров, bypass/solo, A/B, пресеты, phase, Q handles, low/high cut, keyboard controls, copy/paste/reset, EQ JSON v1 import/export, FFT pre/post/compare и независимые dBFS ranges | Ручная сверка аудиокачества, peak/valley/headroom и CPU/latency на Windows; визуальный parity входит в следующий этап |
| Windows-интеграции и updater | Реализовано в коде | SMTC и fallback media keys, drag-and-drop файлов/папок, clipboard helpers, 20-секундная диагностика FPS/frame-time/EQ/FFT/memory, updater Setup/portable с release notes, progress, SHA-256 и подтверждением | Ручная проверка SMTC, drag-and-drop, Authenticode/SmartScreen и install/update/restart |

**Критерий функционального переноса:** UI → metadata/import → resolver → audio/download → library/offline playback связаны в native-коде и покрыты автоматическими регрессиями. Реальные Windows/account acceptance-тесты остаются обязательной проверкой перед заменой стабильной Electron-версии.

Функциональный перенос по аудиту исходников и обязательному CI закрыт; далее начинается отдельный визуальный этап. Rust сам по себе не гарантирует отсутствие задержек: CPU/latency, аудиоустройство, UI frame time и спектральный анализ будут отдельно измеряться на реальном Windows-билде.

## Хранение данных и миграция

Нативная версия использует отдельный каталог данных, определяемый через Windows Known Folders (ProjectDirs), с подкаталогом native. Каталог Electron не переиспользуется для записи.

При первом запуске импортируются доступные файлы:

- data/library.json — библиотека плейлистов и треков;
- data/prefs.json — пользовательские настройки;
- data/eq.json — состояние эквалайзера;
- data/history.json — история воспроизведения.

Для нестандартного расположения старых данных можно задать переменную окружения PLAYLIST_PLAYER_LEGACY_DATA, указывающую на корень Electron userData (каталог, внутри которого находится data/).

Правила миграции:

1. Нативные документы имеют приоритет над импортируемыми.
2. Каждый sidecar-файл импортируется независимо — отсутствие одного файла не блокирует остальные.
3. Исходные файлы Electron не перемещаются, не переименовываются и не удаляются.
4. Запись нативных JSON выполняется через временный файл с резервной копией.
5. Импорт сохраняет неизвестные JSON-поля; последующие версии смогут обработать их без потери данных.

При первой миграции копируются Electron offline playlist audio и пользовательские обложки в изолированные `native/downloads` и `native/covers`; пути в native JSON обновляются только для успешно скопированных ресурсов. Исходные Electron-файлы не перемещаются и не удаляются. Миграция retry-safe и может продолжиться после частичного сбоя.

## Сборка из исходного кода

### Требования

- Windows 10/11 x64;
- стабильный Rust toolchain;
- Visual Studio Build Tools с компонентом **Desktop development with C++** (MSVC);
- Rust target x86_64-pc-windows-msvc.

### Запуск и проверка

~~~powershell
git clone https://github.com/pohib/playlist-player.git
cd playlist-player
git switch rust-pc-port

rustup target add x86_64-pc-windows-msvc
rustup component add rustfmt clippy

cargo fmt --all -- --check
cargo test --all-targets
cargo clippy --all-targets -- -D warnings
cargo run
~~~

### Release EXE

~~~powershell
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --release --target x86_64-pc-windows-msvc
~~~

Portable-бинарник будет находиться в:

~~~text
target/x86_64-pc-windows-msvc/release/playlist-player-native.exe
~~~

Для создания установщика дополнительно требуется Inno Setup 6. CI устанавливает его автоматически и компилирует installer/windows. Локально после установки Inno Setup:

~~~powershell
iscc /DSourceDir="target/x86_64-pc-windows-msvc/release" installer/windows.iss
~~~

Пути и имя выходного файла при локальной компиляции могут отличаться от CI; актуальная конфигурация находится в .github/workflows/build-rust-windows.yml.

## CI и публикация

Рабочий процесс **Сборка нативного приложения Rust для Windows** запускается при отправке изменений в rust-pc-port и вручную через GitHub Actions. Публикация выполняется только после успешных проверок:

1. cargo fmt --all -- --check;
2. cargo test --all-targets;
3. cargo clippy --all-targets -- -D warnings;
4. Windows x64 Release build;
5. создания и проверки portable EXE и Inno Setup installer.

После этого workflow обновляет prerelease pc-rust-latest с названием **Playlist Player PC Rust - latest** и прикрепляет к нему оба EXE.

- [Последний workflow](https://github.com/pohib/playlist-player/actions/workflows/build-rust-windows.yml)
- [Все Releases](https://github.com/pohib/playlist-player/releases)
- [План и контрольные этапы миграции](RUST_MIGRATION.md)

## Структура Rust-порта

~~~text
assets/
  app-icon.png        Иконка приложения (исходный ресурс PC-проекта)
src/
  lib.rs              Экспорт модулей приложения
  main.rs             Запуск native UI и связывание моделей с интерфейсом
  storage.rs          Пути данных, импорт и безопасная запись JSON
ui/
  main.slint          Нативный интерфейс Slint
installer/
  windows.iss         Inno Setup installer
build.rs              Компиляция Slint UI
Cargo.toml            Зависимости и параметры Release-сборки
RUST_MIGRATION.md     План и статус переноса
.github/workflows/
  build-rust-windows.yml
~~~

## Стабильная PC-версия

Стабильная Electron-версия продолжает развиваться отдельно в ветке pc-port. Её документация и релизы не заменяются материалами этой ветки.

- [Стабильная PC-версия и её Releases](https://github.com/pohib/playlist-player/releases/tag/pc-port-latest)
- [Исходный код стабильной PC-версии](https://github.com/pohib/playlist-player/tree/pc-port)


## Состав этой ветки

Ветка содержит только исходники и инструменты нативного Windows Rust-приложения. Electron main/renderer, HTML/CSS/JavaScript интерфейс, Node.js manifests, старые JS-тесты и workflow Electron-сборки удалены из этой ветки. Они продолжают жить в отдельной стабильной ветке `pc-port` и не затрагиваются очисткой. iOS и Android исходники остаются в своих ветках.


### Native local media library

The Rust edition now imports audio files through a native multi-select dialog and scans selected folders recursively. Supported extensions match the PC edition (MP3, M4A, AAC, WAV, AIFF, FLAC, ALAC, OGG and OPUS). Embedded title/artist tags, duration and the first embedded artwork are read when available; filenames provide a fallback. Artwork is cached under the native application data directory. Source audio remains in its original location and is never moved or deleted by library operations. Folder imports preserve the source folder hierarchy as separate playlists, grouped by the directory containing each audio file. Re-importing an identical canonical path into the same playlist is ignored.

# Playlist Player PC — Native Rust

Нативный порт Playlist Player для Windows. Эта ветка изолирована от стабильной Electron-версии: **все изменения Rust-порта выполняются только в rust-pc-port**.

Цель переноса — сохранить функциональность, поведение, визуальный стиль, пользовательские данные и интеграции существующей PC-версии, заменив Electron/Chromium на нативное приложение на Rust. Интерфейс компилируется из Slint и работает через Winit + FemtoVG; HTML, CSS, JavaScript renderer и WebView в нативном приложении не используются.

> **Статус: функциональный preview, перенос не завершён.** Уже реализованы нативная библиотека и базовые операции с плейлистами/трековыми метаданными, импорт локальных файлов и папок, локальное воспроизведение с очередью, переходами, repeat/shuffle, seek и громкостью. Для VK и Яндекс Музыки перенесены разбор поддерживаемых ссылок, получение метаданных треков/публичных плейлистов и общий импорт в библиотеку; для Яндекса добавлены Device Flow, хранение токенов в Windows Credential Manager, обновление токена и импорт «Мне нравится». Для импортированных VK/Yandex-треков подключён сценарий загрузки перед воспроизведением: файл сохраняется в управляемый кэш, путь фиксируется в библиотеке и повторное воспроизведение работает офлайн. Для целого плейлиста доступны последовательная загрузка, прогресс и отмена с сохранением уже завершённых файлов. Это пока не потоковое воспроизведение с буферизацией и не полный функциональный паритет с Electron.

## Скачать

Актуальная предварительная сборка публикуется в отдельном релизе для нативной версии:

**[Playlist Player для Windows — нативная версия на Rust](https://github.com/pohib/playlist-player/releases/tag/pc-rust-latest)**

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
- Автоматическая Windows x64 сборка, проверки форматирования, тесты, Clippy, portable EXE и Inno Setup installer.

## Матрица переноса подсистем

Состояния отражают фактическую связность реализации, а не только наличие отдельных модулей или прототипов.

| Подсистема | Состояние | Что уже работает | Что осталось |
|---|---|---|---|
| Нативный UI (Rust + Slint) | Частично перенесено | Окно, библиотека, экран плейлиста, менеджер, настройки и нативный диалог импорта | Полный аудит экранов, визуальная полировка и parity-тесты |
| Модель библиотеки и CRUD | Базовый перенос | Создание/переименование/удаление/дублирование плейлистов, сортировка, избранное, перемещение и редактирование треков | Полный parity-аудит действий Electron и синхронизации |
| Импорт библиотеки и настроек | Базовый перенос | Безопасная миграция JSON с сохранением неизвестных полей и исходных данных | Перенос/проверка всех пользовательских sidecar-данных и офлайн-ресурсов |
| Локальные файлы | Базовый перенос | Импорт файлов и папок, метаданные, встроенные обложки, кэш обложек | Полный аудит форматов, ошибок и повторного импорта |
| Локальное воспроизведение | Частично перенесено | Rodio, play/pause, локальная очередь, ручные/автоматические переходы, repeat, shuffle, seek, volume, скорость, sleep timer и история | Полный parity-аудит поведения, устойчивость при смене устройства вывода и восстановление позиции |
| Парсер ссылок VK / Яндекс | Реализовано | Ссылки на отдельные треки и публичные плейлисты; профильные ссылки VK намеренно не поддерживаются | Тесты реальных вариантов URL |
| VK: импорт метаданных | Базовый перенос | Анонимная сессия/API, треки и публичные плейлисты, сохранение provider ID и порядка; резервный web reload для stream URL | Проверка на живых публичных ссылках и обработка изменений API |
| Яндекс: импорт метаданных | Базовый перенос | Публичные треки/плейлисты, разреженные ответы, пакетное получение метаданных с сохранением порядка, UUID-плейлисты | Импорт списка пользовательских плейлистов в UI и проверка API на реальном аккаунте |
| Яндекс: аккаунт | Частично перенесено | Device Flow, Credential Manager, refresh token, импорт «Мне нравится» | Управление списком пользовательских плейлистов и повторная авторизация |
| VK / Яндекс: воспроизведение | Частично перенесено | Resolver → фоновая загрузка выбранного трека → native AudioPlayer; повторный запуск использует localPath | Потоковое воспроизведение без ожидания полной загрузки, корректная смена трека во время загрузки |
| VK / Яндекс: загрузки | Частично перенесено | Загрузка одного трека и всего плейлиста, прогресс, отмена, пропуск существующих файлов, отчёт ошибок, HLS AES-128/MPEG-TS, сохранение localPath | Отдельный менеджер загрузок, retry, обложки и управление кэшем |
| Офлайн-библиотека | Частично перенесено | Скачанные provider-треки воспроизводятся через native AudioPlayer; batch download сохраняет завершённые файлы; при первом импорте копируются Electron offline-файлы и локальные обложки в изолированное native-хранилище | Менеджер кэша, retry, очистка с защитой используемых файлов и parity-аудит восстановления метаданных |
| Spotify | Базовый перенос | OAuth 2.0 PKCE, refresh token, Windows Credential Manager, список аккаунтных плейлистов, импорт «Мне нравится», импорт публичных треков и плейлистов по ссылке | Полный parity-аудит пагинации/ошибок API и обновления импортированного плейлиста; аудиопоток и загрузки не поддерживаются и в Electron-версии |
| DSP / EQ / FFT / визуализаторы | Частично перенесено | Реальная восьмиполосная DSP-цепочка в аудиопотоке, 8 типов фильтров, bypass/solo, A/B-снимки, пресеты, выходной gain, FFT-анализатор и pre/post level meters; вычисления вынесены из UI-потока | Полный аудит поведения Pro-Q-подобного редактора, интерактивного добавления/перемещения точек, точности измерений и производительности на Windows |
| Windows-интеграции и updater | Частично перенесено | Глобальные Play/Pause, Previous и Next media keys; Portable EXE и Inno Setup installer | System Media Transport Controls/media session, обновление и проверка установки |

**Критерий завершения провайдера:** UI → metadata/import → resolver → audio/download → library/offline playback должны быть связаны и покрыты регрессионными тестами на Windows. Наличие отдельных API-клиентов и download engine само по себе не означает end-to-end перенос.

Перенос выполняется по подсистемам с сохранением регрессионных тестов. Упрощённая реализация не считается завершённым переносом функции. Rust сам по себе не гарантирует отсутствие задержек: производительность будет проверяться на реальном Windows-билде, в том числе отдельно для аудиопотока, UI и спектрального анализа.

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

Текущая сборка ещё не использует все импортированные настройки и не мигрирует существующие офлайн-аудиофайлы и пользовательские обложки из Electron. Новые provider-загрузки хранятся отдельно в native downloads-кэше.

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

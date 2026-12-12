# Перенос нативной версии на Rust (Windows)

This branch is the isolated Windows-native rewrite. The existing pc-port
branch remains the stable Electron release and is not modified by this work.

## Условия переноса

- Windows desktop only. iOS and Android remain on their existing branches.
- No HTML, CSS, JavaScript renderer, Electron, Chromium, or WebView in the
  resulting Windows application.
- Preserve the existing product behavior, visual language, user settings,
  playlists, covers, offline files, and supported music integrations.
- Never overwrite or delete the existing Electron user-data directory.
- Keep the current Windows release usable until the native build has reached
  verified functional parity.
- Keep the native preview release separate from stable PC releases.

## Архитектура

- **Native UI:** Slint with its Winit window backend and FemtoVG renderer.
  UI is declared in Slint and compiled into the Rust executable; it is not a
  web page and does not embed a browser.
- **Application core:** Rust modules for library, playback orchestration,
  providers, downloads, persistence, and update handling.
- **Audio:** dedicated Rust audio pipeline; provider resolution, decoding,
  buffering, DSP/EQ, and visualization are separated from UI state.
- **Compatibility:** explicit, tested import of the existing Windows
  userData JSON library/preferences and preservation of offline assets.
- **Platform:** Windows media keys/session, file dialogs, drag-and-drop,
  installer, and updater are migrated behind platform interfaces.
- **Distribution:** Windows x64 portable EXE plus a per-user Inno Setup
  installer, published as separate EXE assets in pc-rust-latest.

## Текущий этап

1. [x] Create isolated rust-pc-port branch from current pc-port.
2. [x] Add a Rust application entry point and compiled native UI shell.
3. [x] Add isolated native data directory (no destructive migration).
4. [x] Import library and settings/EQ/history JSON independently while
   preserving unknown fields and never modifying legacy source files.
5. [x] Add CI checks and Windows x64 portable/installer packaging workflow.
6. [~] Перенести локальное воспроизведение: выбор трека, play/pause, переходы, автоматический переход, очередь плейлиста, seek, volume, repeat и shuffle имеют базовую реализацию; остаются дополнительные состояния очереди, скорость, таймер сна, история и системное управление.
7. [ ] Завершить аудит аудиодвижка и перенести оставшиеся состояния очереди и системные интеграции.
8. [~] Базовые CRUD-операции библиотеки и плейлистов, сортировка, избранное и импорт локальных файлов реализованы; остаются полный набор действий и синхронизация.
9. [~] Перенести provider metadata/import: VK public track/playlist links и Yandex public track/playlist/UUID links работают через общий importer; Yandex Device Flow, Credential Manager, token refresh, liked-tracks import, authenticated account-playlist discovery и импорт отдельных аккаунтных плейлистов подключены к native settings UI. Порядок плейлистов сохраняется по ответу API; остаются синхронизация изменений/удалений и проверка на реальных аккаунтных fixtures.
10. [~] Provider resolver подключён к download-before-play: выбранный VK/Yandex-трек скачивается в native cache, localPath сохраняется в исходной записи библиотеки, после чего файл воспроизводится через AudioPlayer и доступен офлайн. Для плейлиста подключены последовательная фоновая загрузка, progress events, отмена и фиксация каждого завершённого файла сразу после его загрузки; повторная загрузка пропускает существующие локальные копии. VK anonymous session (cookies/token) и Yandex authenticated HTTP client теперь переиспользуются в пределах пакетной загрузки. При выборе трека и перед пакетной загрузкой сверяется managed cache: уже финализированные файлы восстанавливаются даже если процесс завершился до записи `localPath`;  длинные пакеты обновляют Yandex access token в существующей HTTP-сессии без потери connection pool. HLS сегменты теперь демультиплексируются и записываются на диск по мере получения, без накопления полного аудио в RAM. Сетевые ответы playlist/key/segment читаются с жёсткими лимитами даже при chunked transfer без Content-Length; временные файлы уникальны для параллельных загрузок. TS demuxer сохраняет неполный 188-байтовый пакет между произвольными блоками чтения, восстанавливает синхронизацию после повреждённого префикса и ограничивает carry-over 187 байтами. Это потоковая обработка загрузки, но не потоковое воспроизведение: direct/HLS provider playback пока остаётся download-before-play. Не реализован перенос старого Electron offline cache.
11. [ ] Перенести DSP/EQ, FFT и визуализаторы с проверкой производительности.
12. [ ] Перенести остальные функции, настройки и интеграцию с Windows; затем выполнить полный функциональный аудит.

The current native shell is a migration foundation, not a feature-complete
replacement. Release assets are previews until parity and performance are
verified on Windows hardware.


## Границы репозитория

This branch is intentionally kept as a standalone native Rust Windows project. Electron main/renderer sources, Node.js manifests, legacy JavaScript tests, and the Electron packaging workflow are not part of this branch. The stable Electron implementation remains in `pc-port`; iOS and Android remain in their platform branches. Native migration work must not modify those branches.


## Этап библиотеки — базовая реализация в коде

- Native JSON-backed library model retains unknown legacy fields during edits and serialization.
- Playlist operations: create, rename, delete, duplicate, pin/unpin, stable ordering within pinned/unpinned groups.
- Track operations: edit metadata, delete, reorder, sort by title/artist/duration, reverse order.
- Favorites: lazy creation, provider-aware de-duplication (VK, Yandex, Spotify, metadata fallback), add/remove.
- Slint UI callbacks persist mutations atomically through the existing storage layer and refresh the visible model immediately.
- Regression tests cover CRUD, ordering, track mutation, unknown-field preservation and favorite de-duplication.

Local file/folder import and embedded cover management have a first native implementation. Online playlist synchronization, downloads and playback remain separate migration stages and must be implemented before claiming parity with Electron.


## Импорт локальной музыки

- Native multi-file and folder pickers; recursive folder scan without following symlinks.
- Metadata extraction from embedded tags with filename fallback; duration and first embedded artwork extraction.
- Artwork is copied into the native data directory; original audio files remain untouched.
- Folder structure is represented by playlists grouped by the directory containing each audio file.
- Re-importing an identical canonical file path into the same playlist is idempotent.
- Import failures are counted and logged while successfully parsed files are retained.


## Последовательность завершения порта

Приоритет изменён: сначала переносится и проверяется **вся функциональность Electron-версии**, а не визуальное оформление. На время этого этапа CI не запускает захват экранов, сравнение визуального паритета или проверки стилистических контрактов. Остаются форматирование, Rust-тесты, Clippy и Windows-сборка. Существующие Slint-экраны используются как рабочая оболочка; новые функции должны быть подключены к реальной логике, хранению и обработке ошибок, а не оставаться декоративными макетами.

Функциональный перенос закрывается по подсистемам: аудио и очередь; библиотека и плейлисты; провайдеры; загрузки и офлайн-хранилище; DSP/EQ и визуализаторы; настройки, системные интеграции, хоткеи и остальные действия. Для каждой функции нужны тесты логики и регрессии. Ограничения API внешних провайдеров фиксируются явно; локальный preview не объявляется заменой Electron до подтверждения функционального паритета.

После функционального аудита на все экраны и интерактивные состояния добавляются визуальные регрессионные тесты с одинаковыми данными, разрешением и состоянием Electron/Rust. Затем выполняется отдельный проход по стилизации и производительности готового приложения: улучшение визуальной системы, адаптивности, анимаций, перерисовок и потребления ресурсов. Визуальный capture сам по себе не считается доказательством паритета — сравниваются метрики и ключевые области, а пороги включаются только после калибровки базовых снимков.


## Матрица провайдеров (проверяемый статус)

| Возможность | VK | Яндекс Музыка |
|---|---|---|
| Импорт ссылки на трек | Реализован metadata importer | Реализован metadata importer |
| Импорт публичного плейлиста | Реализован metadata importer | Реализован metadata importer, включая UUID |
| Импорт пользовательского списка плейлистов | Не входит в выбранный сценарий | API discovery, список в настройках и импорт отдельных плейлистов подключены |
| Авторизация | Анонимная web/API-сессия | OAuth Device Flow + Windows Credential Manager |
| Обновление токена | Анонимный токен обновляется клиентом по сроку | Refresh token поддержан |
| Получение URL потока | API audio streams + web reload fallback | Authenticated download-info + signed MP3 URL |
| Воспроизведение потока в native audio engine | Direct/HLS streaming через Symphonia + Rodio; offline-кэш пишется параллельно | Direct/HLS streaming через Symphonia + Rodio; offline-кэш пишется параллельно |
| Загрузка | Одиночная и пакетная загрузка с прогрессом/отменой | Одиночная и пакетная загрузка с прогрессом/отменой |
| HLS | AES-128/MPEG-TS demux with growing-spool playback and concurrent offline caching | AES-128/MPEG-TS demux with growing-spool playback and concurrent offline caching |
| Прогресс/отмена в UI и запись в библиотеку | Промежуточный байтовый прогресс прямых потоков; single-track download сохраняет localPath | Подключено для плейлистов; single-track download сохраняет localPath |

VK profile/audio-wall import intentionally remains unsupported to match the product's link-only scope: individual tracks and public playlists only.

Provider playback currently downloads the selected item before starting the native audio player; it is not direct streaming. Playlist downloads run sequentially in a background worker, expose progress and cancellation, skip existing local files, persist each completed item immediately (rather than waiting for the whole batch), even if the remaining queue is cancelled, reuse provider sessions across tracks, refresh Yandex credentials before expiry without rebuilding the HTTP client, and reconcile finalized cache files after an interrupted process, including when a track is selected for playback; HLS TS segments are demuxed incrementally to a temporary file with bounded memory and size limits. Direct audio transfers now emit throttled byte-progress events (every 256 KiB) from the network worker while the file is still being written; known Content-Length is carried through the event channel so playlist progress bars show an intra-track fraction, and single-track downloads show live MB transferred. UI updates are delivered through the existing event channel without blocking the UI thread. HLS progress is emitted after each processed media segment using cumulative media-segment payload bytes received, and playback still waits for the finalized file.


### Native streaming playback foundation

The network-to-decoder bridge uses a growing seekable disk spool. Direct HTTP audio bytes and HLS-demuxed MPEG audio are appended while Symphonia consumes the available prefix; reads at the current end wait on a condition variable instead of reporting premature EOF. The reader supports backward seeks within the downloaded prefix for container probing, exposes final length only after completion, and wakes on cancellation. The spool is disk-backed, so response size does not increase application RAM usage.

The native audio layer decodes encoded input on a dedicated worker and passes PCM to Rodio through a bounded eight-chunk queue (256 KiB maximum queued PCM). The Rodio callback never waits for the decoder. Temporary starvation is reported to the player, which pauses the sink and resumes when data arrives so the playback clock does not run ahead during network stalls. Decoder failures are surfaced through the UI lifecycle monitor. Container signatures are used when providers/CDNs send generic MIME types; provider duration metadata fills missing container duration.

VK and Yandex direct streams and HLS playlists now begin playback before the complete track has downloaded. Direct transfers and HLS segment demux run concurrently with durable offline-cache writes; each path emits byte progress and supports cancellation. Cache replacement preserves the previous complete offline file if the new rename fails. If streaming setup or format probing fails, the established complete-download path remains available as a fallback.

Remaining audio work is explicit: provider-stream seeking is not yet implemented (the current seek path is fully supported for finalized local files), playback-speed control and Windows media-session/hotkey integration remain, and the EQ/FFT/visualizer panel is still a UI shell rather than an active DSP pipeline. These items must be completed and tested before declaring audio/player parity with Electron.

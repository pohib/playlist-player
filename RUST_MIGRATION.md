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
6. [x] Локальное воспроизведение, очередь, play/pause, переходы, seek, volume, repeat, shuffle, скорость и таймер сна реализованы; `history.json` сохраняет play count и listened time, UI показывает недавно прослушанное и недельную статистику. Остались ручные acceptance-проверки аудио и очереди на Windows.
7. [x] Windows System Media Transport Controls подключены через `souvlaki`: публикация Now Playing (название, исполнитель, альбом, локальная обложка, длительность и позиция), системные Play/Pause/Stop/Next/Previous, seek, SetPosition и SetVolume; при недоступности SMTC используется Win32 multimedia-key fallback. Требуется ручная runtime-проверка на целевых версиях Windows.
8. [x] CRUD библиотеки и плейлистов, сортировка, избранное, локальный импорт, мультивыбор, массовое копирование/перемещение/удаление и сохранение очереди в отдельный плейлист реализованы и покрыты регрессионными тестами. Managed offline audio копируется в каталог целевого плейлиста; внешние локальные файлы остаются на месте. Реальные файловые сценарии остаются для ручной проверки на Windows.
9. [~] Provider metadata/import: VK public track/playlist links (включая безопасное раскрытие vk.cc), Yandex public track/playlist/UUID links и Spotify track/playlist links обрабатываются общим importer. Yandex Device Flow, Credential Manager, token refresh, liked-tracks import, authenticated account-playlist discovery и импорт аккаунтных плейлистов подключены к native settings UI. Spotify OAuth Authorization Code + PKCE, проверка state, loopback callback, refresh, Windows Credential Manager, disconnect, импорт сохранённых треков и account playlists также подключены к UI. Список аккаунтных плейлистов получает нативные thumbnail-превью: все обложки аккаунтных плейлистов скачиваются в ограниченном по времени worker-запросе, принимаются только с HTTPS `i.scdn.co`, проходят проверку MIME/сигнатуры и лимит 8 MiB, сохраняются в SHA-256-кэш и отображаются Slint без сетевых запросов из UI. Остаются ручная проверка синхронизации изменений/удалений и реальные аккаунтные fixtures; визуальный паритет account sheet относится к следующему этапу. Для Yandex account-playlists реализованы множественный выбор, пакетный импорт в выбранном порядке, копирование Device Flow-кода и открытие verification URL; отмена активной Device Flow авторизации прерывает ожидание между OAuth polling запросами.
10. [~] Provider resolver и воспроизведение VK/Yandex подключены к native audio engine. Direct audio и HLS начинают воспроизводиться из growing disk spool до завершения загрузки; Symphonia декодирует PCM в фоне, Rodio получает bounded queue, а offline-копия сохраняется параллельно. Формат direct-потока определяется по сигнатуре при generic MIME; HLS поддерживает AES-128-CBC, MPEG-TS audio demux, transport discontinuity reset и byte-range media segments с проверкой HTTP 206, Content-Range и длины ответа. Запросы сегментов и AES-ключей повторяются при временных сетевых ошибках/таймаутах и HTTP 408/429/5xx: максимум четыре попытки с ограниченной экспоненциальной задержкой; начальный запрос direct-аудиопотока также повторяется при сетевых ошибках и HTTP 408/429/5xx, но постоянные 4xx сразу возвращаются пользователю; отмена проверяется между попытками и во время ожидания. Если тело сегмента обрывается после успешного HTTP-ответа, клиент повторно запрашивает весь сегмент (с сохранением byte-range); oversized-ответы и некорректные Content-Range не маскируются повторами. UI получает байтовый прогресс, отмена останавливает сетевой worker, starvation ставит sink на паузу до появления PCM, decoder errors показываются пользователю, длительность берётся из контейнера или provider metadata. Замена cache-файла сохраняет предыдущую offline-копию при ошибке rename. При невозможности подготовить поток сохраняется fallback на полную загрузку. Реализован seek внутри уже доступной области direct/HLS-потока через команды декодеру, прерывание блокирующего чтения growing spool и отбрасывание устаревших PCM-чанков. Если декодер запрашивает позицию за текущим краем буфера, GrowingReader ожидает, пока последовательный producer допишет нужные байты, вместо немедленного отказа; отмена и ошибка producer разблокируют ожидание. Для direct-потоков реализовано восстановление оборванного HTTP-ответа через Range с проверкой точного Content-Range, общей длины представления и identity encoding; для HLS реализованы EXTINF → сегмент/смещение, безопасный отказ для timeline gaps/overflow и сброс MPEG-TS состояния на discontinuity. Seek вперёд за пределы уже загруженного spool поддерживается ожиданием последовательной загрузки нужных данных; HLS producer пока не переключается напрямую на целевой сегмент по индексу временной шкалы, поэтому дальний seek может ждать скачивания предыдущих сегментов. Это ограничение производительности перехода, а не отказ seek-команды; playback speed переключается циклом 1.00× → 1.25× → 1.50× → 2.00× → 0.75×.
11. [~] Нативный DSP/EQ, FFT spectrum analyzer и level meters подключены к аудиотракту: фильтры работают на аудиопотоке, FFT и измерения уровня выполняются вне UI-потока. Rust DSP поддерживает 16 параметрических полос, типы фильтров, bypass, LP/HP наклоны 12/24/36/48 dB/oct, realtime drag, динамическое добавление/удаление, Low-cut/High-cut point presets, draggable Q-width handles, keyboard band adjustment, copy/paste/reset выбранной полосы и консервативную рекомендацию headroom. Общая АЧХ, фаза и изолированная кривая выбранной полосы используют ту же модель коэффициентов, что и realtime DSP. Активность полос, наклоны и параметры сохраняются в пользовательских пресетах и prefs.json; старые настройки загружаются с безопасными значениями по умолчанию. Сохранение, применение, перезапись по имени и удаление пользовательских пресетов перенесены; пресеты ограничены 32 записями. Спектр перед/после EQ можно показывать раздельно или в режиме сравнения; dBFS-диапазоны полного плеера, мини-плеера и списка настраиваются независимо и сохраняются. Экспорт/импорт EQ JSON в формате `playlist-player-eq` v1 добавлен с проверкой размеров массивов, диапазонов, типов фильтров, частотного порядка и наклонов; остаются сверка точности peak/valley и headroom на сложных комбинациях фильтров, runtime-проверка DSP, CPU/latency на Windows и A/B-паритет.
12. [~] Остальные системные и пользовательские функции: Windows SMTC уже интегрирован (см. этап 7); updater проверяет rolling native release по встроенному SHA коммита, выбирает Setup EXE или portable EXE по типу установки, показывает версию и release notes, загружает выбранный артефакт с прогрессом, ограничивает размер 500 MiB, сверяет SHA-256 и требует отдельного подтверждения после загрузки. Portable-обновление заменяет исполняемый файл через helper после завершения текущего процесса; Setup запускает установщик только после подтверждения. В Electron-версии эти сценарии выбирают asset по типу установки. Базовые глобальные горячие клавиши перенесены; EQ дополнен копированием/вставкой/сбросом полос и клавиатурным управлением частотой/gain. Explorer drag-and-drop файлов/папок подключён. Runtime-проверка на Windows, Authenticode/SmartScreen и фактическая установка/перезапуск остаются ручными acceptance-проверками.

The native implementation has reached code-level functional migration coverage for the audited Electron feature set, but this is not a Windows acceptance sign-off. Current push CI validates formatting, Rust/UI tests, Clippy, debug UI compilation, Electron screenshot capture and the performance budget. The Release EXE/Setup packaging job is intentionally disabled, so CI does not publish an updated installer. Real Windows acceptance (provider accounts, SMTC, drag-and-drop, audio performance, install/update/restart and Authenticode/SmartScreen) remains a separate manual verification step. Visual parity and visual optimization are actively in progress.


## Границы репозитория

This branch is intentionally kept as a standalone native Rust Windows project. Electron main/renderer sources, Node.js manifests, legacy JavaScript tests, and the Electron packaging workflow are not part of this branch. The stable Electron implementation remains in `pc-port`; iOS and Android remain in their platform branches. Native migration work must not modify those branches.


## Этап библиотеки — базовая реализация в коде

- Native JSON-backed library model retains unknown legacy fields during edits and serialization.
- Playlist operations: create, rename, delete, duplicate, pin/unpin, stable ordering within pinned/unpinned groups.
- Track operations: edit metadata, delete, reorder, sort by title/artist/duration, reverse order.
- Favorites: lazy creation, provider-aware de-duplication (VK, Yandex, Spotify, metadata fallback), add/remove.
- Slint UI callbacks persist mutations atomically through the existing storage layer and refresh the visible model immediately.
- Regression tests cover CRUD, ordering, track mutation, unknown-field preservation and favorite de-duplication.

Local file/folder import and embedded cover management have a native implementation. VK/Yandex online playback and offline downloads are also connected; playlist synchronization, account-data reconciliation and remaining provider-specific actions still require parity testing.


## Импорт локальной музыки

- Native multi-file and folder pickers; recursive folder scan without following symlinks.
- Metadata extraction from embedded tags with filename fallback; duration and first embedded artwork extraction.
- Artwork is copied into the native data directory using a SHA-256 content-addressed cache; repeated imports reuse identical images instead of accumulating UUID-named duplicates. Cache files are published atomically from temporary files; original audio files remain untouched.
- Folder structure is represented by playlists grouped by the directory containing each audio file.
- Re-importing an identical canonical file path into the same playlist is idempotent.
- Import failures are counted and logged while successfully parsed files are retained.


## Последовательность завершения порта

Функциональный перенос по результатам source-аудита и обязательного CI закрыт; следующий этап — визуальный паритет и улучшение native Slint UI. Реальные Windows acceptance-сценарии остаются отдельным ручным подтверждением. Основной Rust CI проверяет форматирование, Rust-тесты, Clippy и Windows-сборку. Визуальная проверка выделена в отдельный opt-in job `visual-parity` и не запускается автоматически; он собирает Electron reference и архивирует скриншоты. Захват нативного Rust UI и автоматическое сравнение Rust/Electron ещё предстоит реализовать. Существующие Slint-экраны используются как рабочая оболочка; новые функции должны быть подключены к реальной логике, хранению и обработке ошибок, а не оставаться декоративными макетами.

Функциональный перенос закрывается по подсистемам: аудио и очередь; библиотека и плейлисты; провайдеры; загрузки и офлайн-хранилище; DSP/EQ и визуализаторы; настройки, системные интеграции, хоткеи и остальные действия. Для каждой функции нужны тесты логики и регрессии. Ограничения API внешних провайдеров фиксируются явно; локальный preview не объявляется заменой Electron до подтверждения функционального паритета.

После функционального аудита на все экраны и интерактивные состояния добавляются визуальные регрессионные тесты с одинаковыми данными, разрешением и состоянием Electron/Rust. Затем выполняется отдельный проход по стилизации и производительности готового приложения: улучшение визуальной системы, адаптивности, анимаций, перерисовок и потребления ресурсов. Визуальный capture сам по себе не считается доказательством паритета — сравниваются метрики и ключевые области, а пороги включаются только после калибровки базовых снимков.

## Electron visual reference pipeline

The separate GitHub Actions workflow `.github/workflows/electron-reference-screenshots.yml` checks out the current `pc-port` source without merging Electron files into this native branch. It runs the Electron unit/contract suite, builds the Linux Electron package, then executes the renderer UI scenario with a deterministic mocked IPC bridge and generated audio fixtures. The screenshot matrix currently covers ten primary UI states in all five shipped accent themes (50 state/theme images), plus a manifest and an HTML gallery. Artifacts are retained for 90 days and record the exact Electron source commit and version.

These captures are renderer references at a fixed 1240×820 viewport; they do not include OS-native window chrome, and the mocked bridge does not validate live provider accounts or network playback. They are an inspection baseline, not a visual pass/fail comparison. When functional parity is reached, add matching Rust screenshots with the same fixture data and viewport, compare component geometry/colors/typography and then enable calibrated visual regression thresholds.


## Матрица провайдеров (проверяемый статус)

| Возможность | VK | Яндекс Музыка | Spotify |
|---|---|---|---|---|
| Импорт ссылки на трек | Реализован metadata importer | Реализован metadata importer | Реализован metadata importer |
| Импорт публичного плейлиста | Реализован metadata importer | Реализован metadata importer, включая UUID | Реализован metadata importer |
| Импорт пользовательского списка плейлистов | Не входит в выбранный сценарий | API discovery, список в настройках и импорт отдельных плейлистов подключены | API discovery и импорт отдельных плейлистов подключены |
| Авторизация | Анонимная web/API-сессия | OAuth Device Flow + Windows Credential Manager | OAuth Authorization Code + PKCE |
| Обновление токена | Анонимный токен обновляется клиентом по сроку | Refresh token поддержан | Refresh token поддержан |
| Получение URL потока | API audio streams + web reload fallback | Authenticated download-info + signed MP3 URL | Не поддерживается Electron и Rust; Spotify-метаданные не являются аудиоисточником |
| Воспроизведение потока в native audio engine | Direct/HLS streaming через Symphonia + Rodio; offline-кэш пишется параллельно | Direct/HLS streaming через Symphonia + Rodio; offline-кэш пишется параллельно | Не применимо: Electron также не воспроизводит Spotify-метаданные напрямую |
| Загрузка | Одиночная и пакетная загрузка с прогрессом/отменой | Одиночная и пакетная загрузка с прогрессом/отменой | Не поддерживается Electron и Rust |
| HLS | AES-128/MPEG-TS demux with growing-spool playback and concurrent offline caching | AES-128/MPEG-TS demux with growing-spool playback and concurrent offline caching | Не применимо |
| Прогресс/отмена в UI и запись в библиотеку | Промежуточный байтовый прогресс прямых потоков; single-track download сохраняет localPath | Подключено для плейлистов; single-track download сохраняет localPath | Импорт метаданных в библиотеку; загрузка аудио не поддерживается |

VK profile/audio-wall import intentionally remains unsupported to match the product's link-only scope: individual tracks and public playlists only.

Playback queue accepts both local files and uncached VK/Yandex provider tracks. Provider queue entries retain library identity and route through the same asynchronous selection pipeline as the library: the previous request is cancelled, streaming is attempted first, an offline copy is written concurrently, and the complete-download fallback remains available. Next/previous navigation uses this provider path as well.

Playlist downloads run sequentially in a background worker, expose progress and cancellation, skip existing local files, persist each completed item immediately (rather than waiting for the whole batch), even if the remaining queue is cancelled, reuse provider sessions across tracks, refresh Yandex credentials before expiry without rebuilding the HTTP client, and reconcile finalized cache files after an interrupted process, including when a track is selected for playback. Direct audio and HLS playback now consume the growing spool before the transfer completes while the same worker writes a durable offline copy. Direct audio transfers emit throttled byte-progress events (every 256 KiB); HLS reports cumulative media-segment payload bytes after each processed segment. All UI updates are delivered through event channels without blocking the UI thread.

The first-run compatibility import also copies existing Electron offline playlist files from `userData/Playlists/<playlistId>/<trackId>.<ext>` into the native `native/downloads/<playlistId>/` directory and rewrites only the corresponding track `localPath` values. It validates playlist/track path components, accepts only known audio extensions, ignores symlinks, never overwrites an existing native file, preserves valid external local-file paths, and leaves every Electron source file untouched. The import is retry-safe and runs even when the native library JSON already exists, so an interrupted migration can be resumed.


### Spotify — сверка Electron и Rust

Spotify в native-ветке не является отсутствующей подсистемой. Реализованы OAuth Authorization Code + PKCE, случайные verifier/state, проверка state на loopback callback `127.0.0.1:8888`, refresh access token, хранение токенов в Windows Credential Manager, отключение аккаунта, получение account playlists с пагинацией, импорт сохранённых треков, импорт плейлиста и импорт публичной ссылки на отдельный трек. Нативный `SpotifyClient::fetch_track` также существует.

Нативный экран поддерживает выбор нескольких аккаунтных плейлистов и пакетный импорт в одну целевую подборку; повторяющиеся Spotify track ID удаляются с сохранением первого порядка появления. Отдельный импорт одного плейлиста и импорт сохранённых треков остаются доступны. Обложки всех аккаунтных плейлистов скачиваются через общий HTTP-клиент и отображаются в нативном списке. Для полного покрытия внешних API остаются дополнительные mock HTTP/OAuth integration tests и ручная проверка на реальных аккаунтах; отсутствие этих тестов не блокирует переход к визуальному этапу, но остаётся задачей тестового hardening.

Важно: Spotify track metadata не даёт приложению поток воспроизведения. Electron `isPlayable`/`downloadable` исключают Spotify ID без локального файла; native-ветка сохраняет то же ограничение. Поэтому отсутствие прямого Spotify streaming в Rust не является регрессией относительно Electron.

### История прослушивания — фактический статус

Native `history.rs` записывает `playCount`, `listenedSeconds`, `lastPlayedAt` и метаданные трека в `nativePlaybackStats` внутри `history.json`, сохраняя неизвестные и legacy-поля. Сохранение подключено к playback timer и выполняется при старте нового прослушивания и периодическом flush. Rust UI уже показывает кликабельную ленту недавно прослушанных треков, недельное время прослушивания и количество запусков за 7 дней; видимость обоих блоков настраивается в preferences. Остаток — ручная сверка сценариев и формата legacy-истории на реальных данных Electron.

### Оставшиеся проверки и улучшения после функционального аудита

| Подсистема | Реализовано в коде | Осталось проверить или улучшить |
|---|---|---|
| Библиотека | CRUD плейлистов/треков, сортировка, избранное, локальный и групповой импорт, custom covers, синхронизация провайдеров, мультивыбор/«Выбрать всё», групповое копирование, перемещение и удаление; managed offline audio при дублировании/переносе/избранном/сохранении очереди копируется фоновым worker-ом без блокировки UI | Ручная регрессия синхронизации и проверка shared external local paths при переносе |
| Очередь | Очередь, shuffle/repeat, добавление следующим/в конец, выбор, удаление, перестановка, очистка будущих треков, сохранение очереди в новый плейлист с сохранением порядка и метаданных | Проверка сложных сценариев с повторными элементами и переключением shuffle |
| Загрузки | Одиночная и пакетная офлайн-загрузка VK/Yandex, прогресс, отмена, восстановление завершённых файлов, удаление офлайн-копий, список неудачных треков с причинами, повторная загрузка выбранной ошибки и повтор всех оставшихся нескачанных элементов | Ручная проверка реальных сетевых сбоев |
| EQ | 16-band DSP, восемь типов фильтров, bypass/solo, output gain, A/B, LP/HP slopes 12/24/36/48 dB/oct, Low-cut/High-cut presets, Q-width handles, keyboard adjustment, copy/paste/reset, пользовательские пресеты, фаза, диагностика взаимодействия, peak/valley analysis, headroom-рекомендация и совместимый JSON import/export `playlist-player-eq` v1 | Ручная сверка peak/valley/headroom и runtime-аудиопроверка на Windows |
| Спектроанализатор | FFT, pre/post EQ, режим сравнения, сглаживание, спад пиков, чувствительность, разрешение FFT, независимые dBFS range для playlist/mini/full, peak markers и level meters | Сверка точности диапазонов и визуального поведения с Electron |
| История | Персистентные play count и listened seconds; кликабельный блок «Недавно прослушанное»; недельные агрегаты времени и запусков с настройками показа | Полная ручная сверка сценариев и формата legacy-истории на реальных данных Electron |
| Yandex | Device Flow, Credential Manager, refresh token, liked tracks, account playlists, multi-select и пакетный импорт; копирование кода, открытие verification URL, отмена авторизации | Дополнительные mock OAuth/API tests и ручная проверка на реальном аккаунте |
| Spotify | OAuth, токены, трек/плейлист ссылки, saved tracks, account playlists, multi-select/bulk import, cached thumbnails for all account playlists | Mock API/OAuth integration tests; manual verification of thumbnail loading for large accounts |
| Системные функции | Windows SMTC, fallback multimedia-key listener, базовые горячие клавиши, EQ keyboard controls, clipboard auto-fill, Explorer drag-and-drop, 20-секундная диагностика с FPS/frame-time, EQ/FFT benchmarks и working-set memory; updater с выбором Setup/portable, release notes, progress и отдельным подтверждением | Ручная проверка SMTC, drag-and-drop, Authenticode/SmartScreen и install/update/restart на Windows |
| Потоковое воспроизведение | Direct/HLS streaming из growing spool, параллельный offline cache, seek в доступном буфере и progressive forward seek с ожиданием producer; direct Range recovery при обрыве | Оптимизация дальнего HLS seek: переключение producer непосредственно на целевой сегмент вместо ожидания последовательной загрузки |
| Визуальный паритет | Нативный Slint UI и Electron screenshot reference pipeline | Следующий этап: native screenshot capture matrix, автоматический diff, затем полная визуальная переработка |

Функциональные строки матрицы отражают реализацию в коде и автоматические регрессии. Ручная проверка на Windows и с реальными аккаунтами не заменяется CI и должна быть выполнена на целевой машине. Эти acceptance-проверки не блокируют начало визуального этапа.


### Electron user-data migration

The first native launch imports the legacy Electron library, preferences, EQ configuration, playback history, offline playlist audio and artwork into the isolated `native` data directory. Audio files are copied into `native/downloads`; playlist and track artwork (`customCover`, `coverPath`, `customCoverPath`) is copied into `native/covers`. JSON paths are updated only for successfully imported files. The original Electron files are never moved or deleted, existing native files win, external local audio/artwork paths are preserved, and path traversal or symlinked artwork sources are rejected. The migration is retry-safe after partial completion.

### Native streaming playback foundation

The network-to-decoder bridge uses a growing seekable disk spool. Direct HTTP audio bytes and HLS-demuxed MPEG audio are appended while Symphonia consumes the available prefix; reads at the current end wait on a condition variable instead of reporting premature EOF. The reader supports backward seeks within the downloaded prefix for container probing, exposes final length only after completion, and wakes on cancellation. The spool is disk-backed, so response size does not increase application RAM usage.

The native audio layer decodes encoded input on a dedicated worker and passes PCM to Rodio through a bounded eight-chunk queue (256 KiB maximum queued PCM). The Rodio callback never waits for the decoder. Temporary starvation is reported to the player, which pauses the sink and resumes when data arrives so the playback clock does not run ahead during network stalls. Decoder failures are surfaced through the UI lifecycle monitor. Container signatures are used when providers/CDNs send generic MIME types; provider duration metadata fills missing container duration.

VK and Yandex direct streams and HLS playlists now begin playback before the complete track has downloaded. Direct transfers and HLS segment demux run concurrently with durable offline-cache writes; each path emits byte progress and supports cancellation. Cache replacement preserves the previous complete offline file if the new rename fails. Direct responses with a declared Content-Length are rejected unless the producer receives exactly that many bytes; a truncated transfer is never finalized as a valid offline track. When a body read fails or ends early, the direct-stream reader attempts bounded HTTP Range recovery from the exact byte offset and accepts only a matching 206 Content-Range response, validates the exact start/end/total and returned Content-Length, and pins the transfer to identity encoding so offsets cannot drift; recovery retries transient network failures and HTTP 408/429/5xx responses, with a strict attempt budget across the whole transfer; provider headers cannot override the Range offset or identity encoding, preventing duplicated or skipped bytes. Servers that ignore or misreport Range fail safely. If streaming setup or format probing fails, the established complete-download path remains available as a fallback.

Audio implementation status: direct/HLS streams support decoder-controlled seek within the downloaded spool and progressive forward seek beyond it by waiting for the sequential producer. The UI thread is not blocked; cancellation and producer errors wake the reader. Direct HTTP Range recovery protects interrupted transfers, while direct random-access repositioning and jumping the HLS producer straight to a target segment remain performance optimizations rather than current seek requirements. Windows media integration now publishes native System Media Transport Controls metadata (track title, artist, album, local artwork, playback state and current position) and routes OS Play/Pause/Previous/Next/seek/volume requests through the existing Slint playback callbacks. The session is initialized from the actual Slint HWND after the native window exists. If SMTC initialization fails, the existing Win32 global multimedia-key listener remains as a fallback. Runtime verification on Windows is still required; this is not yet a full parity sign-off. Legacy Electron offline audio and artwork migration is implemented and retry-safe. Playback-speed cycling and the native EQ/FFT/level-meter DSP pipeline are implemented; their complete behavior still needs parity testing before declaring audio/player parity with Electron.


### Interruptible streaming seek foundation

The streaming decoder now accepts seek commands on its worker thread instead of attempting to seek the Rodio output callback. Commands interrupt a `GrowingReader` blocked at the current download edge, invoke Symphonia's accurate time seek, reset decoder/EQ state, and advance a PCM generation so queued samples from the old position are discarded. The network producer continues writing the same spool and offline cache. The growing spool now waits for forward seeks beyond its downloaded prefix on the decoder worker while the producer continues appending, and wakes on completion or cancellation. The Rodio seek callback only enqueues the request and returns immediately, so a network wait cannot freeze the Slint UI; stale PCM is silenced until the worker publishes the new generation, and asynchronous seek failures are reported through the UI lifecycle timer. End-relative seeks wait for the producer's final EOF so `SeekFrom::End` is measured against the completed stream length rather than a transient downloaded prefix; cancellation interrupts both forms of wait. This provides progressive forward seeking without blocking the UI: the producer continues sequentially until the requested data is available. The tested HLS timeline seek plan and demux reset are available for a future optimization that can restart the producer at the target segment instead of downloading preceding segments.


## Визуальный CI и текущее состояние релизной сборки

- При каждом push в `rust-pc-port` запускаются `rust-validation`, сборка Electron reference screenshots и `rust-visual`.
- `rust-validation` выполняет `cargo fmt --check`, `cargo test --all-targets` с используемыми Slint features и Clippy с `-D warnings`.
- `rust-visual` выполняет focused visual checks, сверку style tokens, debug-сборку Slint UI, захват матрицы Electron/Rust и сравнение performance budget.
- Pixel diff остаётся report-only: все состояния сохраняются в артефактах для ручного просмотра; сам факт отличия от Electron не блокирует CI.
- Performance budget остаётся блокирующим: FPS/event-loop cadence, frame intervals, long frames, working set и EQ/FFT benchmarks.
- Дополнительный job `visual-parity` доступен для ручного запуска workflow_dispatch с `run_visual_parity=true`.
- `release-build-and-publish-disabled` имеет `if: false`: текущий push CI не собирает Release EXE/Setup и не обновляет `pc-rust-latest`. Наличие старых assets в release не подтверждает актуальность сборки относительно HEAD.
- Текущий performance capture измеряет интервалы Slint event-loop timer, а не аппаратные GPU presentation timestamps. Эти значения полезны для регрессий в одинаковом runner-контексте, но не являются доказательством реального FPS монитора.
- Windows runtime acceptance (реальные аудиоустройства, аккаунты, SMTC, Explorer drag-and-drop, install/update/restart и SmartScreen) остаётся отдельной ручной проверкой.

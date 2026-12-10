# Native Rust migration (Windows)

This branch is the isolated Windows-native rewrite. The existing pc-port
branch remains the stable Electron release and is not modified by this work.

## Migration contract

- Windows desktop only. iOS and Android remain on their existing branches.
- No HTML, CSS, JavaScript renderer, Electron, Chromium, or WebView in the
  resulting Windows application.
- Preserve the existing product behavior, visual language, user settings,
  playlists, covers, offline files, and supported music integrations.
- Never overwrite or delete the existing Electron user-data directory.
- Keep the current Windows release usable until the native build has reached
  verified functional parity.
- Keep the native preview release separate from stable PC releases.

## Architecture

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

## Current milestone

1. [x] Create isolated rust-pc-port branch from current pc-port.
2. [x] Add a Rust application entry point and compiled native UI shell.
3. [x] Add isolated native data directory (no destructive migration).
4. [x] Import library and settings/EQ/history JSON independently while
   preserving unknown fields and never modifying legacy source files.
5. [x] Add CI checks and Windows x64 portable/installer packaging workflow.
6. [ ] Reproduce the complete existing UI and all interactive states.
7. [ ] Port playlist/track editing, ordering, favorites, and persistence.
8. [ ] Port VK, Yandex Music, and Spotify provider workflows.
9. [ ] Port local playback, downloads, offline cache, and media metadata.
10. [ ] Port EQ/DSP and spectrum visualizers with performance benchmarks.
11. [ ] Port Windows integration and updater.
12. [ ] Reach feature parity, run regression tests, then promote from preview.

The current native shell is a migration foundation, not a feature-complete
replacement. Release assets are previews until parity and performance are
verified on Windows hardware.


## Repository scope

This branch is intentionally kept as a standalone native Rust Windows project. Electron main/renderer sources, Node.js manifests, legacy JavaScript tests, and the Electron packaging workflow are not part of this branch. The stable Electron implementation remains in `pc-port`; iOS and Android remain in their platform branches. Native migration work must not modify those branches.


## Library stage — implemented in code, CI verification pending

- Native JSON-backed library model retains unknown legacy fields during edits and serialization.
- Playlist operations: create, rename, delete, duplicate, pin/unpin, stable ordering within pinned/unpinned groups.
- Track operations: edit metadata, delete, reorder, sort by title/artist/duration, reverse order.
- Favorites: lazy creation, provider-aware de-duplication (VK, Yandex, Spotify, metadata fallback), add/remove.
- Slint UI callbacks persist mutations atomically through the existing storage layer and refresh the visible model immediately.
- Regression tests cover CRUD, ordering, track mutation, unknown-field preservation and favorite de-duplication.

Local file/folder import and embedded cover management have a first native implementation. Online playlist synchronization, downloads and playback remain separate migration stages and must be implemented before claiming parity with Electron.


## Local media import stage

- Native multi-file and folder pickers; recursive folder scan without following symlinks.
- Metadata extraction from embedded tags with filename fallback; duration and first embedded artwork extraction.
- Artwork is copied into the native data directory; original audio files remain untouched.
- Folder structure is represented by playlists grouped by the directory containing each audio file.
- Re-importing an identical canonical file path into the same playlist is idempotent.
- Import failures are counted and logged while successfully parsed files are retained.

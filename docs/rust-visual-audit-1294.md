# Rust PC full visual audit — CI run 1294

Reference: Electron `pc-port`; native target: `rust-pc-port`; viewport: 1240×820.
All 86 reference captures were present and all 86 native counterparts were captured. The audit covers all accent colors, appearance variants, playlist edit, offline states, queue, and both player surfaces.

## Confirmed discrepancies before the current batch

1. **Shared buttons were not optically centered.** The icon was pinned to a fixed left inset while the label occupied and centered across the full button width. That made icon+label compositions drift despite the label itself being centered. This affected empty-library actions, playlist actions, settings, EQ, modal actions, and the full player.
2. **Full-player controls needed refinement, not a geometry rewrite.** The original 558px artwork and two-column layout were already close to Electron's reference. The actual mismatches were the oversized 31px title, incorrect previous/next symbols, and underdeveloped control-card hierarchy. The two-column geometry is retained; typography, transport semantics, card depth, and utility-button centering are improved.
3. **Transport icon semantics were wrong.** The next-track action used an upward arrow; the previous action used a generic back arrow.
4. **The context menu needed explicit contrast treatment.** Electron keeps a dark floating glass surface even in light appearance; Rust had begun inheriting the light page's dark text color for that surface. The correct target is dark glass with consistently white labels.
5. **Offline completion was visually underweighted.** The completion status used a flat raised surface despite being the primary state of the card.
6. **EQ analysis controls were vertically clipped.** Their parent allocated 28px rows while shared buttons were 44px tall.

## Screenshot evidence from run 1294

Default-accent mean RGB deltas (not geometry error):
- Playlist: 16.61; track list 15.94; mini-player region 19.13.
- Mini-player state: 17.20; mini-player region 22.39.
- Full player: 11.10.
- EQ: 18.00; EQ region 20.58.
- Settings: 17.26; settings panel region 28.00.
- Playlist edit: 30.01.
- Offline panel: 35.16.
- Track context menu: 24.27.
- Queue: 15.74.

Large edit/offline/menu deltas include differences in fixture state and surfaces; they are retained as review priorities rather than treated as pure geometry measurements.

## Implemented in this visual batch

- Shared button content now lays out as a centered icon+label group.
- Full player retains Electron's two-column artwork/controls geometry, but refines title typography, transport semantics, card depth, and centered compact utility controls. Expanded spectrum still reduces the artwork budget.
- Previous/next controls use semantic transport glyphs.
- Track context menu retains dark glass and high-contrast white labels across appearances.
- Offline completion uses a theme-aware accent surface and pill geometry.
- EQ scale/analysis rows have enough height for their interactive controls.

## Validation

New source contracts assert shared-control centering, light/dark context menu, full-player composition, semantic transport, offline-complete treatment, and EQ row geometry. A fresh capture from the next CI run is required before claiming post-change pixel metrics improved.


## Additional mini-player geometry finding

The mini-player transport was still laid out in a single left-to-right flow after metadata. The metadata width, spectrum width, utility buttons, and volume slider therefore shifted the previous/play/next cluster away from the actual window center. The row now uses three equal-stretch lanes: left artwork/metadata, a fixed-width 160px transport lane, and right-side spectrum/tools/volume. The volume slider collapses to its icon on narrower windows so the centered lane remains stable. The capture test now asserts this three-lane geometry.


## Additional parity findings and corrections

- The offline completion state had no native toast surface at all, while Electron displays a timed completion notification. Added a reusable dark-glass toast with success/warning/error states, five-second auto-dismiss, manual close, and real triggers for playlist-download completion/failure and offline-cache cleanup. The screenshot fixture now raises the matching completion/error state so the capture does not silently omit this UI.
- Queue row removal now uses a close affordance rather than a trash-can icon, matching the non-destructive queue semantics.
- Rechecked the track context menu against the Electron reference: it is intentionally a dark floating glass surface even in the light appearance. The native version retains that visual language but uses consistently white high-contrast labels instead of inheriting the light page's dark text color (which would be unreadable on the dark surface).


- Queue rows previously showed the same generic music-note tile for every item, while Electron uses each track's actual artwork. Extended the native queue row model with a cached cover image and now render the real track cover with the music-note fallback only when no artwork exists.


- The library screenshots exposed an empty 27px badge on every ordinary playlist cover: the badge rectangle was always drawn even when neither the favorite nor pinned icon was present. It is now conditional on `is_favorites || is_pinned`, removing the unexplained dark dot while preserving favorite/pin badges.


- The first fresh full-player capture showed the vertical redesign diverged too far from the reference (regional MAE rose to 32.3). Reverted to the reference two-column geometry and kept the useful refinements: smaller readable title, centered controls, proper previous/next symbols, deeper glass surfaces, and compact utility buttons. This restores the original artwork scale and overall visual balance.


- The EQ screenshot revealed a discoverability/geometry mismatch: Rust placed the primary “Добавить точку” and “Удалить выбранную” actions below the graph, while Electron exposes them beside the enable toggle. Moved both primary actions next to the toggle and kept reset beside them; JSON import/export moved into a dedicated advanced row below the preset actions. Low-cut/high-cut, copy/paste, and selected-band reset remain in the band tools row. This preserves all callbacks while bringing the main EQ workflow above the fold.


## CI 1308 full-screen audit and geometry package

The complete paired artifact set contains 12 comparable states plus the Rust-only playlist manager. All comparable captures use 1240×820. Default-state MAE / pixels with Δ>24: empty 13.44 / 8.75%; playlist 16.62 / 8.15%; mini-player 17.42 / 9.59%; full player 11.33 / 6.90%; equalizer 18.00 / 11.02%; library 9.70 / 4.09%; add menu 11.12 / 5.10%; settings 17.20 / 12.42%; playlist edit 27.59 / 31.96%; offline panel 32.73 / 34.90%; track context menu 32.22 / 28.47%; queue classic 15.78 / 9.72%. Settings variants and queue graphite/light variants were also captured separately. Rust-only playlist manager has no Electron counterpart and is excluded from parity scoring.

The paired images show that Rust's offline card was full-content-width and taller than Electron's centered 640px panel. Rust playlist rows were taller than Electron's 68px intrinsic rhythm, reducing visible list area. Queue rows were also oversized (60px versus Electron's compact 40px artwork and 9px vertical padding).

Applied as one coordinated geometry pass:
- centered the offline card at 640px max width; reduced default height from 192px to 160px, vertical padding from 22px to 16px, inner gaps, action height, and surrounding spacers while preserving retry/cancel/delete and failure details;
- reduced playlist row height to 68px, cover to 46px, and row padding to 9px/14px; kept all row actions, selection, and spectrum bindings intact;
- reduced queue sheet width to 660px and row height to 54px with 38px covers and smaller title metadata.

These changes target layout density and visible content, not feature removal. Full-player and library geometry were left untouched because their parity scores were among the strongest.

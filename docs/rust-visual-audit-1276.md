# Rust PC visual geometry audit — CI run 1276

Reference: Electron `pc-port`, captured at 1240×820. Native target: `rust-pc-port`.
All 86 expected Electron screenshot files were captured and matched; no missing states. The capture set covers the empty library, playlist, mini-player, full player, EQ, library home, add menu, settings (classic/graphite/light and five accents), playlist edit, offline panel, track context menu, plus native queue variants. Native-only playlist manager has no Electron counterpart.

## Geometry findings (measured from paired screenshots)

- Playlist hero: cover origin and size are effectively aligned (Rust about x=39/y=110/270×270; Electron about x=37/y=109/273×271). Hero title/action baseline is within a few pixels.
- Offline card: both implementations occupy approximately x=38..1202 and y=433..625. The card's outer geometry is already aligned; the remaining difference is treatment of the completion/download action and icon contrast, not card placement.
- Playlist-edit selection toolbar: both are approximately x=432/y=613 and 376×57. No outer-size correction needed.
- Mini-player: outer panel is approximately x=24/y=686 and 119–120px high in both. Internal transport layout differs: Rust's next-track affordance is rendered as an up-arrow glyph and the visual balance/spacing is weaker than Electron.
- Settings dialog: outer dialog is centered and 680px wide in both. Rust's first settings card begins about 6px too high and its inner horizontal inset is about 3px too small on each side. Corrected the inner layout to 21px padding / 16px section gap.
- Offline action row: completion status surface was 40px tall inside a 48px row; normalized it to 48px to match the adjacent action control and improve vertical centering.
- Track context menu: the panel is present and all 11 actions fit; its visual weight and icon/label treatment still need a separate polish pass.
- EQ/full-player/library/add-menu: no large outer-frame displacement was apparent in the paired review; remaining pixel deltas are largely palette, icon, typography, and dynamic playback-state differences.

## Visual comparison metrics (mean across accent captures)

| State | MAE RGB | Changed pixels >24 |
|---|---:|---:|
| Empty library | 12.56 | 8.41% |
| Playlist | 15.14 | 7.66% |
| Mini-player | 15.69 | 8.53% |
| Full player | 11.00 | 6.58% |
| Equalizer | 15.85 | 8.99% |
| Library home | 8.95 | 3.56% |
| Add menu | 9.84 | 4.45% |
| Settings (20 appearance/accent captures) | 18.92 | 12.30% |
| Playlist edit | 27.88 | 35.16% |
| Offline panel | 33.30 | 38.46% |
| Track context menu | 21.18 | 22.70% |

These are image-level deltas, not geometry error percentages. The captures are not fully state-identical: playback position/current track and toast notifications differ in some captures. Therefore pixel MAE is used to prioritize visual inspection, not as proof of geometric displacement.

## Priority queue for the next visual pass

1. Improve light-theme icon contrast (several static SVG strokes are too pale against Soft Light surfaces).
2. Refine settings hierarchy and controls; align row treatment, label scale, and accent selection with the reference while improving clarity.
3. Improve mini-player transport icon semantics, spacing, and active states.
4. Refine offline panel completion/download surface and context-menu item rhythm.
5. Re-capture all 86 states after the batch and compare geometry separately from color/content drift.

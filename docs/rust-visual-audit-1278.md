# Rust PC full visual audit — CI run 1278

Reference: Electron `pc-port`; native target: `rust-pc-port`; viewport: 1240×820.

## Coverage

Reviewed all 86 paired Electron/Rust captures in the 1278 artifact across the five accent palettes, dark/classic/graphite/light appearance variants, empty library, playlist, mini-player, full player, EQ, library home, add menu, settings, playlist edit, offline states, context-menu capture and queue. The native-only playlist manager has no Electron counterpart.

## Systemic findings

1. **Typography was undersized across the product.** Electron's shared buttons use 14px text (15px primary), compact buttons 13px, and the general UI stack prefers SF Pro Rounded / Segoe UI Variable Display. Rust primary controls used 12px, compact controls 10px, and a non-Display Segoe UI Variable face. Settings, queue, playlist rows, empty-state actions and offline labels inherited the same undersized scale. This made the interface look weaker even where outer geometry matched.
2. **Button surfaces lacked the reference's visual finish.** Primary actions were a flat accent fill; quiet actions were nearly transparent flat fills. Electron uses pill-shaped controls, layered translucent fills, a gradient primary action, and a clear visual hierarchy. The old Rust component did center its layout container, but its typography/icon proportions and low-contrast surface made the action look visually off-center and underweighted.
3. **Icon actions were too square and visually light.** Rust used 14px corner radii and 18px artwork; Electron's 36px icon actions use 12px radii and tighter, better balanced glyph treatment.
4. **Context-menu action text was too small.** Its 13px row labels and 32px rows looked compressed; the menu needs a wider/ taller action sheet to preserve the full set of actions at a readable scale.
5. **Inputs were slightly short and inherited 12px text.** Search/input controls should use a 40px baseline and 14px text.
6. **Settings, queue, offline and playlist-edit surfaces have repeated low-density text and weak control hierarchy.** These are not isolated spacing defects; the shared component typography and button treatment affect every one of those screens and all accent variants.
7. **One capture pair is semantically suspect:** the Electron `11-track-context-menu` image shows a playlist-level action sheet, while Rust shows the track action sheet. It must not be used as a pixel-parity assertion until the capture fixture opens the same context-menu type in both applications.

## Full-package changes prepared from this audit

- Raise the global Slint text scale by 1px, preserving the existing relative hierarchy.
- Move shared UI text to Segoe UI Variable Display.
- Rebuild `GlassButton` around 42px/34px pill hit targets, 14px/12px text, centered icon-label layout, gradient primary surface, layered quiet surface and theme-aware secondary accent.
- Refine `IconButton` to a 36px/12px optical target with 20px icon artwork and layered theme-aware surfaces.
- Increase menu action rows to 34px with 14px labels and enlarge the action sheet to 272×456 so all eleven actions retain their spacing.
- Normalize line edits to 40px height and 14px default text.
- Add source-level regression contracts for these shared control rules.

## Validation notes

The 1278 captures are the pre-change baseline. Pixel MAE is not treated as geometry error because some paired states contain different playback tracks, notifications, or menu semantics. A fresh capture after this batch is required before claiming visual improvement.


## Per-screen discrepancy ledger

| Screen/state family | Observed Rust discrepancy against Electron | Required direction |
|---|---|---|
| Empty library | Action labels and helper copy are too small; CTA surfaces are visually flat and narrower in emphasis than the reference. | Stronger title/body hierarchy, readable 14px actions, centered pill controls and clearer primary/secondary contrast. |
| Playlist | Header title/metadata hierarchy is weaker; play/shuffle actions are undersized typographically; topbar icon controls feel less balanced; track action row is dense. | Align title scale and baseline, center icon/text groups, use consistent 42px CTA geometry and clearer toolbar hit targets. |
| Mini-player | Track metadata, transport glyphs and secondary controls are visually too small; the control strip has less hierarchy than Electron. | Enlarge readable metadata, optically center transport artwork, strengthen active/playing state and spacing without changing playback behavior. |
| Full player | Transport and utility actions use the same low-emphasis native button treatment; text hierarchy is weaker around track metadata and playback controls. | Reuse the improved shared control system, preserve artwork frame and make the play control the clear focal point. |
| Equalizer | Preset/action labels and supporting values are too small; utility actions look like generic flat buttons. | Apply the larger type scale, distinguish primary/secondary actions, preserve the centered zero-dB graph baseline. |
| Library home | Playlist titles and supporting metadata are too small; card actions and play affordances have less visual weight. | Improve card typography and optical centering while preserving grid geometry and hover behavior. |
| Add menu | Menu labels and secondary descriptions are too small; the action sheet lacks a strong selected/primary hierarchy. | Increase menu typography and give each action a consistent centered hit area and clear surface state. |
| Settings (classic/graphite/light × five accents) | Small labels, option descriptions and control captions are too dense; the same weak button treatment repeats throughout the dialog. | Apply shared typography/control changes consistently across all 15 appearance/accent combinations; keep the already corrected dialog inset. |
| Playlist edit | Selection-toolbar labels and compact actions are too small and crowded; action emphasis is inconsistent. | Use readable compact buttons, centered icon targets and consistent row spacing. |
| Offline panel (idle/complete/failed) | Download/completion action looks underweighted; small metadata and failure details are hard to scan; icon controls need optical centering. | Keep 48px action surface, strengthen status/action hierarchy, use 12–14px labels and clear destructive-action treatment. |
| Track context menu | Native menu labels are too small and rows too compressed; the previous 432px panel left little room for a readable action rhythm. | Use 34px rows, 14px labels and the 272×456px panel. Rust's white-on-dark menu text is more legible than the Electron light-theme capture. |
| Queue (classic/graphite/light × five accents) | Track labels, secondary metadata and compact actions are undersized; row hierarchy is weaker. | Apply the shared typography and control scale while preserving queue selection and playback state. |

## Geometry vs. styling classification

- **True layout corrections:** settings content inset/section spacing; offline action height; context-menu panel/row budget; explicit icon artwork positioning within 36px targets; full-size button layout container.
- **Typography corrections:** global +1px scale; 14px standard buttons and inputs; 12px compact buttons; 14px menu actions; Segoe UI Variable Display.
- **Surface/visual corrections:** primary gradient, layered quiet surfaces, consistent pill radius, 12px icon-button radius and stronger accent hierarchy.
- **Not treated as geometry defects:** playback progress, active track, toast visibility, cover artwork, or other fixture data that differs between paired captures.

The screenshots in run 1278 are the pre-change baseline. The next fresh Rust capture must be compared against the newly captured Electron reference after the current batch; no post-change visual improvement is claimed until that comparison is reviewed.

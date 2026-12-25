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

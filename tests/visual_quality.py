#!/usr/bin/env python3
"""Validate UI assets and capture inputs, not incidental Slint source formatting."""
from __future__ import annotations

import json
import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
UI = ROOT / "ui"
SLINT = (UI / "main.slint").read_text(encoding="utf-8")
CAPTURE = (ROOT / "tests" / "capture_visuals.py").read_text(encoding="utf-8")
MAIN_RS = (ROOT / "src" / "main.rs").read_text(encoding="utf-8")
BASELINE = ROOT / "tests" / "visual-baseline"

checks: dict[str, bool] = {}
errors: list[str] = []

# Every image referenced by Slint must exist and be a valid image asset. This
# remains stable when components, colors, layout rules, or typography change.
assets = sorted(set(re.findall(r'@image-url\("([^"]+)"\)', SLINT)))
missing = [name for name in assets if not (UI / name).is_file()]
checks["all Slint image references resolve"] = bool(assets) and not missing

# Geometry guardrails grounded in the Electron desktop stylesheet.
checks["offline panel follows centered Electron 640px geometry"] = (
    "width: min(parent.width, 640px);" in SLINT
    and "height: 160px + (root.failed_downloads.length > 0 ? 86px : 0px);" in SLINT
)
checks["playlist track rows use compact desktop rhythm"] = (
    "height: 68px;" in SLINT
    and "width: 46px;" in SLINT
    and "padding-left: 14px; padding-right: 14px; padding-top: 9px; padding-bottom: 9px;" in SLINT
)
checks["queue rows match Electron list density"] = (
    "height: 54px;" in SLINT
    and "width: 38px; height: 38px; border-radius: 9px;" in SLINT
    and "width: parent.width < 700px ? parent.width - 28px : 660px;" in SLINT
)

if missing:
    errors.append(f"Missing Slint assets: {missing}")

svg_assets = [name for name in assets if name.lower().endswith(".svg")]
invalid_svg = []
for name in svg_assets:
    try:
        root = ET.parse(UI / name).getroot()
        if not root.tag.endswith("svg") or not root.attrib.get("viewBox"):
            invalid_svg.append(name)
    except (ET.ParseError, OSError):
        invalid_svg.append(name)
checks["referenced SVG assets parse and declare a viewBox"] = bool(svg_assets) and not invalid_svg
if invalid_svg:
    errors.append(f"Invalid SVG assets: {invalid_svg}")

# The capture harness must consume the live Electron manifest and fail when
# expected states are missing. Pixel differences remain review artifacts while
# the native design is intentionally allowed to improve on Electron.
checks["visual capture is manifest-driven"] = (
    'screenshot_manifest.get("states"' in CAPTURE
    and 'screenshot_manifest.get("appearanceStates"' in CAPTURE
    and '"missing_states"' in CAPTURE
    and '"missing_electron_files"' in CAPTURE
)
checks["playlist artwork fixture uses detail cover without hover controls"] = (
    '"02-playlist-default.png"' in CAPTURE and "cover_box = (38, 109, 310, 381)" in CAPTURE
)
checks["playlist hero exposes track count, duration, and source metadata"] = (
    "selected_playlist_metadata" in SLINT
    and "window.set_selected_playlist_metadata(metadata.into())" in MAIN_RS
    and '"sourceURL": "https://vk.com/music/playlist/visual"' in MAIN_RS
)
checks["capture refuses mismatched viewport dimensions"] = (
    "Native capture size" in CAPTURE and "got.resize(ref.size" not in CAPTURE
)
checks["visual baselines are present"] = BASELINE.is_dir() and any(BASELINE.glob("*.png"))
checks["settings dialog inset and first section align with Electron geometry"] = (
    "padding: 21px; spacing: 16px;" in SLINT
    and "width: parent.width < 700px ? parent.width - 32px : 680px;" in SLINT
)
checks["native top bar uses a translucent blurred surface with restrained depth"] = (
    "height: 62px;" in SLINT
    and "drop-shadow-blur: 18px;" in SLINT
    and "drop-shadow-blur: 18px;" in SLINT
    and "border-color: #ffffff20;" in SLINT
)
checks["offline completion and download actions share a consistent 48px control height"] = (
    "horizontal-stretch: 1; height: 48px;" in SLINT
    and "horizontal-stretch: 1; height: 40px;" not in SLINT
)

checks["accent variants remain appearance-specific and stable"] = (
    "appearance_choice == 1 ? #66D9E8 : #397F78" in SLINT
    and "appearance_choice == 1 ? #F07878 : #A47A2A" in SLINT
    and "appearance_choice == 0 ? #ff3d8c" in SLINT
    and "appearance_choice == 0 ? #33d1a8" in SLINT
)
checks["selection toolbar uses bounded icon actions instead of clipped text buttons"] = (
    'label: root.selected_track_count == root.tracks.length ? "Снять всё" : "Выбрать всё";' in SLINT
    and 'glyph: "▢";' in SLINT and 'glyph: "↑";' in SLINT
    and 'glyph: "⌫";' in SLINT and 'glyph: "✓";' in SLINT
    and 'label: "Перенос"; quiet: true; clicked => { root.open_track_transfer(true); }' not in SLINT
)
context_menu_source = SLINT.split("if track_context_menu_open : Rectangle {", 1)[1].split(
    "if eq_open : Rectangle {", 1
)[0]
checks["track context menu remains compact and avoids per-action card clutter"] = (
    "width: 288px; height: 456px;" in context_menu_source
    and "padding: 10px; spacing: 2px;" in context_menu_source
    and context_menu_source.count("MenuActionButton {") == 11
    and "border-radius: 16px;" in context_menu_source
)
checks["offline download card retains a translucent appearance-aware glass surface"] = (
    "background: @linear-gradient(125deg, root.theme_surface, root.theme_accent_soft, root.theme_surface_raised);" in SLINT
    and "root.appearance_choice == 2 ? #e58bb4aa : #ffffff24" in SLINT
    and 'text: "Скачано " + root.offline_downloaded_count + " из " + root.offline_total_count;' in SLINT
    and "root.download_playlist();" in SLINT
    and "root.remove_playlist_downloads(root.selected_playlist_id);" in SLINT
)
checks["equalizer response and draggable band nodes share the zero-dB baseline"] = (
    "y: parent.height * 0.5;" in SLINT
    and "0.53 - root.eq_band_gains" not in SLINT
    and ' + " dB";' in SLINT
)
icon_button_source = (
    SLINT.split("component IconButton inherits Rectangle {", 1)[1]
    .split("component GlassLineEdit inherits Rectangle {", 1)[0]
    if "component IconButton inherits Rectangle {" in SLINT
    and "component GlassLineEdit inherits Rectangle {" in SLINT
    else ""
)
checks["icon buttons select image and glyph rendering without relying on unloaded image dimensions"] = (
    'if root.glyph == "" : Image {' in icon_button_source
    and 'if root.glyph != "" : Text {' in icon_button_source
    and 'if root.icon_image.width > 0 : Image {' not in icon_button_source
)

checks["playlist track list uses a compact header and consistent row rhythm"] = (
    "height: 36px;" in SLINT
    and "height: 76px;" in SLINT
    and "padding-top: 12px; padding-bottom: 12px;" in SLINT
    and "animate background { duration: 150ms; easing: ease-out; }" in SLINT
    and "Rectangle { height: 10px; background: transparent; }" in SLINT
)

checks["track rows have enough height for the artwork and vertical padding without clipping"] = (
    "height: 76px;" in SLINT
    and "padding-top: 12px; padding-bottom: 12px;" in SLINT
    and "width: 48px;" in SLINT and "height: 48px;" in SLINT
)
# Shared controls are audited as components, not by broad source-wide substring matches.
glass_button = SLINT.split("component GlassButton inherits Rectangle {", 1)[1].split("component MenuActionButton inherits Rectangle {", 1)[0]
menu_button = SLINT.split("component MenuActionButton inherits Rectangle {", 1)[1].split("component IconButton inherits Rectangle {", 1)[0]
checks["track context menu fits all eleven actions with an explicit vertical budget"] = (
    "width: 288px; height: 456px;" in context_menu_source
    and context_menu_source.count("MenuActionButton {") == 11
    and "height: 36px;" in menu_button
    and "padding: 10px; spacing: 2px;" in context_menu_source
)


icon_button = SLINT.split("component IconButton inherits Rectangle {", 1)[1].split("component GlassLineEdit inherits Rectangle {", 1)[0]
line_edit = SLINT.split("component GlassLineEdit inherits Rectangle {", 1)[1].split("component ThemeToggle inherits Rectangle {", 1)[0]
checks["primary and quiet buttons use centered 44px pill geometry with depth"] = (
    "height: compact ? 36px : 44px;" in glass_button
    and "border-radius: 999px;" in glass_button
    and "font-size: root.compact ? 13px : 15px;" in glass_button
    and "x: 0px; y: 0px; width: 100%; height: 100%;" in glass_button
    and "horizontal-alignment: center;" in glass_button
    and "vertical-alignment: center;" in glass_button
    and "drop-shadow-blur: quiet ? 12px : 18px;" in glass_button
    and "drop-shadow-blur: quiet ? 12px : 18px;" in glass_button
    and "@linear-gradient(135deg, root.accent, root.accent_secondary)" in glass_button
)
checks["icon actions use centered 38px targets with glass and depth"] = (
    "width: 38px; height: 38px;" in icon_button
    and "border-radius: 13px;" in icon_button
    and "width: 24px; height: 24px;" in icon_button
    and "x: 7px; y: 7px;" in icon_button
    and "x: 0px; y: 0px; width: 100%; height: 100%;" in icon_button
    and "horizontal-alignment: center;" in icon_button
    and "vertical-alignment: center;" in icon_button
    and "drop-shadow-blur: active ? 14px : 9px;" in icon_button
    and "drop-shadow-blur: active ? 14px : 9px;" in icon_button
)
checks["context menu actions use 36px glass rows and readable 14px labels"] = (
    "height: 36px;" in menu_button and "font-size: 14px;" in menu_button
    and "vertical-alignment: center;" in menu_button
    and "border-radius: 10px;" in menu_button
    and "menu_hit_area.has-hover" in menu_button
    and "width: 288px; height: 456px;" in SLINT
)
checks["search and text inputs use a 42px glass baseline and 14px default text"] = (
    "in property <length> font-size: 14px;" in line_edit and "height: 42px;" in line_edit
    and "background: root.framed" in line_edit
    and "drop-shadow-blur: root.framed ? 12px : 0px;" in line_edit
)
checks["native UI uses Segoe UI Variable Display typography"] = (
    'font-family: "Segoe UI Variable";' not in SLINT
    and 'font-family: "Segoe UI Variable Display";' in SLINT
)
checks["small native labels do not fall below the 9px floor"] = (
    "font-size: 8px;" not in SLINT and "font-size: 7px;" not in SLINT
)

# The equalizer header must not use a full-width invisible hit target over
# its title; all utility actions must remain in one aligned control row.
checks["equalizer close action does not overlap the heading"] = (
    'label: "Готово"; quiet: true; clicked => { root.eq_open = false; }' in SLINT
    and 'Text { text: "Готово"; color: root.theme_accent;' not in SLINT
    and 'TouchArea { width: 100%; height: 100%; clicked => { root.eq_open = false; } }' not in SLINT
)
eq_utility_row = re.search(
    r'HorizontalLayout\s*\{\s*padding: 8px; spacing: 8px;(?P<row>.*?)\n\s*\}\n\s*\}',
    SLINT,
    re.S,
)
eq_utility_controls = eq_utility_row.group("row") if eq_utility_row else ""
checks["equalizer primary band actions are visible beside the enable toggle"] = (
    bool(eq_utility_row)
    and 'label: "＋ Добавить точку"' in eq_utility_controls
    and 'label: "Удалить выбранную"' in eq_utility_controls
    and 'label: "Сбросить настройки"' in eq_utility_controls
)
checks["equalizer JSON import and export remain available in the advanced actions row"] = (
    'label: "Импорт JSON"' in SLINT
    and 'label: "Экспорт JSON"' in SLINT
    and 'Text { text: "JSON";' in SLINT
)
checks["equalizer primary actions appear before the response graph"] = (
    SLINT.index('label: "＋ Добавить точку"') < SLINT.index("eq_graph := Rectangle")
    and SLINT.index('label: "Удалить выбранную"') < SLINT.index("eq_graph := Rectangle")
)
# High-impact layout regressions found by the Electron/Rust screenshot audit.
checks["empty library content is centered across the full content width"] = (
    "width: 100%; height: 520px;" in SLINT
    and SLINT.count("HorizontalLayout { width: 100%; alignment: center;") >= 5
)
checks["playlist hero follows the reference top alignment and explicit section rhythm"] = (
    "spacing: 0px;" in SLINT
    and "alignment: start;\n                                padding-top: 30px;\n                                spacing: 10px;" in SLINT
    and "Rectangle { height: 52px; background: transparent; }" in SLINT
    and "Rectangle { height: 26px; background: transparent; }" in SLINT
    and 'height: 44px; label: "Играть";' in SLINT
    and 'height: 44px; label: "Перемешать";' in SLINT
)
checks["idle offline panel presents one full-width download action"] = (
    "if !root.playlist_download_in_progress" in SLINT
    and "&& root.offline_downloaded_count < root.offline_total_count" in SLINT
    and "&& root.failed_downloads.length == 0 : GlassButton {" in SLINT
    and "horizontal-stretch: 1; height: 48px;" in SLINT
    and 'label: "Скачать плейлист"; quiet: true;' in SLINT
)

checks["EQ graph has symmetric labels with zero aligned to its center line"] = (
    "for row in [0, 1, 2, 3, 4, 5, 6] : Rectangle" in SLINT
    and "for row in [0, 1, 2, 3, 4, 5, 6] : Text" in SLINT
    and '(root.eq_scale - row * root.eq_scale / 3).to-fixed(0) + " dB"' in SLINT
    and "y: parent.height * 0.5;" in SLINT
)
checks["mini-player content fills the row and anchors artwork to the left inset"] = (
    "width: 100%; height: 75px;" in SLINT
    and "spacing: 14px;" in SLINT
    and "alignment: start;" in SLINT
)
checks["playlist cover badge is hidden unless the playlist is pinned or favorited"] = (
    "if playlist.is_favorites || playlist.is_pinned : Rectangle" in SLINT
    and "if !playlist.is_favorites && playlist.is_pinned : Image" in SLINT
)
checks["mini-player transport is centered independently of metadata and right-side tools"] = (
    "width: 160px; height: 56px; alignment: center; spacing: 9px;" in SLINT
    and "horizontal-stretch: 1; height: 75px; alignment: end; spacing: 6px;" in SLINT
    and "horizontal-stretch: 1; height: 75px; spacing: 14px; alignment: start;" in SLINT
    and "if root.width > 900px : Slider" in SLINT
)
checks["full player preserves Electron's two-column geometry with refined controls"] = (
    "width: min(558px, root.height - (root.spectrum_full ? 360px : 250px));" in SLINT
    and "width: 42%; alignment: start; padding-top: 70px;" in SLINT
    and "font-size: 25px;" in SLINT
    and 'glyph: "⏮";' in SLINT and 'glyph: "⏭";' in SLINT
    and "drop-shadow-blur: 28px;" in SLINT
    and 'label: "EQ"; icon_image: @image-url("icons/equalizer.svg");' in SLINT
)
checks["glass button icon and label are centered as a single group"] = (
    "alignment: center; spacing: 8px;" in glass_button
    and "max-width: parent.width - (root.icon_image.width > 0 ? 44px : 20px);" in glass_button
    and "x: compact ? 13px : 17px;" not in glass_button
)
checks["track context menu keeps readable high-contrast dark glass in every palette"] = (
    "background: @linear-gradient(155deg, #34283ff2, #1b1729f7);" in context_menu_source
    and "color: #fffaff;" in context_menu_source
    and "drop-shadow-blur: 24px;" in context_menu_source
)
checks["queue rows reuse actual track artwork instead of generic placeholders"] = (
    "cover: image," in SLINT
    and "if item.cover.width > 0 : Image" in SLINT
    and "map(cached_cover_image)" in MAIN_RS
    and "item.cover" in SLINT
)
checks["offline download and cleanup expose timed glass notifications"] = (
    "in-out property <bool> notification_visible: false;" in SLINT
    and "if notification_visible : Rectangle" in SLINT
    and "notification_kind == 0" in SLINT
    and "fn show_notification(" in MAIN_RS
    and "TimerMode::SingleShot" in MAIN_RS
    and "Плейлист готов офлайн" in MAIN_RS
    and "notification_timer_for_import" in MAIN_RS
)
checks["offline completion action uses a theme-aware glass accent surface"] = (
    "root.offline_downloaded_count >= root.offline_total_count && root.failed_downloads.length == 0" in SLINT
    and "border-radius: 999px;" in SLINT
    and '"✓ Всё скачано"' in SLINT
)
checks["mini-player transport uses semantic previous and next icons"] = (
    'glyph: "⏮"' in SLINT and 'glyph: "⏭"' in SLINT
)
checks["equalizer analysis controls have enough vertical room for their hit targets"] = (
    "height: 82px; spacing: 6px;" in SLINT
    and "height: 38px;" in SLINT
    and 'compact: true; label: "±6"' in SLINT
)
report = {"status": "passed" if all(checks.values()) else "failed",
          "checks": checks, "asset_count": len(assets), "svg_count": len(svg_assets),
          "errors": errors}
print(json.dumps(report, indent=2))
if not all(checks.values()):
    raise SystemExit(1)

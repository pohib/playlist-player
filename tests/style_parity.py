#!/usr/bin/env python3
"""Audit the Rust UI against tokens extracted from the canonical Electron CSS."""
from __future__ import annotations

import json
import os
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SLINT = (ROOT / "ui" / "main.slint").read_text(encoding="utf-8")
BASELINE = json.loads((ROOT / "tests" / "electron-style-baseline.json").read_text(encoding="utf-8"))
ELECTRON_CSS = Path(os.environ.get(
    "ELECTRON_STYLE_PATH", ROOT.parent / "electron-reference" / "renderer" / "style.css"
))


def css_root_tokens(css: str) -> dict[str, str]:
    match = re.search(r":root\s*\{([\s\S]*?)\}", css)
    if not match:
        raise AssertionError("Canonical Electron CSS has no :root token block")
    declarations = {}
    for name, value in re.findall(r"(--[\w-]+)\s*:\s*([^;]+);", match.group(1)):
        declarations[name] = re.sub(r"\s+", " ", value.strip())
    return declarations


def css_rule(css: str, selector: str) -> str:
    match = re.search(re.escape(selector) + r"\s*\{([^}]*)\}", css)
    if not match:
        raise AssertionError(f"Missing canonical Electron selector: {selector}")
    return match.group(1)


class ElectronStyleParity(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        if not ELECTRON_CSS.is_file():
            raise AssertionError(
                f"Canonical Electron CSS is unavailable: {ELECTRON_CSS}. "
                "CI must checkout pc-port into electron-reference."
            )
        cls.css = ELECTRON_CSS.read_text(encoding="utf-8")
        cls.tokens = css_root_tokens(cls.css)

    def test_baseline_is_extracted_from_real_electron_root(self):
        self.assertEqual(BASELINE["source"], "pc-port/renderer/style.css :root")
        self.assertEqual(BASELINE["tokens"], self.tokens)
        self.assertGreaterEqual(len(self.tokens), 10)

    def test_rust_background_matches_electron(self):
        for token in ("--bg-top", "--bg-bottom"):
            self.assertIn(self.tokens[token].lower(), SLINT.lower())

    def test_rust_default_accent_matches_electron(self):
        self.assertIn("#ff4d8f", SLINT.lower())
        self.assertIn("#7861ff", SLINT.lower())
        self.assertEqual(self.tokens["--a-rgb"], "255,77,143")
        self.assertEqual(self.tokens["--b-rgb"], "120,97,255")

    def test_rust_surface_preserves_electron_alpha_values(self):
        self.assertRegex(self.tokens["--glass"], r"rgba\(255,255,255,\.07\)")
        self.assertRegex(self.tokens["--stroke"], r"rgba\(255,255,255,\.10\)")
        self.assertIn("theme_surface:", SLINT)
        self.assertIn("theme_border:", SLINT)
        self.assertIn("appearance_choice", SLINT)
        self.assertIn("Исходная", SLINT)
        self.assertIn("Graphite Dark", SLINT)
        self.assertIn("Soft Light", SLINT)
        self.assertIn("appearance_choice == 0 ? #0a0a17", SLINT)
        main = (ROOT / "src" / "main.rs").read_text(encoding="utf-8")
        self.assertIn('set_appearance_choice(', main)
        self.assertIn('preferences["appearanceChoice"]', main)
        self.assertIn('"appearanceChoice": window.get_appearance_choice()', main)

    def test_electron_geometry_contract_is_read_from_selectors(self):
        topbar = css_rule(self.css, ".topbar")
        icon_button = css_rule(self.css, ".ibtn")
        glass_button = css_rule(self.css, ".btn")
        self.assertRegex(topbar, r"height:\s*var\(--top-h\)")
        self.assertRegex(icon_button, r"width:\s*36px")
        self.assertRegex(icon_button, r"height:\s*36px")
        self.assertRegex(glass_button, r"justify-content:\s*center")
        self.assertEqual(self.tokens["--top-h"], "52px")
        app_start = SLINT.index("export component AppWindow")
        topbar_start = SLINT.index("height: 52px;", app_start)
        topbar_end = SLINT.index("if root.selected_playlist_id == \"\" : IconButton", topbar_start)
        rust_topbar = SLINT[topbar_start:topbar_end]
        self.assertIn("padding-left: 18px", rust_topbar)
        self.assertIn("padding-right: 16px", rust_topbar)
        self.assertRegex(rust_topbar, r"width: 440px; height: 40px")

    def test_shared_buttons_center_content_and_animate(self):
        button = re.search(r"component GlassButton[\s\S]*?\n}\n", SLINT)
        icon = re.search(r"component IconButton[\s\S]*?\n}\n", SLINT)
        self.assertIsNotNone(button)
        self.assertIsNotNone(icon)
        for name, match in (("GlassButton", button), ("IconButton", icon)):
            block = match.group()
            self.assertIn("vertical-alignment: center", block, name)
            self.assertIn("animate background", block, name)
            self.assertIn("animate border-color", block, name)
        self.assertIn("horizontal-alignment: center", button.group())

    def test_settings_done_is_in_the_header_and_closes_settings(self):
        start = SLINT.index("if settings_open :")
        end = SLINT.index("if playlist_manager_open :", start)
        settings = SLINT[start:end]
        header = re.search(r"HorizontalLayout\s*\{([\s\S]*?)\n                    }", settings)
        self.assertIsNotNone(header)
        content = header.group(1)
        self.assertIn('text: "Настройки"', content)
        self.assertIn('label: "Готово"', content)
        self.assertIn("settings_done := GlassButton", content)
        self.assertIn("settings_open_button := IconButton", SLINT)
        self.assertIn("clicked => { root.settings_open = false; }", content)
        self.assertIn("horizontal-stretch: 1", content)

    def test_playlist_grid_tracks_electron_responsive_geometry(self):
        grid = re.search(r"FlexboxLayout\s*\{([\s\S]*?)for playlist\[i\]", SLINT)
        self.assertIsNotNone(grid)
        block = grid.group(1)
        self.assertIn("spacing-horizontal: 22px", block)
        self.assertIn("spacing-vertical: 24px", block)
        self.assertIn("flex-wrap: wrap", block)
        # Regression guard: the wrapping container must receive a real content
        # width instead of collapsing to the intrinsic width of one playlist tile.
        # The native grid must use the live viewport width. A fixed
        # 1280px canvas collapses or clips cards at smaller window sizes.
        self.assertIn("width: 100%;", block)
        self.assertNotIn("width: 1280px", block)
        self.assertIn("max-width: 1336px", SLINT)
        card_start = SLINT.index("for playlist[i] in playlists")
        card_end = SLINT.index("if selected_playlist_id !=", card_start)
        card = SLINT[card_start:card_end]
        self.assertIn("width: 300px", card)
        self.assertNotIn("min-width:", card)
        self.assertNotIn("max-width:", card)
        self.assertNotIn("horizontal-stretch: 1", card)
        self.assertIn("height: 357px", card)
        self.assertIn("padding: 16px", card)
        self.assertIn("width: 268px", card)
        self.assertIn("height: 268px", card)
        self.assertIn("Fixed tile geometry", card)
        self.assertRegex(
            card,
            r"background:\s*@linear-gradient\(145deg,\s*#ffffff[0-9a-f]{2},\s*#ffffff[0-9a-f]{2}\)",
        )
        self.assertIn("max-width: 1336px", SLINT)
        self.assertIn("padding-left: 28px", SLINT)
        self.assertIn("padding-right: 28px", SLINT)
        self.assertNotIn("height: self.width + 66px", SLINT)
        self.assertNotIn("padding-left: root.width >", SLINT)

    def test_scroll_views_do_not_bind_content_width_to_their_viewport(self):
        # ScrollView's Flickable derives its content extent while resolving
        # viewport geometry. Binding content-width back to parent.width creates
        # a reactive cycle during first window instantiation in Slint 1.18.
        self.assertNotRegex(
            SLINT,
            r"content-width\\s*:\\s*(?:parent\\.width|root\\.width)"
        )

    def test_scroll_view_content_width_is_not_bound_back_to_viewport(self):
        # Only inspect the ScrollView's immediate content layout. A nested
        # playlist-card VerticalLayout may legitimately use width: 100%.
        self.assertGreaterEqual(len(re.findall(r"\bScrollView\s*\{", SLINT)), 10)
        self.assertNotRegex(
            SLINT,
            r"ScrollView\s*\{[^{}]*VerticalLayout\s*\{\s*width:\s*100%",
            "A ScrollView's immediate content layout must not bind its width to the viewport",
        )

    def test_settings_panel_tracks_electron_viewport_height(self):
        start = SLINT.index("settings_panel := Rectangle")
        end = SLINT.index("ScrollView", start)
        panel = SLINT[start:end]
        self.assertIn("height: parent.height - 24px", panel)
        self.assertIn("y: (parent.height - self.height) / 2", panel)
        self.assertIn("width: parent.width < 700px ? parent.width - 32px : 744px", panel)

    def test_native_full_player_and_queue_match_electron_modal_scale(self):
        full_start = SLINT.index("if full_player_open : Rectangle")
        full = SLINT[full_start:]
        self.assertIn("width: 564px; height: 564px", full)
        self.assertIn("width: 40%; alignment: center", full)
        self.assertIn("width: parent.width < 700px ? parent.width - 28px : 744px", SLINT)

    def test_settings_controls_have_real_event_bindings(self):
        start = SLINT.index("if settings_open :")
        end = SLINT.index("if playlist_manager_open :", start)
        settings = SLINT[start:end]
        self.assertGreaterEqual(settings.count("changed(value) =>"), 6)
        self.assertIn("root.theme_choice =", settings)
        self.assertIn("root.cover_animation = value", settings)
        self.assertIn("root.spectrum_list = value", settings)
        self.assertGreaterEqual(settings.count("TouchArea { width: 100%; height: 100%;"), 5)
        self.assertGreaterEqual(settings.count("clicked => { root.theme_choice ="), 5)
        self.assertIn("cover_animation_toggle := ThemeToggle", settings)

    def test_settings_changes_are_persisted_by_native_runtime(self):
        self.assertIn("callback preferences_changed();", SLINT)
        for setting in ("cover_animation", "spectrum_list", "spectrum_mini",
                        "spectrum_full", "recent_section", "play_time_section",
                        "eq_enabled"):
            self.assertIn("root." + setting + " = value; root.preferences_changed();", SLINT)
        # Theme swatches use literal palette indices rather than a toggle value.
        for choice in range(5):
            self.assertIn(
                f"root.theme_choice = {choice}; root.preferences_changed();", SLINT
            )
        main = (ROOT / "src" / "main.rs").read_text(encoding="utf-8")
        storage = (ROOT / "src" / "storage.rs").read_text(encoding="utf-8")
        self.assertIn('storage::load_state(&data_dir, "prefs.json")', main)
        self.assertIn('storage::save_state(&preferences_dir_for_worker, "prefs.json"', main)
        self.assertIn("pub fn load_state", storage)
        self.assertIn("pub fn save_state", storage)

    def test_offline_panel_uses_native_progress_and_theme_accent(self):
        for token in (
            "if root.offline_total_count > 0 : Rectangle",
            "offline_downloaded_count", "offline_total_count",
            "offline_download_progress", "Офлайн-режим", "✓ Всё скачано",
            "root.remove_playlist_downloads(root.selected_playlist_id)",
            "root.download_playlist()",
        ):
            self.assertIn(token, SLINT)
        main = (ROOT / "src" / "main.rs").read_text(encoding="utf-8")
        self.assertIn("window.set_offline_downloaded_count(offline_counts.1)", main)
        self.assertIn("window.set_offline_download_progress", main)

    def test_track_context_menu_has_native_actions_and_escape_close(self):
        self.assertIn("track_context_menu_open", SLINT)
        self.assertIn("root.context_menu_track_id = track.id", SLINT)
        self.assertIn("root.queue_add_selected(true)", SLINT)
        self.assertIn("root.queue_add_selected(false)", SLINT)
        self.assertIn("root.toggle_favorite(root.context_menu_track_id)", SLINT)
        self.assertIn("root.open_track_transfer(false)", SLINT)
        self.assertIn("root.open_track_transfer(true)", SLINT)
        self.assertIn("root.remove_selected_track_download()", SLINT)
        self.assertIn("root.open_selected_track_source()", SLINT)
        self.assertIn("root.delete_track(root.context_menu_track_id)", SLINT)
        self.assertIn("root.track_editor_open = true", SLINT)
        self.assertIn("root.track_context_menu_open = false", SLINT)

    def test_theme_toggle_has_explicit_hit_area_and_press_feedback(self):
        start = SLINT.index("component ThemeToggle")
        end = SLINT.index("export component AppWindow", start)
        toggle = SLINT[start:end]
        self.assertIn("toggle_hit_area := TouchArea", toggle)
        self.assertIn("width: 100%; height: 100%", toggle)
        self.assertIn("toggle_hit_area.pressed", toggle)
        self.assertIn("animate background", toggle)

    def test_visual_capture_accepts_intentional_windows_shutdown(self):
        capture = (ROOT / "tests" / "capture_visuals.py").read_text(encoding="utf-8")
        self.assertIn("stopped_by_capture = True", capture)
        self.assertIn("and not stopped_by_capture", capture)
        self.assertIn("TerminateProcess on Windows", capture)

    def test_visual_capture_emits_overlays_and_region_diffs(self):
        capture = (ROOT / "tests" / "capture_visuals.py").read_text(encoding="utf-8")
        self.assertIn('Image.blend(ref, got, 0.5)', capture)
        self.assertIn('diff-{actual.stem}-{name}.png', capture)
        self.assertIn('"changed_pixels_over_24"', capture)
        self.assertIn('"overlay"', capture)

    def test_native_local_playback_is_wired_to_track_selection_and_mini_player(self):
        cargo = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
        library = (ROOT / "src" / "lib.rs").read_text(encoding="utf-8")
        playback = (ROOT / "src" / "playback.rs").read_text(encoding="utf-8")
        main = (ROOT / "src" / "main.rs").read_text(encoding="utf-8")
        self.assertIn('rodio = "0.20.1"', cargo)
        self.assertIn("pub mod playback;", library)
        self.assertIn("pub struct AudioPlayer", playback)
        self.assertIn("Decoder::new", playback)
        self.assertIn("self.sink.pause()", playback)
        self.assertIn('track.get("localPath")', main)
        self.assertIn("window.on_toggle_playback", main)
        self.assertIn("callback toggle_playback();", SLINT)
        self.assertIn("root.toggle_playback();", SLINT)
        self.assertIn('source: root.is_playing ? @image-url("icons/pause.svg") : @image-url("icons/play.svg")', SLINT)
        self.assertIn("root.toggle_playback();", SLINT)
        self.assertTrue((ROOT / "ui" / "icons" / "pause.svg").is_file())
        self.assertTrue((ROOT / "ui" / "icons" / "play.svg").is_file())

    def test_native_playback_queue_supports_repeat_and_shuffle(self):
        playback = (ROOT / "src" / "playback.rs").read_text(encoding="utf-8")
        main = (ROOT / "src" / "main.rs").read_text(encoding="utf-8")
        self.assertIn("pub enum RepeatMode", playback)
        self.assertIn("RepeatMode::All", playback)
        self.assertIn("RepeatMode::One", playback)
        self.assertIn("set_shuffle", playback)
        self.assertIn("window.on_toggle_shuffle", main)
        self.assertIn("window.on_cycle_repeat", main)
        self.assertIn("fn rebuild_playback_queue(", main)
        self.assertIn("build_playback_queue(library, playlist_id, selected_id)", main)
        self.assertIn("queue.replace_preserving_modes(", main)
        self.assertIn("rebuild_playback_queue(", main)

    def test_native_playback_seek_volume_and_progress_are_connected(self):
        playback = (ROOT / "src" / "playback.rs").read_text(encoding="utf-8")
        main = (ROOT / "src" / "main.rs").read_text(encoding="utf-8")
        self.assertIn("pub fn seek", playback)
        self.assertIn("pub fn set_volume", playback)
        self.assertIn("window.on_seek_to", main)
        self.assertIn("window.on_volume_changed", main)
        self.assertIn("window.set_playback_progress(progress)", main)
        self.assertIn("callback seek_to(float);", SLINT)
        self.assertIn("callback volume_changed(float);", SLINT)
        self.assertIn("Slider { minimum: 0; maximum: 100;", SLINT)

    def test_ambient_background_remains_theme_aware(self):
        self.assertIn("theme_accent", SLINT)
        self.assertIn("ambient_phase", SLINT)
        self.assertIn('appearance_choice == 1 ? @image-url("backgrounds/ambient-graphite.svg")', SLINT)
        graphite = (ROOT / "ui" / "backgrounds" / "ambient-graphite.svg").read_text(encoding="utf-8")
        self.assertIn("#29252d", graphite.lower())
        self.assertIn("#98717f", graphite.lower())
        self.assertIn("color: root.theme_text", SLINT)
        self.assertIn("color: root.theme_muted", SLINT)
        self.assertIn('root.theme_choice == 3 ? @image-url("backgrounds/ambient-blue.svg")', SLINT)
        self.assertIn(': @image-url("backgrounds/ambient-mint.svg")', SLINT)
        for asset in (
            "ambient-pink.svg",
            "ambient-rose.svg",
            "ambient-violet.svg",
            "ambient-blue.svg",
            "ambient-mint.svg",
            "ambient-graphite.svg",
            "ambient-light.svg",
        ):
            self.assertTrue((ROOT / "ui" / "backgrounds" / asset).is_file())



    def test_native_visual_review_uses_correct_artwork_and_capture_geometry(self):
        capture = (ROOT / "tests" / "capture_visuals.py").read_text(encoding="utf-8")
        main = (ROOT / "src" / "main.rs").read_text(encoding="utf-8")
        self.assertIn("cover_box = (52, 176, 296, 420)", capture)
        self.assertIn('track_reference = reference.parent / "04-full-player-default.png"', capture)
        self.assertIn('"customCover": std::env::var("PLAYLIST_PLAYER_VISUAL_COVER_0")', main)
        self.assertIn("capturing {filename}", capture)
        self.assertIn("captured {filename}", capture)

    def test_native_full_player_is_an_opaque_accent_framed_surface(self):
        start = SLINT.index("if full_player_open : Rectangle")
        # The full-player overlay is declared after the add-menu overlay
        # in the current Slint tree, so its block extends to the end of the file.
        player = SLINT[start:]
        self.assertIn("background: @linear-gradient(145deg, root.theme_bg, root.theme_bg_bottom)", player)
        self.assertIn("border-color: root.theme_accent", player)
        self.assertIn("border-radius: 32px", player)
        self.assertNotIn("background: #00000038", player)

    def test_playlist_edit_capture_scrolls_to_selected_rows_and_inputs_are_glass(self):
        self.assertIn("content-y: root.track_selection_mode || root.track_context_menu_open ? 250px", SLINT)
        self.assertIn("root.visual_mini_player_capture ? 450px", SLINT)
        self.assertIn("search_input := GlassLineEdit", SLINT)
        self.assertIn("component GlassLineEdit inherits Rectangle", SLINT)
        self.assertIn("selection-background-color: #ff4d8f88", SLINT)
        self.assertIn("background: root.framed", SLINT)
        self.assertIn("background: #ffffff0b", SLINT)
        glass = re.search(r"component GlassButton inherits Rectangle[\s\S]*?\n}\n", SLINT)
        self.assertIsNotNone(glass)
        self.assertIn("root.appearance_choice == 2 ? #ffffffb8", glass.group())
        self.assertIn("quiet ? root.theme_text", glass.group())


    def test_playlist_hero_defaults_to_playback_and_hides_management_controls(self):
        main = (ROOT / "src" / "main.rs").read_text(encoding="utf-8")
        self.assertIn("playlist_details_editing", SLINT)
        self.assertIn('label: "Играть"', SLINT)
        self.assertIn('label: "Перемешать"', SLINT)
        self.assertIn("callback play_selected_playlist(bool);", SLINT)
        self.assertIn("window.on_play_selected_playlist", main)
        self.assertIn("window.invoke_queue_select(0)", main)


if __name__ == "__main__":
    unittest.main(verbosity=2)

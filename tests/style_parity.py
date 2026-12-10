#!/usr/bin/env python3
"""Static visual/interaction parity contract against the canonical Electron UI."""
from __future__ import annotations
import json
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SLINT = (ROOT / "ui" / "main.slint").read_text(encoding="utf-8")
BASELINE = json.loads((ROOT / "tests" / "electron-style-baseline.json").read_text(encoding="utf-8"))

class ElectronStyleParity(unittest.TestCase):
    def test_reference_tokens_are_auditable(self):
        self.assertEqual(BASELINE["source"], "pc-port/renderer/style.css :root")
        self.assertGreaterEqual(len(BASELINE["tokens"]), 8)

    def test_rust_background_matches_electron(self):
        for value in ("#0a0a17", "#21123d"):
            self.assertIn(value, SLINT.lower())

    def test_rust_default_accent_matches_electron(self):
        for value in ("#ff4d8f", "#7861ff"):
            self.assertIn(value, SLINT.lower())

    def test_glass_surface_has_alpha_and_stroke(self):
        self.assertRegex(SLINT.lower(), r"theme_surface:\s*#[0-9a-f]{8}")
        self.assertIn("theme_border:", SLINT)
        self.assertIn("theme_surface_raised", SLINT)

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

    def test_settings_done_is_a_real_top_right_button(self):
        start = SLINT.index("if settings_open :")
        end = SLINT.index("if playlist_manager_open :", start)
        settings = SLINT[start:end]
        header = re.search(r"HorizontalLayout\s*\{([\s\S]*?)\n                    }", settings)
        self.assertIsNotNone(header)
        text = header.group(1)
        self.assertIn('text: "Настройки"', text)
        self.assertIn('label: "Готово"', text)
        self.assertIn("GlassButton", text)
        self.assertIn("clicked => { root.settings_open = false; }", text)
        self.assertIn("horizontal-stretch: 1", text)

    def test_settings_controls_have_callbacks(self):
        start = SLINT.index("if settings_open :")
        end = SLINT.index("if playlist_manager_open :", start)
        settings = SLINT[start:end]
        self.assertGreaterEqual(settings.count("TouchArea { clicked =>"), 5)
        self.assertGreaterEqual(settings.count("changed(value) =>"), 6)
        self.assertIn("root.theme_choice =", settings)

    def test_ambient_background_remains_theme_aware(self):
        self.assertIn("theme_accent", SLINT)
        self.assertIn("ambient_phase", SLINT)

    def test_reference_layout_metrics_are_present(self):
        for marker in ("1360px", "900px", "font-size: 16px", "border-radius: 24px"):
            self.assertIn(marker, SLINT)

if __name__ == "__main__":
    unittest.main(verbosity=2)

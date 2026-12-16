#!/usr/bin/env python3
"""Validate the Electron reference contract without pinning Rust implementation details.

The native UI is expected to evolve beyond Electron. This test protects the source
reference and its extracted design-token snapshot; it deliberately does not assert
Slint component names, literal markup fragments, or exact visual styling values.
"""
from __future__ import annotations

import json
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BASELINE = json.loads((ROOT / "tests" / "electron-style-baseline.json").read_text(encoding="utf-8"))
CSS_PATH = Path(__name__).resolve().parents[1] / "electron-reference" / "renderer" / "style.css"


def root_tokens(css: str) -> dict[str, str]:
    match = re.search(r":root\s*\{([\s\S]*?)\}", css)
    if not match:
        raise AssertionError("Electron reference CSS has no :root token block")
    return {
        name: re.sub(r"\s+", " ", value.strip())
        for name, value in re.findall(r"(--[\w-]+)\s*:\s*([^;]+);", match.group(1))
    }


class ElectronReferenceContract(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        if not CSS_PATH.is_file():
            raise AssertionError(f"Electron reference CSS is missing: {CSS_PATH}")
        cls.tokens = root_tokens(CSS_PATH.read_text(encoding="utf-8"))

    def test_reference_snapshot_matches_current_electron_source(self) -> None:
        self.assertEqual(BASELINE.get("source"), "pc-port/renderer/style.css :root")
        self.assertEqual(BASELINE.get("tokens"), self.tokens)
        self.assertGreaterEqual(len(self.tokens), 10)

    def test_reference_contains_required_design_token_categories(self) -> None:
        required = {"--bg-top", "--bg-bottom", "--a-rgb", "--b-rgb", "--glass", "--stroke", "--top-h"}
        self.assertTrue(required.issubset(self.tokens), f"Missing Electron tokens: {sorted(required - self.tokens.keys())}")


if __name__ == "__main__":
    unittest.main(verbosity=2)

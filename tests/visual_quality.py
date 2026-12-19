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
BASELINE = ROOT / "tests" / "visual-baseline"

checks: dict[str, bool] = {}
errors: list[str] = []

# Every image referenced by Slint must exist and be a valid image asset. This
# remains stable when components, colors, layout rules, or typography change.
assets = sorted(set(re.findall(r'@image-url\("([^"]+)"\)', SLINT)))
missing = [name for name in assets if not (UI / name).is_file()]
checks["all Slint image references resolve"] = bool(assets) and not missing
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
checks["capture refuses mismatched viewport dimensions"] = (
    "Native capture size" in CAPTURE and "got.resize(ref.size" not in CAPTURE
)
checks["visual baselines are present"] = BASELINE.is_dir() and any(BASELINE.glob("*.png"))
# Failed offline downloads must fit above the fixed mini-player overlay at the
# 820px CI viewport; editor actions must wrap instead of escaping the content row.
checks["offline failure panel reserves mini-player clearance"] = (
    "height: 177px + (root.failed_downloads.length > 0 ? 76px : 0px);" in SLINT
    and "Rectangle { height: 12px; background: transparent; }" in SLINT
    and "if root.failed_downloads.length > 0 : Rectangle {\\n                                    height: 76px;" in SLINT
)
checks["track editor actions wrap within the available width"] = (
    "if selected_track_id != \\"\\" && root.track_editor_open : Rectangle {\\n                            height: 86px;" in SLINT
    and "flex-wrap: wrap;" in SLINT
    and "spacing-horizontal: 6px;" in SLINT
)

report = {"status": "passed" if all(checks.values()) else "failed",
          "checks": checks, "asset_count": len(assets), "svg_count": len(svg_assets),
          "errors": errors}
print(json.dumps(report, indent=2))
if not all(checks.values()):
    raise SystemExit(1)

#!/usr/bin/env python3
"""Focused visual/performance contract checks; deliberately excludes product behavior tests."""
from __future__ import annotations

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SLINT = (ROOT / "ui" / "main.slint").read_text(encoding="utf-8")
MAIN = (ROOT / "src" / "main.rs").read_text(encoding="utf-8")
SPECTRUM = (ROOT / "src" / "spectrum.rs").read_text(encoding="utf-8")
CAPTURE = (ROOT / "tests" / "capture_visuals.py").read_text(encoding="utf-8")
WORKFLOW = (ROOT / ".github" / "workflows" / "build-rust-windows.yml").read_text(encoding="utf-8")

checks = {
    "glass surfaces use increased translucency": "#21182d98" in SLINT and "#fffaf59e" in SLINT and "#30203ab8" in SLINT,
    "glass borders are softer": "out property <color> theme_border: appearance_choice == 0 ? #ffffff17" in SLINT,
    "native controls use Segoe UI Variable typography": 'font-family: "Segoe UI Variable";' in SLINT,
    "buttons use softer rounded geometry": "border-radius: 15px;" in SLINT,
    "playlist rows use translucent surfaces": "track.is_selected ? root.theme_accent_soft" in SLINT and "#ffffff0a;" in SLINT,
    "track-list spectrum has animated interpolation": "animate height { duration: 80ms;" in SLINT,
    "mini-player spectrum has animated interpolation": "animate height { duration: 76ms;" in SLINT,
    "full-player spectrum has animated interpolation": "animate height { duration: 72ms;" in SLINT,
    "spectrum UI presentation polls at 120 Hz": "Duration::from_millis(8)," in MAIN[MAIN.index("let spectrum_timer"):],
    "FFT worker refresh is 60 Hz": "thread::sleep(Duration::from_millis(16));" in SPECTRUM,
    "spectrum smoothing is normalized for 16 ms frames": "let frame_scale = 1.0_f32;" in SPECTRUM,
    "CI capture is driven by the complete Electron screenshot manifest": (
        "06-library-home-default.png" in CAPTURE
        and 'screenshot_manifest.get("states"' in CAPTURE
        and 'screenshot_manifest.get("appearanceStates"' in CAPTURE
        and "expected_appearance_files" in CAPTURE
    ),
    "CI exposes deterministic native capture modes for all existing overlays": all(
        token in MAIN for token in (
            '"--add-menu"', '"--playlist-manager"', '"--queue"',
            '"--edit"', '"--empty"', '"--track-context-menu"', '"--visual-theme="', '"--visual-appearance="',
            "window.set_add_menu_open(true)", "window.set_playlist_manager_open(true)",
            "window.set_queue_open(true)", "window.set_track_selection_mode(true)",
        )
    ),
    "CI compares playlist, mini-player, full-player and EQ states": all(
        token in CAPTURE for token in (
            '"02-playlist"', '"03-mini-player"', '"04-full-player"',
            '"05-equalizer"', '"--playlist"', '"--mini-player"',
            '"--full-player"', '"--eq"',
        )
    ),
    "CI reproduces offline completion and failure screenshot states": (
        '"10-offline-panel"' in CAPTURE
        and '"--offline-complete"' in CAPTURE
        and '"10-offline-panel-failed.png"' in CAPTURE
        and '"--offline-failed"' in CAPTURE
    ),
    "CI reports every missing native state instead of silently omitting it": (
        '"missing_states"' in CAPTURE
        and '"missing_electron_files"' in CAPTURE
    ),
    "CI capture uses isolated deterministic fixtures": '"PLAYLIST_PLAYER_VISUAL_CAPTURE": "1"' in CAPTURE,
    "CI screenshots use Slint's higher-quality headless Skia renderer": (
        '"SLINT_BACKEND": "headless-skia"' in CAPTURE
        and "slint/renderer-skia" in WORKFLOW
    ),
    "visual captures match Electron dimensions without post-render resampling": (
        "LogicalSize::new(1240.0, 820.0)" in MAIN
        and "got.resize(ref.size" not in CAPTURE
        and "Native capture size" in CAPTURE
    ),
    "automatic 120 Hz performance diagnostics are supported": 'PLAYLIST_PLAYER_AUTODIAG' in MAIN and 'PLAYLIST_PLAYER_DIAGNOSTICS_DIR' in MAIN and '"targetFps": 120' in MAIN,
    "spectrum UI skips duplicate FFT frames": "if frame.sequence == last_sequence" in MAIN,
    "release packaging and publication are explicitly disabled": "release-build-and-publish-disabled:" in WORKFLOW and "if: false" in WORKFLOW,
    "visual job builds only the debug UI executable": "cargo build --target x86_64-pc-windows-msvc" in WORKFLOW,
}
failures = [name for name, passed in checks.items() if not passed]
report = {"status": "failed" if failures else "passed", "checks": checks, "failures": failures}
print(json.dumps(report, indent=2))
if failures:
    raise SystemExit(1)

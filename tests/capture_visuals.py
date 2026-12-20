#!/usr/bin/env python3
"""Capture Slint screens through its embedded MCP server and compare with Electron references.

The capture backend uses Slint headless-skia at the exact Electron viewport size; do not
resample rendered PNGs because interpolation creates false edge and typography artifacts.
The first rollout is report-only: pixel differences are uploaded as CI artifacts while
the Rust UI is still being brought to parity. A threshold must not be enabled until
the fixture data and renderer are stable across Windows runner images.
"""
from __future__ import annotations

import argparse
import base64
import json
import os
import subprocess
import time
import urllib.error
import urllib.request
from pathlib import Path
from typing import Any

from PIL import Image, ImageChops, ImageStat

ROOT = Path(__file__).resolve().parents[1]


def rpc(port: int, method: str, params: dict[str, Any] | None = None,
        session_id: str | None = None, timeout: int = 15) -> tuple[dict[str, Any], str | None]:
    body = json.dumps({"jsonrpc": "2.0", "id": 1, "method": method,
                       "params": params or {}}).encode()
    request = urllib.request.Request(
        f"http://127.0.0.1:{port}/mcp", data=body, method="POST",
        headers={"Content-Type": "application/json",
                 "Accept": "application/json, text/event-stream",
                 **({"Mcp-Session-Id": session_id} if session_id else {})},
    )
    with urllib.request.urlopen(request, timeout=timeout) as response:
        raw = response.read().decode("utf-8")
        session_id = response.headers.get("Mcp-Session-Id", session_id)
    messages = [line[6:] for line in raw.splitlines() if line.startswith("data: ")]
    if messages:
        parsed = [json.loads(line) for line in messages if line.strip()]
        return parsed[-1], session_id
    return json.loads(raw), session_id


def tool(port: int, name: str, arguments: dict[str, Any],
        session_id: str | None, timeout: int = 15) -> tuple[dict[str, Any], str | None]:
    return rpc(port, "tools/call", {"name": name, "arguments": arguments},
               session_id, timeout=timeout)


def decode_text_content(result: dict[str, Any]) -> Any:
    for item in result.get("result", {}).get("content", []):
        if item.get("type") == "text":
            try:
                return json.loads(item["text"])
            except (KeyError, json.JSONDecodeError):
                continue
    return result.get("result", {})


def find_window_handle(value: Any) -> dict[str, str] | None:
    if isinstance(value, dict):
        if "index" in value and "generation" in value:
            return {"index": str(value["index"]), "generation": str(value["generation"])}
        for child in value.values():
            found = find_window_handle(child)
            if found:
                return found
    elif isinstance(value, list):
        for child in value:
            found = find_window_handle(child)
            if found:
                return found
    return None


def notify_initialized(port: int, session_id: str | None) -> None:
    body = json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}).encode()
    request = urllib.request.Request(
        f"http://127.0.0.1:{port}/mcp", data=body, method="POST",
        headers={"Content-Type": "application/json",
                 "Accept": "application/json, text/event-stream",
                 **({"Mcp-Session-Id": session_id} if session_id else {})},
    )
    try:
        with urllib.request.urlopen(request, timeout=10) as response:
            response.read()
    except urllib.error.HTTPError as error:
        if error.code not in (200, 202, 204):
            raise


def wait_for_server(port: int, process: subprocess.Popen[str]) -> str | None:
    deadline = time.monotonic() + 60
    last_error: Exception | None = None
    while time.monotonic() < deadline:
        if process.poll() is not None:
            raise RuntimeError(f"capture app exited early with code {process.returncode}")
        try:
            result, session = rpc(port, "initialize", {
                "protocolVersion": "2024-11-05", "capabilities": {},
                "clientInfo": {"name": "playlist-player-visual-test", "version": "1.0"},
            })
            notify_initialized(port, session)
            return session
        except (OSError, urllib.error.URLError, TimeoutError, json.JSONDecodeError) as error:
            last_error = error
            time.sleep(0.5)
    raise RuntimeError(f"Slint MCP server did not start: {last_error}")


def extract_visual_fixtures(reference: Path, output_dir: Path) -> dict[str, Path]:
    """Reuse the exact Electron artwork so diffs measure layout, not unrelated cover art."""
    # Use the playlist-detail cover, not the library tile: the latter carries
    # a hover play affordance that is not present on the actual hero artwork.
    playlist_reference = reference.parent / "02-playlist-default.png"
    image = Image.open(playlist_reference).convert("RGB")
    # Exact 272×272 cover bounds in the 1240×820 Electron detail screenshot.
    cover_box = (38, 109, 310, 381)
    cover = image.crop(cover_box)
    track_reference = reference.parent / "04-full-player-default.png"
    track_image = Image.open(track_reference).convert("RGB")
    track_cover = track_image.crop((101, 173, 614, 686))
    fixtures: dict[str, Path] = {}
    for name in ("cover_0", "cover_1", "cover_2", "cover_3"):
        path = output_dir / f"fixture-{name}.png"
        cover.save(path)
        fixtures[name] = path
    track_path = output_dir / "fixture-track_cover.png"
    track_cover.save(track_path)
    fixtures["track_cover"] = track_path
    return fixtures


def capture(executable: Path, port: int, arguments: list[str], output: Path,
            fixtures: dict[str, Path], diagnostics_dir: Path | None = None) -> None:
    env = os.environ.copy()
    env.update({"SLINT_BACKEND": "headless-skia", "SLINT_MCP_PORT": str(port),
                "SLINT_EMIT_DEBUG_INFO": "1", "RUST_BACKTRACE": "full",
                "PLAYLIST_PLAYER_VISUAL_CAPTURE": "1"})
    for index in range(4):
        env[f"PLAYLIST_PLAYER_VISUAL_COVER_{index}"] = str(fixtures[f"cover_{index}"])
    env["PLAYLIST_PLAYER_VISUAL_TRACK_COVER"] = str(fixtures["track_cover"])
    if diagnostics_dir is not None:
        diagnostics_dir.mkdir(parents=True, exist_ok=True)
        env["PLAYLIST_PLAYER_AUTODIAG"] = "1"
        env["PLAYLIST_PLAYER_DIAGNOSTICS_DIR"] = str(diagnostics_dir.resolve())
    command = [str(executable), *arguments]
    log_path = output.with_suffix(".process.log")
    stopped_by_capture = False
    with log_path.open("w", encoding="utf-8") as process_log:
        process = subprocess.Popen(command, env=env, stdout=process_log,
                                   stderr=subprocess.STDOUT, text=True)
        try:
            session = wait_for_server(port, process)
            windows_result, session = tool(port, "list_windows", {}, session)
            windows = decode_text_content(windows_result)
            handle = find_window_handle(windows)
            if not handle:
                raise RuntimeError(f"Slint returned no window handle: {windows!r}")
            # Slint's software renderer performs a full frame render and PNG
            # encoding inside this MCP request. On Windows CI this can exceed
            # the short RPC timeout even though the app and MCP server are healthy.
            screenshot_result, session = tool(
                port, "take_screenshot",
                {"windowHandle": handle, "imageMimeType": "image/png"}, session,
                timeout=90,
            )
            image_items = screenshot_result.get("result", {}).get("content", [])
            image_item = next((item for item in image_items
                               if item.get("type") == "image" and item.get("data")), None)
            if not image_item:
                raise RuntimeError(
                    f"Slint screenshot response contains no image: {screenshot_result!r}"
                )
            output.write_bytes(base64.b64decode(image_item["data"]))
            if diagnostics_dir is not None:
                # The MCP screenshot request can occupy the Slint event loop for
                # a long time on the Windows headless backend. Do not measure
                # frame cadence in that same process: its blocked interval would
                # contaminate the performance report with a false near-zero FPS.
                if process.poll() is None:
                    stopped_by_capture = True
                    process.terminate()
                    try:
                        process.wait(timeout=10)
                    except subprocess.TimeoutExpired:
                        process.kill()
                        process.wait(timeout=5)

                for stale_report in diagnostics_dir.glob("performance-*.json"):
                    stale_report.unlink()

                performance_env = env.copy()
                performance_env.pop("SLINT_MCP_PORT", None)
                performance_env["PLAYLIST_PLAYER_AUTODIAG"] = "1"
                performance_log_path = output.with_suffix(".performance.log")
                with performance_log_path.open("w", encoding="utf-8") as performance_log:
                    performance_process = subprocess.Popen(
                        command, env=performance_env, stdout=performance_log,
                        stderr=subprocess.STDOUT, text=True,
                    )
                    try:
                        deadline = time.monotonic() + 45
                        completed_report = None
                        while time.monotonic() < deadline:
                            reports = sorted(diagnostics_dir.glob("performance-*.json"))
                            if reports:
                                candidate = json.loads(
                                    reports[-1].read_text(encoding="utf-8")
                                )
                                if candidate.get("elapsedMs", 0) >= 19_000:
                                    completed_report = candidate
                                    break
                            if performance_process.poll() is not None:
                                raise RuntimeError(
                                    "performance-only app exited before diagnostics completed"
                                )
                            time.sleep(0.25)

                        if completed_report is None:
                            raise RuntimeError(
                                "native 20-second performance diagnostics did not finish "
                                "within 45 seconds"
                            )
                        samples = completed_report.get("frameSamples", 0)
                        if samples < 500:
                            raise RuntimeError(
                                f"native performance diagnostics collected only {samples} "
                                "frame samples; expected at least 500"
                            )
                    finally:
                        if performance_process.poll() is None:
                            performance_process.terminate()
                        try:
                            performance_process.wait(timeout=10)
                        except subprocess.TimeoutExpired:
                            performance_process.kill()
                            performance_process.wait(timeout=5)
        except Exception as error:
            if process.poll() is None:
                process.terminate()
            try:
                process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=5)
            details = log_path.read_text(encoding="utf-8", errors="replace")
            raise RuntimeError(
                f"{error}; capture process diagnostics from {log_path.name}:\\n"
                f"{details[-100000:]}"
            ) from error
        finally:
            if process.poll() is None:
                # Popen.terminate() maps to TerminateProcess on Windows, whose
                # exit code is 1. This is expected after a successful screenshot;
                # do not confuse our own cleanup with an application crash.
                stopped_by_capture = True
                process.terminate()
            try:
                process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=5)
    if process.returncode not in (0, -15) and not stopped_by_capture:
        details = log_path.read_text(encoding="utf-8", errors="replace")
        raise RuntimeError(
            f"capture app exited with code {process.returncode}; "
            f"diagnostics from {log_path.name}:\\n{details[-12000:]}"
        )

def compare(reference: Path, actual: Path, output: Path,
            regions: dict[str, tuple[int, int, int, int]]) -> dict[str, Any]:
    ref = Image.open(reference).convert("RGB")
    got = Image.open(actual).convert("RGB")
    original_size = got.size
    if got.size != ref.size:
        raise ValueError(
            f"Native capture size {got.size} does not match Electron reference {ref.size}; "
            "capture at the target window size instead of resampling screenshots."
        )
    diff = ImageChops.difference(ref, got)
    diff.save(output)
    # Keep both a high-contrast difference image and a 50/50 overlay. The
    # overlay makes positional drift and sizing errors much easier to inspect.
    overlay = Image.blend(ref, got, 0.5)
    overlay.save(output.with_name(f"overlay-{actual.stem}.png"))
    stat = ImageStat.Stat(diff)
    all_pixels = list(diff.convert("L").getdata())
    base_width, base_height = 1360, 900
    scale_x, scale_y = ref.width / base_width, ref.height / base_height
    region_results: dict[str, Any] = {}
    for name, (x, y, width, height) in regions.items():
        x, y = round(x * scale_x), round(y * scale_y)
        width, height = round(width * scale_x), round(height * scale_y)
        ref_crop = ref.crop((x, y, x + width, y + height))
        got_crop = got.crop((x, y, x + width, y + height))
        crop_diff = ImageChops.difference(ref_crop, got_crop)
        crop_diff.save(output.with_name(f"diff-{actual.stem}-{name}.png"))
        crop_stat = ImageStat.Stat(crop_diff)
        pixels = list(crop_diff.convert("L").getdata())
        region_results[name] = {
            "bounds": {"x": x, "y": y, "width": width, "height": height},
            "mae_rgb": round(sum(crop_stat.mean) / 3, 3),
            "changed_pixels_over_24": round(
                sum(value > 24 for value in pixels) * 100 / len(pixels), 2
            ),
        }
    return {
        "reference": str(reference.name),
        "reference_size": list(ref.size),
        "captured_size_before_normalization": list(original_size),
        "mae_rgb": round(sum(stat.mean) / 3, 3),
        "changed_pixels_over_24": round(
            sum(value > 24 for value in all_pixels) * 100 / len(all_pixels), 2
        ),
        "overlay": f"overlay-{actual.stem}.png",
        "difference_image": output.name,
        "regions": region_results,
    }


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--exe", type=Path, required=True)
    parser.add_argument("--baseline-dir", type=Path, required=True)
    parser.add_argument("--output-dir", type=Path, required=True)
    parser.add_argument("--electron-dir", type=Path,
                        help="Directory containing current CI Electron screenshots")
    args = parser.parse_args()
    args.output_dir.mkdir(parents=True, exist_ok=True)

    if args.electron_dir:
        main_reference = args.electron_dir / "06-library-home-default.png"
        manifest_path = args.electron_dir / "manifest.json"
        if not manifest_path.is_file():
            raise FileNotFoundError(f"Missing Electron screenshot manifest: {manifest_path}")
        screenshot_manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    else:
        main_reference = args.baseline_dir / "electron-version.png"
        screenshot_manifest = {
            "states": ["06-library-home"],
            "themes": ["default"],
            "appearances": [],
            "appearanceStates": [],
            "files": [],
            "appearanceFiles": [],
        }
    if not main_reference.is_file():
        raise FileNotFoundError(f"Missing canonical Electron screenshot: {main_reference}")
    fixtures = extract_visual_fixtures(main_reference, args.output_dir)

    # This is intentionally driven by the Electron manifest, not by a
    # hand-maintained five-screen Rust shortlist. Every primary Electron state
    # is captured for all five accents; settings and queue also cover all
    # appearance × accent combinations exactly as the Electron harness does.
    state_arguments = {
        "01-empty": ["--empty"],
        "02-playlist": ["--playlist"],
        "03-mini-player": ["--mini-player"],
        "04-full-player": ["--full-player"],
        "05-equalizer": ["--eq"],
        "06-library-home": [],
        "07-add-menu": ["--add-menu"],
        "08-settings": ["--settings"],
        "10-offline-panel": ["--offline-complete", "--visual-appearance=2"],
        "09-playlist-edit": ["--offline-complete", "--edit", "--visual-appearance=2"],
        "11-track-context-menu": [
            "--offline-complete", "--track-context-menu", "--visual-appearance=2"
        ],
    }
    regions_by_state = {
        "01-empty": {"empty_state": (0, 0, 1360, 900)},
        "02-playlist": {
            "playlist_header": (0, 50, 1360, 260),
            "track_list": (0, 300, 1360, 440),
            "mini_player": (0, 740, 1360, 160),
        },
        "03-mini-player": {
            "playlist_header": (0, 50, 1360, 260),
            "track_list": (0, 300, 1360, 440),
            "mini_player": (0, 740, 1360, 160),
        },
        "04-full-player": {"full_player": (120, 40, 1120, 760)},
        "05-equalizer": {"equalizer": (160, 80, 1040, 720)},
        "06-library-home": {
            "topbar": (0, 0, 1360, 64),
            "playlist_grid": (30, 100, 1200, 400),
            "mini_player": (0, 740, 1360, 160),
        },
        "07-add-menu": {"add_menu": (0, 0, 1360, 900)},
        "08-settings": {"settings_panel": (350, 0, 660, 900)},
        "10-offline-panel": {"offline_panel": (0, 0, 1360, 900)},
        "09-playlist-edit": {"edit_toolbar": (0, 0, 1360, 900)},
        "12-queue": {"queue_panel": (0, 0, 1360, 900)},
    }

    manifest_states = list(screenshot_manifest.get("states", []))
    manifest_appearance_states = list(screenshot_manifest.get("appearanceStates", []))
    expected_files = set(screenshot_manifest.get("files", []))
    expected_appearance_files = set(screenshot_manifest.get("appearanceFiles", []))
    captures: list[tuple[str, Path, list[str], int, dict[str, tuple[int, int, int, int]]]] = []
    report: dict[str, Any] = {
        "mode": "report-only",
        "electron_manifest": str((args.electron_dir / "manifest.json").name),
        "electron_source": screenshot_manifest.get("source"),
        "electron_viewport": screenshot_manifest.get("viewport"),
        "captured_states": [],
        "captured_files": [],
        "missing_states": [],
        "screens": {},
    }
    capture_index = 0
    capture_total = (
        len(manifest_states) * len(screenshot_manifest.get("themes", []))
        + len(manifest_appearance_states)
        * len(screenshot_manifest.get("appearances", []))
        * len(screenshot_manifest.get("themes", []))
        + 2  # offline failure state and native-only playlist manager
    )

    def capture_pair(filename: str, reference: Path, arguments: list[str],
                     regions: dict[str, tuple[int, int, int, int]],
                     diagnostics: bool = False) -> None:
        nonlocal capture_index
        capture_index += 1
        actual = args.output_dir / f"rust-{filename}"
        diagnostics_dir = args.output_dir / "performance" if diagnostics else None
        started = time.monotonic()
        print(f"[{capture_index}/{capture_total}] capturing {filename}", flush=True)
        capture(args.exe.resolve(), 8090 + capture_index, arguments, actual,
                fixtures, diagnostics_dir)
        print(
            f"[{capture_index}/{capture_total}] captured {filename} "
            f"in {time.monotonic() - started:.1f}s",
            flush=True,
        )
        diff = args.output_dir / f"diff-{Path(filename).stem}.png"
        report["screens"][filename] = compare(reference, actual, diff, regions)
        report["captured_files"].append(filename)

    # Primary state × accent matrix.
    for state in manifest_states:
        arguments = state_arguments.get(state)
        if arguments is None:
            report["missing_states"].append({
                "state": state,
                "reason": "The native UI does not yet expose a deterministic capture mode.",
            })
            continue
        report["captured_states"].append(state)
        for theme_index, theme in enumerate(screenshot_manifest.get("themes", [])):
            filename = f"{state}-{theme}.png"
            reference = args.electron_dir / filename
            if not reference.is_file():
                raise FileNotFoundError(f"Missing Electron matrix screenshot: {reference}")
            capture_args = [*arguments, f"--visual-theme={theme_index}"]
            capture_pair(
                filename, reference, capture_args,
                regions_by_state.get(state, {"screen": (0, 0, 1360, 900)}),
                diagnostics=(state == "06-library-home" and theme_index == 0),
            )

    # Electron's two extended appearance matrices are part of the baseline too.
    for state in manifest_appearance_states:
        if state not in ("08-settings", "12-queue"):
            report["missing_states"].append({
                "state": state,
                "reason": "Appearance matrix is not mapped to a native capture mode.",
            })
            continue
        arguments = ["--settings"] if state == "08-settings" else ["--queue"]
        for appearance_index, appearance in enumerate(screenshot_manifest.get("appearances", [])):
            for theme_index, theme in enumerate(screenshot_manifest.get("themes", [])):
                filename = f"{state}-{appearance}-{theme}.png"
                reference = args.electron_dir / filename
                if not reference.is_file():
                    raise FileNotFoundError(f"Missing Electron appearance screenshot: {reference}")
                capture_pair(
                    filename, reference,
                    [*arguments, f"--visual-appearance={appearance_index}",
                     f"--visual-theme={theme_index}"],
                    regions_by_state.get(state, {"screen": (0, 0, 1360, 900)}),
                )

    # The Electron scenario includes a failure-state screenshot outside its
    # accent matrix. Rust now supplies the same two deterministic failed items.
    failed_reference = args.electron_dir / "10-offline-panel-failed.png"
    if not failed_reference.is_file():
        raise FileNotFoundError(f"Missing Electron failure-state screenshot: {failed_reference}")
    if failed_reference.is_file():
        capture_pair(
            "10-offline-panel-failed.png", failed_reference,
            ["--offline-failed", "--visual-theme=0", "--visual-appearance=2"],
            regions_by_state["10-offline-panel"],
        )

    # Additional native-only surfaces are captured for regression review even
    # when Electron has no one-to-one screenshot in its manifest.
    capture_index += 1
    manager_path = args.output_dir / "rust-13-playlist-manager.png"
    manager_started = time.monotonic()
    print(f"[{capture_index}/{capture_total}] capturing 13-playlist-manager", flush=True)
    capture(args.exe.resolve(), 8090 + capture_index, ["--playlist-manager"], manager_path,
            fixtures)
    print(
        f"[{capture_index}/{capture_total}] captured 13-playlist-manager "
        f"in {time.monotonic() - manager_started:.1f}s",
        flush=True,
    )
    report["native_only_states"] = ["13-playlist-manager"]
    report["native_only_files"] = [manager_path.name]

    captured = set(report["captured_files"])
    expected = expected_files | expected_appearance_files | {"10-offline-panel-failed.png"}
    report["coverage"] = {
        "expected_electron_screenshot_files": len(expected),
        "captured_matching_files": len(captured & expected),
        "missing_electron_files": sorted(expected - captured),
        "unexpected_captures": sorted(captured - expected),
        "electron_raw_failure_state": failed_reference.is_file(),
    }
    if report["missing_states"] or report["coverage"]["missing_electron_files"]:
        raise RuntimeError(
            "Rust visual capture is incomplete: "
            + json.dumps({
                "missing_states": report["missing_states"],
                "missing_files": report["coverage"]["missing_electron_files"],
            }, ensure_ascii=False)
        )
    report_path = args.output_dir / "visual-diff-report.json"
    report_path.write_text(json.dumps(report, indent=2), encoding="utf-8")

    # A browsable pair-by-pair gallery makes every comparison inspectable in
    # one place: Electron reference, native Rust capture, 50/50 overlay, diff.
    gallery = [
        "<!doctype html><meta charset='utf-8'><meta name='viewport' content='width=device-width,initial-scale=1'>",
        "<title>Playlist Player — Rust vs Electron visual review</title>",
        """<style>
        :root{color-scheme:dark}body{margin:24px;background:#111018;color:#eee8f2;font:14px/1.5 'Segoe UI',sans-serif}
        h1{font-size:24px;margin:0 0 8px}p{color:#aaa1b2;margin:0 0 24px}
        section{margin:28px 0;padding:16px;background:#1a1722;border:1px solid #ffffff18;border-radius:16px}
        h2{font-size:15px;margin:0 0 12px}.grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(240px,1fr));gap:12px}
        figure{margin:0;min-width:0}img{display:block;width:100%;height:auto;border-radius:9px;background:#09080d}
        figcaption{color:#aaa1b2;font-size:12px;padding:6px 2px}
        .metric{color:#d7c6df;font-variant-numeric:tabular-nums}
        </style>""",
        "<h1>Playlist Player — Rust vs Electron</h1>",
        "<p>Каждое состояние сопоставлено с текущим Electron baseline. Overlay показывает совмещение 50/50, Diff — различия пикселей.</p>",
    ]
    for filename in report["captured_files"]:
        screen = report["screens"][filename]
        stem = Path(filename).stem
        rust_file = f"rust-{filename}"
        overlay_file = f"overlay-{Path(rust_file).stem}.png"
        diff_file = f"diff-{stem}.png"
        metric = (
            f"MAE {screen['mae_rgb']} · pixels Δ>24 "
            f"{screen['changed_pixels_over_24']}%"
        )
        gallery.append(
            f"<section><h2>{filename}</h2><p class='metric'>{metric}</p><div class='grid'>"
            f"<figure><img loading='lazy' src='../../electron-reference/artifacts/electron-reference/{filename}'><figcaption>Electron reference</figcaption></figure>"
            f"<figure><img loading='lazy' src='{rust_file}'><figcaption>Rust native</figcaption></figure>"
            f"<figure><img loading='lazy' src='{overlay_file}'><figcaption>Overlay 50/50</figcaption></figure>"
            f"<figure><img loading='lazy' src='{diff_file}'><figcaption>Pixel diff</figcaption></figure>"
            "</div></section>"
        )
    gallery.append("</body>")
    (args.output_dir / "visual-review.html").write_text(
        "\n".join(gallery), encoding="utf-8"
    )
    print(report_path.read_text(encoding="utf-8"))


if __name__ == "__main__":
    main()

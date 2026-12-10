#!/usr/bin/env python3
"""Turn Slint runtime panics from visual capture into actionable source diagnostics."""
from __future__ import annotations
import argparse
import json
import re
from pathlib import Path
from typing import Any

GENERATED_RE = re.compile(r"at\s+(.+?main\.rs):(\d+)\s*$", re.IGNORECASE)
SOURCE_MARKER_RE = re.compile(r"(?:ui[/\\]main\.slint|main\.slint)\s*[:(]\s*(\d+)", re.IGNORECASE)
PANIC_RE = re.compile(r"panicked at|Recursion detected|stack backtrace", re.IGNORECASE)


def source_context(path: Path, line: int, radius: int = 8) -> dict[str, Any]:
    lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
    start, end = max(1, line - radius), min(len(lines), line + radius)
    return {"path": str(path), "line": line, "excerpt_start": start,
            "excerpt": [f"{number:6}: {lines[number - 1]}" for number in range(start, end + 1)]}


def locate_generated_file(raw_path: str, build_root: Path) -> Path | None:
    direct = Path(raw_path)
    if direct.is_file():
        return direct
    matches = list(build_root.rglob("main.rs"))
    normalized = raw_path.replace("\\", "/").lower()
    # Cargo's on-disk OUT_DIR may flatten the package/hash portion while
    # rustc's embedded source path keeps those as separate path segments.
    package_matches = [
        candidate for candidate in matches
        if candidate.parent.name.lower() == "out"
        and candidate.parent.parent.name.lower().startswith("playlist-player-native")
    ]
    if len(package_matches) == 1:
        return package_matches[0]
    tail = normalized.split("target/")[-1]
    for candidate in matches:
        candidate_normalized = str(candidate).replace("\\", "/").lower()
        if candidate_normalized.endswith(tail):
            return candidate
    if len(package_matches) == 1:
        return package_matches[0]
    return matches[0] if len(matches) == 1 else None


def analyze_log(log_path: Path, build_root: Path, slint_path: Path) -> dict[str, Any]:
    lines = log_path.read_text(encoding="utf-8", errors="replace").splitlines()
    frames: list[dict[str, Any]] = []
    for index, line in enumerate(lines):
        match = GENERATED_RE.search(line)
        if not match:
            continue
        generated_path, generated_line = match.group(1), int(match.group(2))
        generated_file = locate_generated_file(generated_path, build_root)
        frame = {"frame": lines[index - 1].strip() if index else "",
                 "generated_path_from_backtrace": generated_path,
                 "generated_line": generated_line}
        if generated_file:
            frame["generated_context"] = source_context(generated_file, generated_line, 10)
            generated_lines = generated_file.read_text(encoding="utf-8", errors="replace").splitlines()
            low, high = max(0, generated_line - 101), min(len(generated_lines), generated_line + 100)
            markers = []
            for offset in range(low, high):
                marker = SOURCE_MARKER_RE.search(generated_lines[offset])
                if marker:
                    markers.append({"generated_line": offset + 1,
                                    "slint_line": int(marker.group(1)),
                                    "text": generated_lines[offset].strip()})
            frame["nearby_source_markers"] = markers
        frames.append(frame)

    slint_lines = slint_path.read_text(encoding="utf-8", errors="replace").splitlines()
    inventory = [{"line": i + 1, "text": line.strip()}
                 for i, line in enumerate(slint_lines)
                 if re.search(r"\b(?:ScrollView|Flickable|FlexboxLayout)\b", line)]
    panic = [{"line": i + 1, "text": line.strip()}
             for i, line in enumerate(lines) if PANIC_RE.search(line)]
    return {"log": str(log_path), "panic_detected": bool(panic),
            "panic_markers": panic, "generated_frames": frames,
            "slint_layout_inventory": inventory,
            "interpretation": (
                "Generated Rust frames are exact runtime locations. A Slint source line "
                "is reported only when a source marker exists in generated code; no mapping is guessed."
            )}


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--capture-dir", type=Path, required=True)
    parser.add_argument("--build-root", type=Path, required=True)
    parser.add_argument("--slint-source", type=Path, required=True)
    args = parser.parse_args()
    args.capture_dir.mkdir(parents=True, exist_ok=True)
    logs = sorted(args.capture_dir.glob("*.process.log"))
    reports = [analyze_log(log, args.build_root, args.slint_source) for log in logs]
    report = {"schema_version": 1, "logs_scanned": len(logs),
              "panic_detected": any(item["panic_detected"] for item in reports),
              "processes": reports}
    output = args.capture_dir / "slint-panic-diagnostics.json"
    output.write_text(json.dumps(report, indent=2), encoding="utf-8")
    markdown = ["# Slint runtime diagnostics", "",
                f"- Process logs scanned: {len(logs)}",
                f"- Panic detected: {report['panic_detected']}", ""]
    for process in reports:
        markdown += [f"## {Path(process['log']).name}", ""]
        for marker in process["panic_markers"]:
            markdown.append(f"- Log line {marker['line']}: {marker['text']}")
        for frame in process["generated_frames"]:
            markdown += ["", f"### {frame['frame'] or 'Generated Slint frame'}",
                         f"- Generated source: {frame['generated_path_from_backtrace']}:{frame['generated_line']}"]
            for marker in frame.get("nearby_source_markers", []):
                markdown.append(f"- Nearby source marker: ui/main.slint:{marker['slint_line']}")
            context = frame.get("generated_context", {})
            if context:
                markdown += ["", "~~~rust", *context["excerpt"], "~~~"]
        if process["slint_layout_inventory"]:
            markdown += ["", "### Slint scroll/layout declarations"]
            markdown += [f"- ui/main.slint:{item['line']}: {item['text']}"
                         for item in process["slint_layout_inventory"]]
        markdown += ["", process["interpretation"], ""]
    (args.capture_dir / "slint-panic-diagnostics.md").write_text("\n".join(markdown), encoding="utf-8")
    print(json.dumps({"diagnostics_json": str(output),
                      "diagnostics_markdown": str(args.capture_dir / "slint-panic-diagnostics.md"),
                      "logs_scanned": len(logs), "panic_detected": report["panic_detected"],
                      "generated_frames": sum(len(item["generated_frames"]) for item in reports)}, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

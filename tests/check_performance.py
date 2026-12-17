#!/usr/bin/env python3
"""Validate native UI performance diagnostics and compare with the previous CI run."""
from __future__ import annotations

import argparse
import json
import math
import shutil
import sys
from pathlib import Path
from typing import Any


def load(path: Path) -> dict[str, Any]:
    value = json.loads(path.read_text(encoding="utf-8"))
    if value.get("format") != "playlist-player-native-performance":
        raise ValueError(f"Unexpected performance report format: {path}")
    return value


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--report-dir", type=Path, required=True)
    parser.add_argument("--budget", type=Path, required=True)
    parser.add_argument("--baseline", type=Path, required=True)
    args = parser.parse_args()

    reports = sorted(args.report_dir.glob("performance-*.json"))
    if not reports:
        raise SystemExit(f"No native performance report found in {args.report_dir}")
    current = load(reports[-1])
    budget = json.loads(args.budget.read_text(encoding="utf-8"))
    limits = budget["absolute_limits"]
    tolerance = budget["regression_tolerance"]

    def number(key: str) -> float:
        value = current.get(key)
        if not isinstance(value, (int, float)) or not math.isfinite(value):
            raise ValueError(f"Missing or invalid metric: {key}")
        return float(value)

    metrics = {
        "average_fps": number("averageFps"),
        "frame_interval_p95_ms": number("frameIntervalP95Ms"),
        "frame_interval_max_ms": number("frameIntervalMaxMs"),
        "long_frames_over_50ms": number("longFramesOver50Ms"),
        "working_set_mib": number("processWorkingSetBytes") / (1024 * 1024),
        "eq_response_phase_ms": number("eqResponseAndPhaseFourIterationsMs"),
        "fft_32768_ms": number("fft32768ThirtyTwoIterationsMs"),
        "fft_benchmark_iterations": number("fftBenchmarkIterations"),
        "frame_samples": number("frameSamples"),
    }
    failures: list[str] = []
    absolute_checks = [
        (metrics["average_fps"] >= limits["average_fps_min"],
         f"FPS {metrics['average_fps']:.1f} < {limits['average_fps_min']:.1f}"),
        (metrics["frame_interval_p95_ms"] <= limits["frame_interval_p95_ms_max"],
         f"P95 {metrics['frame_interval_p95_ms']:.2f} ms > {limits['frame_interval_p95_ms_max']:.2f} ms"),
        (metrics["frame_interval_max_ms"] <= limits["frame_interval_max_ms_max"],
         f"max frame interval {metrics['frame_interval_max_ms']:.2f} ms > {limits['frame_interval_max_ms_max']:.2f} ms"),
        (metrics["long_frames_over_50ms"] <= limits["long_frames_over_50ms_max"],
         f"long frames {metrics['long_frames_over_50ms']:.0f} > {limits['long_frames_over_50ms_max']}"),
        (metrics["working_set_mib"] <= limits["working_set_mib_max"],
         f"working set {metrics['working_set_mib']:.1f} MiB > {limits['working_set_mib_max']:.1f} MiB"),
        (metrics["eq_response_phase_ms"] <= limits["eq_response_phase_ms_max"],
         f"EQ benchmark {metrics['eq_response_phase_ms']:.2f} ms > {limits['eq_response_phase_ms_max']:.2f} ms"),
        (metrics["fft_32768_ms"] <= limits["fft_32768_ms_max"],
         f"FFT benchmark {metrics['fft_32768_ms']:.2f} ms > {limits['fft_32768_ms_max']:.2f} ms"),
        (metrics["frame_samples"] >= 500, f"Only {metrics['frame_samples']:.0f} frame samples; expected at least 500"),
    ]
    failures.extend(message for passed, message in absolute_checks if not passed)

    comparison: dict[str, Any] = {"available": args.baseline.is_file()}
    if args.baseline.is_file():
        previous = json.loads(args.baseline.read_text(encoding="utf-8"))
        previous_metrics = previous.get("metrics", {})
        if previous_metrics:
            checks = [
                (metrics["average_fps"] >= previous_metrics["average_fps"] *
                 (1.0 - tolerance["average_fps_drop_fraction"]),
                 "average FPS regressed by more than the allowed 12%"),
                (metrics["frame_interval_p95_ms"] <= previous_metrics["frame_interval_p95_ms"] *
                 (1.0 + tolerance["p95_increase_fraction"]),
                 "P95 frame interval regressed by more than the allowed 25%"),
                (metrics["working_set_mib"] <= previous_metrics["working_set_mib"] *
                 (1.0 + tolerance["working_set_increase_fraction"]) +
                 tolerance["working_set_absolute_slack_mib"],
                 "working set increased beyond the allowed regression budget"),
                (metrics["eq_response_phase_ms"] <= previous_metrics["eq_response_phase_ms"] *
                 (1.0 + tolerance["benchmark_increase_fraction"]) + 1.0,
                 "EQ benchmark regressed by more than the allowed 30%"),
            ]
            failures.extend(message for passed, message in checks if not passed)
            previous_iterations = previous.get("fft_benchmark_iterations")
            if previous_iterations == metrics["fft_benchmark_iterations"]:
                fft_passed = metrics["fft_32768_ms"] <= previous_metrics["fft_32768_ms"] * (
                    1.0 + tolerance["benchmark_increase_fraction"]
                ) + 1.0
                if not fft_passed:
                    failures.append("FFT benchmark regressed by more than the allowed 30%")
            else:
                comparison["fft_comparison"] = (
                    "skipped once: benchmark iteration count changed; new baseline will be recorded"
                )
            ]
            failures.extend(message for passed, message in checks if not passed)
            comparison["previous_metrics"] = previous_metrics
    comparison["current_metrics"] = metrics

    result = {
        "schema_version": 1,
        "status": "failed" if failures else "passed",
        "comparison": comparison,
        "failures": failures,
        "source_report": str(reports[-1]),
    }
    output = args.report_dir / "performance-ci-summary.json"
    output.write_text(json.dumps(result, indent=2), encoding="utf-8")
    print(json.dumps(result, indent=2))

    summary_path = Path("performance-summary.md")
    lines = ["## Native Rust performance diagnostics", "",
             f"- Status: **{result['status']}**",
             f"- Target presentation cadence: {current.get('targetFps', 120)} FPS (~{current.get('targetFrameIntervalMs', 8.33):.2f} ms)", 
             f"- Average event-loop FPS: {metrics['average_fps']:.1f}",
             f"- Frame interval P95 / max: {metrics['frame_interval_p95_ms']:.2f} / {metrics['frame_interval_max_ms']:.2f} ms",
             f"- Long frames (>50 ms): {metrics['long_frames_over_50ms']:.0f}",
             f"- Process working set: {metrics['working_set_mib']:.1f} MiB",
             f"- EQ response + phase benchmark: {metrics['eq_response_phase_ms']:.2f} ms",
             f"- FFT 32K benchmark: {metrics['fft_32768_ms']:.2f} ms",
             f"- Previous-run comparison: {'available' if comparison['available'] else 'baseline initialized'}", ""]
    lines += [f"- Regression: {failure}" for failure in failures]
    summary_path.write_text("\n".join(lines), encoding="utf-8")
    if not failures:
        baseline_metrics = dict(metrics)
        baseline_metrics["fft_benchmark_iterations"] = metrics["fft_benchmark_iterations"]
        args.baseline.write_text(json.dumps({"schema_version": 1, "metrics": baseline_metrics}, indent=2),
                                 encoding="utf-8")
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())

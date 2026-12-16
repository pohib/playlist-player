# Testing strategy

The Rust port is expected to evolve visually beyond the Electron reference. Tests must
protect behavior and rendering quality without freezing the current implementation.

## Required CI gates

1. **Rust correctness** — `cargo test --all-targets` runs in the independent
   `rust-validation` job. Unit tests cover domain logic and persistence; Slint
   interaction tests exercise real pointer actions and callbacks.
2. **Static quality** — `cargo fmt --check` and Clippy with warnings denied are
   required. Visual refactors must not bypass these checks.
3. **UI resource integrity** — `tests/visual_quality.py` validates referenced
   resources, SVG parsing, and the availability of visual fixtures. It must not
   assert colors, spacing, component names, literal markup, or exact geometry.
4. **Electron reference integrity** — `tests/style_parity.py` verifies that the
   reference token snapshot still describes the Electron source. It must not
   constrain the native UI to Electron's implementation or prevent improvements.
5. **Visual review** — `tests/capture_visuals.py` captures the complete state
   manifest and uploads pairwise screenshots, overlays, and region diffs. Pixel
   differences are **report-only** while the native design is evolving. They are
   review evidence, not a failing test merely because a visual change was made.
6. **Performance** — the dedicated performance budget remains a gate for FPS,
   frame-time, memory, and DSP regressions. Visual work must not silently trade
   away responsiveness.

## Rules for adding tests

- Test user-visible behavior through callbacks, state transitions, and outcomes.
- Do not assert fixed pixel sizes, positions, colors, fonts, radii, component
  names, or source-code fragments in functional tests.
- Keep stable element IDs for interaction tests; changing an ID is an explicit
  accessibility/test-contract change, not a styling requirement.
- A visual change must not require updating functional tests or Electron design
  tokens. Update screenshot review evidence instead.
- Never solve a failing test by weakening coverage, skipping it, or changing
  its expected behavior without validating the product.
- When Electron itself changes, regenerate its reference screenshots and token
  snapshot from the same Electron commit. Do not update the Electron snapshot
  to accommodate a native Rust design change.

## Acceptance criterion for visual refactors

A visual-only change is acceptable when the Rust app still compiles, all unit and
interaction tests pass unchanged, static checks pass, and the visual artifact
shows the intended appearance. Pixel-level similarity is measured and reviewed,
but native improvements are not treated as regressions by default.

# Visual acceptance and regression checks

[Back to the implementation plan](README.md)

## 1. Measure the same shot

The local, ignored `artifacts/reference-comparison/comparison.png` is a 1116 × 500 contact sheet. Use **Reference** on the left and **Updated simulator** on the right. The middle panel is an older build. The following measurements describe those two crops, not a new build. If the file is absent, use the two images supplied with the brief and register them by the outer glass bounds.

For each screenshot, preserve the native frame. Make a separate comparison crop with the E approximately 390 px high, preserving aspect ratio. Align the top left of the glass to the same point. Use the same color profile and resize filter for every pass. On the sheet, the approximate E origins are (49,55) and (797,57). All rectangles below are absolute sheet coordinates in pixels, measured from the top left as `x,y,width,height`. On new captures, relocate the fruit boxes to equivalent berries using their visual centers.

Measure display luma on encoded 8-bit RGB as `0.2126 R + 0.7152 G + 0.0722 B`. P10, P50 and P90 mean the dark tenth percentile, median and bright ninetieth percentile. These are comparison values, never linear shader inputs.

| Region and statistic | Current | Reference | Proposed first review range | Current / reference rectangles |
| --- | ---: | ---: | --- | --- |
| Left wall P10 / P90 | 153 / 225 | 65 / 224 | 50–95 / 210–240 | `797,97,13,300` / `49,95,13,300` |
| Lower edge P10 / P90 | 79 / 186 | 28 / 185 | 20–50 / 170–205 | `815,428,213,22` / `67,426,213,22` |
| Upper-right corner P90 | 233 | 250 | 243–253 | `1036,57,24,28` / `288,55,24,28` |
| Top blackberry P50 | 9 | 40 | 24–50 | `919,79,44,40` / `136,76,44,40` |
| Middle-tip raspberry P50 | 36 | 63 | 50–80 | `971,235,39,39` / `230,222,39,39` |
| Background in upper gap P50 | 177 | 178 | 172–184 | `937,155,100,47` / `191,155,100,47` |

Treat ranges as review prompts. Reflections, berry poses and the proportion of background in a sample affect the readings. Inspect the crops beside the full image and explain any miss. A lighter cavity, a darker outline painted on the E or a clipped white patch can move a metric in the right direction while spoiling the material.

## 2. Capture and isolate

1. Save a fresh baseline from the working tree before changing shaders. Record the revision and working diff, Exact revision, target, resolution, device, graphics settings, settled time and camera transform. Keep the current iPhone framing. Use a fresh launch for every measured run.
2. Follow [proof.mjs](../../proof.mjs) for the deterministic opening E and preview captures at 1,500 ms. Set a different `GLASS_LETTERS_PROOF_OUT` per run to avoid overwriting the baseline. Compare the same render stage with identical transforms. If physics poses drift, compare material crops and a fixed replay separately.
3. Add development-only views or compile-time switches for opaque fruit without glass, diffuse and transmission, specular, local visibility, shadow channels, floor reflection, glass displacement and rejected samples, dry glass and final color. Select uniform debug modes per draw. Keep derivatives outside divergent branches and remove debug output from release builds.
4. Save matched before and after crops of the top-right corner, left wall and drops, inner elbows, crossbar fruit, lower front reflection and floor. Keep the entire screen beside them to catch changes in hierarchy or clipping. Record a short orbit and shake sequence at native size.

## 3. Exercise the moving scene

| Scenario | Reject the change if any of these appear |
| --- | --- |
| E at rest and after reset | Missing or drifting dew, flicker, a floating base, cut-off highlights, glass gaps, a bright floor that overwhelms the fruit. |
| Slow left and right orbit, side, rear and elevated views | Glued-on white spots, doubled fruit, mirrored holes, detached drops, bands that vanish abruptly or a floor reflection that slides off the base. |
| Tap top arm, tap open gap, shake and settle | Wrong hit result, stuck shadows, fruit halos, light leaking through a neighbor, discontinuous color jumps or fruit crossing the wall. |
| BERRY preview, both orbit limits, switch back twice | Identical decoration repeated on every letter, lost counters in B or R, seams between atlas regions, stale textures or excessive sparkle at small sizes. |
| Different portrait resolutions and web smoke test | Changed apparent wall thickness, unstable grain, sampler errors, shader compilation errors or overlays changing color. |

## 4. Add tests for the rendering changes

Keep the [simulation tests](../../logic/tests/simulation.rs) for cavity geometry, shake containment, replay, independent R glyphs and seeded taps. Their containment check uses fruit centers. It cannot catch a newly enlarged drupelet protruding through the wall.

- **Fruit envelope** — Generate both meshes twice and compare their buffers. Check finite positions, unit normals, valid indices and maximum radius against the approved envelope. Apply the E's existing 1.06 visual scale and the preview's 1.0 scale in the check. Inspect extreme poses against the cavity at reset and after a shake.
- **Local lighting** — Exercise one isolated berry, two touching berries, a separated pair and the same scene with reversed instance order. Check that the isolated fruit has no self-shadow from its neighbor data, the facing sides of the touching pair darken, and the effect disappears smoothly with separation.
- **Projection** — Project the extrema of each glyph at base and full height through the chosen light direction. Check the filter footprint fits the atlas or fades safely at its bounds for E and BERRY. Render the shadow and reflection partitions in contrasting debug colors and verify no cross-sampling at the seam.
- **Optics** — Place a debug contrast grid behind an empty glyph and then add one moving berry. Compare direct and refracted views. Straight lines should stay nearly straight through the center, turn smoothly at the bevel and recover at the silhouette. No color from a foreground occluder may be pulled into the wall.

## 5. Build and performance gates for implementation

Use the project's pinned Bun and Rust toolchain. This workspace provides `source ../../work/toolchain/env.sh`. Other checkouts should follow the [project setup](../../README.md). Run from the project root.

```sh
bun exact.mjs test-rust
bun exact.mjs contract build app.contract --json
bun exact.mjs test web
bun exact.mjs ios --run
bun exact.mjs test ios
GLASS_LETTERS_PROOF_OUT=artifacts/visual/after bun proof.mjs
```

Use a portrait simulator with the app freshly launched for the proof. Repeat the last capture with a separate output directory for each milestone. Require an empty Contract diagnostic list and successful tap, gap, orbit, sound, mute, reset and five-glyph assertions. If the pinned SDK reports a lockfile problem, record the affected command separately from visual results. Keep existing proof pins until the change is intentionally reviewed.

Profile on a physical iPhone, recording model, OS, refresh target and thermal state. Warm up for 10 seconds, then collect three 30-second traces per build for stationary E, moving E and BERRY. Compare median and p95 CPU and GPU frame times, dropped frames, texture memory, draw calls, uploads and atlas redraws. Include offscreen work in GPU captures because `Passes::compute` counts those draws in a temporary counter.

Proposed budget is p95 within the selected frame interval (16.7 ms at 60 Hz) and within 10% of baseline. If the baseline already misses the interval, report that gap and require no further regression. A still scene should reuse its atlas and instance buffers. Verify memory stabilizes over repeated scene switches. If over budget, first reduce small-preview grain, optional sampling taps and bloom. Preserve contact, occlusion and depth rejection. Re-run the captures after each tradeoff.

## 6. Completion record

For each milestone, attach the full frames, crops, measured values, device timings and test results. Label each check passed, failed or unverified. Close the rendering work only after the static comparison, moving review and interaction tests agree. A simulator-only result leaves physical-device performance unverified.

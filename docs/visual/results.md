# Studio rendering results

The [implementation plan](README.md) was tested on an iPhone 18 Pro simulator with a 402 × 778 point canvas. The opening camera and simulation were preserved. The workspace began with changes on top of `dfa209b`, using Exact `0a871189`. The local `artifacts/visual/` directory holds the baseline diff, simulator frames, camera poses, build logs and a self-contained `comparison.html`. This directory is ignored by Git.

## Appearance

The shared rig lights both species and the glass. Fruit uses local, per-glyph shading from interpolated poses. The renderer measures clearance against the cached cavity profile and caps, approximating the inner fillet. The glass uses screen-space refraction, a secondary color sample, Fresnel reflections and mesh drops along the left wall. The shadow atlas now feeds a separate 256 × 256 RGBA8 prefilter when poses change. Contact and caustic-like streaks still use the original sharp masks.

| Opening view | Before | Updated | Reference | Simulator sample x, y, w, h |
| --- | ---: | ---: | ---: | --- |
| Left wall P10 / P90 | 142 / 228 | 78 / 220 | 65 / 224 | 49, 198, 15, 334 |
| Base P10 / P90 | 19 / 196 | 38 / 210 | 28 / 185 | 69, 567, 237, 25 |
| Upper-right corner P90 | 209 | 247 | 250 | 315, 154, 27, 31 |
| Top blackberry P50 | 9 | 38 | 40 | 185, 178, 49, 45 |
| Middle-tip raspberry P50 | 36 | 65 | 63 | 243, 352, 43, 43 |
| Upper gap P50 | 177 | 176 | 178 | 205, 263, 111, 52 |

These are display luma percentiles from the fresh native captures. The [planning measurements](verification.md) used resized contact-sheet regions, so values differ slightly. The base P90 is five levels above the proposed review range. Its bright return remains visible alongside the dark teal foot. Screen-space glass cannot reconstruct hidden fruit, and the short floor reflection fades at side angles. The poster has denser fruit packing and more irregular optical detail.

## Verification

- The generated Cargo workspace passed six logic and three render tests. A separate GPU run compiled all six studio pipelines at one and four samples on Metal.
- Both Contract tests passed on iOS and in installed Chrome. The Contract compiler returned an empty diagnostic list.
- The eight assertions in `proof.mjs` passed. The script now records the opening view, orbit, shake, reset, BERRY preview and pose data. Set `GLASS_LETTERS_PROOF_OUT` to keep runs separate.
- Exact's `test-rust` and cross-host `prove` stopped at the SDK's locked art bake. No SDK lock or proof pins were changed. Physical-device frame time, thermal behavior and memory limits remain unverified.

Reproduce the Rust checks after generating the workspace with `bun exact.mjs shells`.

```sh
cd .shells
cargo test --offline --profile host-dev -p glass-letters-logic -p glass-letters-render
cargo test --offline --profile host-dev -p glass-letters-render studio_pipelines_compile_on_device -- --ignored
```

For isolated visual checks, the compile-time `REVIEW` constant in [studio.wgsl](../../render/shaders/studio.wgsl) selects the opaque pass, pigment, wet reflections, local visibility, shadow channels, floor reflection, glass displacement or dry glass. Leave it at zero for normal builds.

# Glass Letters visual implementation plan

[Implementation results and test coverage](results.md)

**Goal** — At the opening iPhone view, the E should read as a heavy, wet crystal vessel enclosing fresh berries. A bright upper-right glint draws the eye. Dark and silver edges, fruit visible through the front face and a narrow contact shadow establish depth. These cues must survive tapping, shaking, resetting, orbiting and switching to BERRY.

**Scope** — This is a specification for the next rendering pass. Preserve the current glyph outline, opening camera, interactive physics, audio, controls and preview. Use the supplied second image as art direction for the sculpture and studio only. Ignore the poster lettering, phone frame and interface when comparing images. Keep all fruit live. No baked reference overlays or screen-fixed highlights.

## What to fix first

The left rim already reaches nearly the same bright values as the reference. Its dark reflections are much too light. The backdrop inside the upper gap is already close. Increasing global exposure would wash out both. First restore the reflected dark shapes and light the fruit locally. Then adjust the floor, moisture and peak highlights.

| Work order | Change | Approval check before continuing |
| --- | --- | --- |
| 0 | [Capture the baseline and isolate each pass](verification.md) | Reproduce the current opening E and BERRY. Save camera, pose, crop, timing and build details. |
| 1 | [Shared lighting and color](#shared-lighting-and-color) | One coherent upper-right source, visible warm and cool fill, deep reflection bands, stable background. |
| 2A | [Blackberries and raspberries](fruit.md) | Readable blackberry seams, burgundy cup interiors, luminous berry edges and varied wet highlights in the opaque pass. |
| 2B | [Shadows, caustics, reflection and backdrop](floor.md) | Continuous soft shadow and sharp base contact. No visible atlas boundaries or repeated silhouettes. |
| 3 | [Glass optics and condensation](glass.md) | Fruit bends at bevels and remains legible through the face. The base has thickness and the droplets stay attached during orbit. |
| 4 | [Highlight finish](#highlight-finish) and [full review](verification.md) | Glints bloom locally, the image stays clear in motion and the agreed device budget holds. |

Steps 2A and 2B can proceed independently after lighting is fixed. Integrate their opaque image before tuning glass transmission. Within step 3 approve the dry vessel before adding moisture. Keep a capture at each boundary so a change in one material can be traced.

## Shared lighting and color

### L1. Establish one studio rig

The current [studio shader](../../render/shaders/studio.wgsl) defines three light directions, separate card dimensions in `berry_fs` and `studio_reflection`, and additional windows and lamps in `glass_fs`. Consolidate each physical source into one world-space direction, linear RGB radiance, angular size and edge softness. Keep WGSL constants for a fixed rig. If a direction becomes adjustable, update the shadow projection and invalidate the cached atlas on changes.

| Source | Implementation | Intended cue |
| --- | --- | --- |
| White key | Start from normalized `KEY` above, right and behind the E. Combine a broad luminous rectangle with a much smaller hot core. Derive shadow direction from the same vector. | Upper and right berry rims, crystal corner glint, shadow to the left and slightly forward. |
| Cool fill | Keep `FILL` above the front left. Use a tall soft cyan-white card. Start diffuse illumination near one-third of key strength. | Blue-violet reflections on the spine and readable detail on shaded fruit. |
| Warm front light | Treat the current positive-Y `BOUNCE` as a high front softbox. Widen it, tint gently rose and start near one-quarter of key strength. | Round the front-facing segments with broad reflections instead of uniform dots. |
| Floor bounce | Evaluate a low-frequency pink-violet term from downward-facing normals, height above the floor and local visibility. Fade with height. | Color under the fruit, in cup walls and along the lower glass. |
| Dark studio panels | Place narrow low-radiance navy panels next to the illuminated strips in reflected direction space. Leave bright gaps between panels. | Dark-to-light transitions on the left wall, top lip, inside corners and base. |

1. Share card coordinates and colors across both materials. Use the direct light direction for diffuse and transmission, the reflected view vector for specular, and the surface roughness to widen and lower the specular peak. Avoid adding the same highlight twice.
2. Keep the environment fixed in world space. During orbit the reflections must travel across the surface. Keep material detail in object space. Use the actual view vector for Fresnel and reflection direction.
3. Tune the key using the floor projection and the backlit raspberry at the middle tip. If the shadow reaches too far forward, reduce the magnitude of the negative Z component relative to X and re-normalize. Recheck the atlas bounds and the rim light together. Perspective affects the apparent slope.
4. Tune the fill with the top blackberry, then the warm card with the raspberry cup. Use occlusion to preserve deep seams. The darkest gaps should remain distinctly darker than the lit skin. Evaluate the opaque pass alone, then through the glass.

### L2. Preserve dynamic range

Keep shading and scene-copy compositing in linear color. Check the actual target format on each host. Preserve above-white values where the target supports them. [Game setup](../../logic/src/game.rs) currently inherits Exact's ACES output curve and explicitly disables bloom. Retain one output transform and one sRGB conversion. Hold exposure fixed until the backdrop, fruit midtones and rim contrast pass review. Adjust the card responsible for a clipped area before changing exposure.

### Highlight finish

1. Place the strongest glint where the key or a high window reflects from the upper-right bevel. Use the existing corner cue as a limited preference gated by surface orientation and view. Reduce the fixed `focal_glint` and `sparkle` terms as the reflection turns away. Use weaker secondary glints on the inner elbow and base.
2. With the dry and wet materials approved, compare bloom off against Exact `Bloom` with initial linear peak threshold 1.6, intensity 0.06 and radius 1.2 source texels. These are tuning trials. Confirm the surface pass reaches the bright pass. Raise the threshold if the floor or berry field glows.
3. Keep a pinpoint white core with a warm, short halo. At a 390 px E height, aim for a core a few pixels wide and a halo that fades within roughly 12 px. If a star is needed, limit its faint tapered rays to that same reflection. Inspect at native scale and in the smaller preview.
4. If full-scene bloom is expensive or misses glass, keep bloom disabled and soften the specular lobe locally on glass. This fallback ends at the silhouette. Record that limitation when reviewing the reference halo.

## Shared data and pass dependencies

| Producer | Consumer | Agreement |
| --- | --- | --- |
| `Scene::extract` | Fruit shading and shadow casters | Use one render pose for each berry, including interpolation, orientation and visual radius. Preserve the existing kind and variation fields. |
| `shadow_vs` / `shadow_fs` | `floor_fs` | Store glass coverage, fruit coverage, contact proximity and optional high-caster coverage in RGBA. No channel contains a depth map. |
| `reflection_vs` / `reflection_fs` | `floor_reflection` | Keep projected glass coverage and bevel weight in the lower partition. Never filter across its top edge. |
| `opaque` and Exact scene copy | `glass_fs` | Read copied linear color and linear scene depth through existing bindings 2–4. A zero depth sample denotes empty space in the current helper. |
| `surface` | Final image | The glass shader writes a fully composed pixel. Keep output alpha at one. Use the host’s existing tone map and verify its order relative to bloom. |

## Integration rules

- Keep the existing [render order](../../render/src/lib.rs) of cached atlas, opaque floor and fruit, scene copy, then glass. The scene copy contains the opaque image. Never read a glass result recursively. Keep depth rejection for every displaced sample.
- The [GPU layouts](../../render/src/gpu.rs) give fruit only the global group today. Add any per-fruit data explicitly. Keep Rust and WGSL offsets, strides, bindings and generated shader reflection in sync. Check each merged change through the Exact bake. Leave generated hosts untouched.
- Assign one integrator to merge changes to the common WGSL file, Rust resource declarations and atlas channel meanings. Commit each visual change separately from tuning. Keep existing uncommitted project work intact.
- Treat the numerical values in this plan as starting points unless identified as measurements. The reference establishes appearance. Its lens, material and light settings are unknown. Screen-space optics, local color transfer and projected caustics are approximations that must earn their place in moving footage.

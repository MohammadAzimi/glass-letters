# Blackberry and raspberry materials

[Back to the implementation plan](README.md)

## 1. Break up the repeated geometry

[Berry generation](../../render/src/berry.rs) already jitters segment positions and sizes. Each species still shares one mesh. Vary radial and tangential axes independently and rotate each ellipsoid into the local band frame. Compress neighboring faces slightly. Keep the exposed outer lobes round, with smaller, uneven shoulders at the end of each berry. Compute normals from the deformed surface. Keep the blackberry receptacle and the continuous open raspberry cup. Inspect the rim for gaps and inverted faces.

Start with stable per-instance variation in the vertex shader or a small number of deterministic cached mesh variants. Apply identical deformations to the projected shadow. Fit the existing radius envelope, including the E's 1.06 visual multiplier. Avoid perturbing physics. Reduce geometric variation if seams open during rotation.

## 2. Separate skin, seams and cup

The current `detail` value drives both dye and the `flesh` mask in [berry_fs](../../render/shaders/studio.wgsl). Split segment color variation from geometric visibility. Bake attachment-to-tip position into a vertex field to control soft seam darkening and transmission. Give the cup inner wall a continuous lip-to-basin coordinate. Preserve a little colored illumination at the deepest point.

| Material | Unlit pigment and fill | Wet response and transmitted light |
| --- | --- | --- |
| Blackberry | Vary deep indigo, violet and dark burgundy with ripeness. Lift shaded midtones while keeping seam contrast. | Broad cool window reflection with intermittent sharp white glints. Thin edges transmit muted wine. |
| Raspberry | Move uniform red-magenta toward mixed plum and raspberry-purple. Grade the cup from ruby at the lip to deep burgundy at the basin. | Softer rough skin, fewer wet pinpoints and a strong luminous pink edge on the key-facing side. |

Use `micro_skin` in berry-local coordinates to vary roughness and normal response gently. Preserve derivative filtering. Add a low-frequency wetness mask per drupelet, combining a wide reflection with a smaller, clearer coat. Start trial roughness around 0.26–0.42 for blackberries and 0.38–0.55 for raspberries. Map this parameter to card edge width and peak strength. Favor a softer, broader reflection in the preview.

Approximate scattering with wrapped diffuse light and a separate backlit term gated by key visibility, thinness and view. Keep the thick core opaque. Check that the middle-tip raspberry lights up at the outer edge without outlining every segment in neon.

## 3. Add local contact, shadow and color

1. Collect centers, render radii and pigment classes from interpolated poses in `Scene::extract`. Copy the existing slot from the berry spawn loop into `RenderBerry` in [game.rs](../../logic/src/game.rs) and group by that slot. It is currently available only on the private simulation component. For each fruit use a spatial grid to find nearby spheres. Ignore the fruit itself. Accumulate smooth contributions within a few radii and skip recomputation for unchanged poses.
2. Store a directional occlusion vector plus a scalar key visibility and a low-frequency RGB bounce term in aligned per-instance attributes. Pack direction and key visibility in one vec4 and bounce RGB and wall visibility in another. Update `Instance`, the shared vertex layouts in [gpu.rs](../../render/src/gpu.rs), `mesh_vs` and varyings together. Supply neutral values for glass. Estimate the key shadow from positive distance along the key and soft perpendicular overlap. Weight local occlusion by proximity and the receiver normal facing the neighbor. Transfer subtle plum or violet into shaded patches. Preserve ambient fill. For wall proximity, test the distance to the nearest cached cavity triangle in glyph-local space, accelerated with a coarse spatial bin. Subtract the berry radius and smoothly fade over the last quarter-radius. Use this term to soften direct light slightly under the lip while preserving transmission.
3. For close shots, if the aggregate vector erases opposing contacts, pass the nearest two weighted spheres instead and evaluate at the surface. Cross-fade neighbors by distance. No loop over the entire population per pixel. Retain the cheaper approximation for BERRY.

## 4. Control the cost

Build the neighbor grid once per changed pose set and use a stable iteration order. Update world-space visibility only for changed glyphs. Recompute shading in the fragment stage as the camera moves, without uploading new neighbors. If the preview exceeds its profile budget, drop fine grain, cache wall visibility at a coarser spatial resolution and keep the aggregate neighbor model. Check both R slots for isolation.

## Approval

Inspect the opaque fruit first, then the same poses through the dry and wet glass. Follow the [moving tests and crop measurements](verification.md). Reject repeated glints, crushed black cups, unstable highlights or shadows that follow the camera. Tap a touching pair apart and verify local shading relaxes continuously.

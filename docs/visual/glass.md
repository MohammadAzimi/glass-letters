# Glass optics, reflections and condensation

[Back to the implementation plan](README.md)

## 1. Keep wall thickness consistent

The [geometry](../../logic/src/glyph.rs) already includes an outer shell and a reversed cavity. The wall is 0.087 world units with outer and inner bevels of 0.105 and 0.055. Preserve the silhouette and collision geometry. Supply wall thickness from Rust through a shared parameter, replacing the duplicate constant in `glass_fs`. Check the bevel profile in a normals view. If four bevel steps produce visible facets in the reflection, subdivide the visual sweep only.

The surface pass uses depth testing, back-face culling and replacement color. The nearest glass fragment must synthesize both interfaces. Drawing the cavity again with alpha blending would repeat the fruit and wash out the image.

## 2. Make fruit and backdrop bend at the wall

1. Keep the existing air-to-glass ratio 0.658 (index about 1.52). Compute the exit location from the transmitted vector and normal thickness divided by the clamped incident cosine inside the glass. Use a parallel exit normal on the flat face and approximate the turning inner bevel with a second normal derived from the bevel angle. Refract back into air using the reciprocal ratio and an exit normal oriented against the internal ray. If total internal reflection returns a zero vector, use the reflected environment and skip projection. Otherwise intersect the outgoing and direct rays with a common plane at the sampled opaque depth. Cap travel for distant or empty background samples. Reject invalid or grazing intersections. Keep the existing 3.7% viewport cap as a safety limit.
2. Replace the aggressive color-difference veto with a short depth check between the original and displaced samples. Shorten offsets that would pull foreground color into the vessel, cross the screen edge or jump across unrelated silhouettes. Preserve valid high-contrast fruit detail at continuous depth. Use a mid-point fallback before returning to the undisplaced pixel. Validate dispersion samples separately, tapering to zero at depth discontinuities.
3. At a 390 px E height aim for under one pixel of deviation through the center at rest, several pixels of smooth displacement near the bevel. Compare a grid and a moving berry. Reject visible double berries and separated RGB contours.

## 3. Restore dark and bright reflections

Use Schlick Fresnel with the existing normal-incidence value near 0.042. Remove the repeated attenuation of the reflected term at grazing angles. Reflect the shared cards and dark panels, reducing fixed `polished_band` coloring until local normals and view determine the brightest and darkest parts. Filter thin lobes by their pixel footprint. Tint the long path faint cyan, allowing transmitted red-violet fruit to remain saturated.

Add a restrained secondary return by sampling a depth-validated nearby patch of the opaque image along the bevel. Blur and attenuate that color to suggest internal berry reflection. Avoid a recognizable ghost image. Increase optical travel at the foot and pick up the pink floor there. Introduce a broad, faint reflection of a low rectangular card across the bottom row. Modulate by local height and reflected direction so it moves during orbit. Preserve berry seams underneath. Tune the upper-right glint only after these changes.

## 4. Add water at two scales

Keep small beads in `condensation`. Seed by local coordinates, surface side and glyph slot. Pass the slot through the spare glass instance `z.w` and forward it as a flat varying. Vary density, size, stretch and grouping. Use a dome normal for scene displacement, a bright key catchlight and a darker opposing rim. Filter subpixel marks and suppress them in the preview. Avoid mirrored decoration on the rear wall.

For the few hanging beads that break the silhouette, place small tapered meshes at left-edge anchors taken from the outer contour. Draw them in a dedicated instanced batch in `Passes::surface` after the glass, using the existing depth test, a distinct material tag, gravity along world negative Y and a water index near 1.33. Keep them out of hit tests and the projected glass mask. Check contact at the root and use scene depth for occlusion. Where glass lies behind the drop, approximate its color locally because the opaque copy excludes glass. Reduce small beads before losing the distinct hanging silhouettes.

## 5. Bound the screen-space work

Reuse the central scene sample for the flat face. Only spend the extra dispersion and secondary-reflection taps where bevel coverage and projected size justify them. In BERRY, remove dispersion first and keep one validated refracted sample, the primary Fresnel term and selected wet highlights. No scene-color sample can recover a hidden or off-screen object. Fade toward the nearest valid transmission and studio reflection at those boundaries.

## Approval

Inspect the left wall, top arm, both inner elbows, lower stripe and base against the [comparison targets](verification.md). Confirm that moving fruit changes edge color, the glass shape stays legible against empty background and droplets stay attached through an orbit. Inspect both R glyphs for visible pattern repetition.

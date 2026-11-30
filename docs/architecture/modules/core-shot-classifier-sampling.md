# core::shot_classifier::sampling

[Up: module pages](TOC-module-architecture.md)

Detail moved out of `src/core/shot_classifier/sampling.rs` and the `BoolSummedArea` doc in
`src/core/shot_classifier/geometry.rs`. The module table is
[2. Modules: `core::shot_classifier`](../02-modules-shot-classifier.md).

## How the background colour is sampled
* `sample_background_color` averages the colour of a `strip_px`-deep band along one edge.
* It skips every band pixel that has a mask pixel within `safety_px` of it (`mask_is_near`).
* `safety_px` is in original-image pixels: `REFINE_SAFETY_PX` times the scale from the working to
  the original image.
* On a large original, `safety_px` is tens of pixels.
* `mask_is_near` asks `mask_sums` whether any mask pixel lies in the square of `safety_px` around
  the band pixel.
* `mask_sums` is a `geometry::BoolSummedArea`: running totals over the mask, which answer that
  question in four lookups whatever the square's size.
* `mask_sums` covers only the rows a check can reach: the band depth plus `safety_px`.

## The colour distance (`ColorStats::distance_sq`)
Squared Euclidean distance in RGB space: cheap and sufficient for a foreground/background decision.
Swap it for a perceptual distance (e.g. CIEDE2000 in Lab) later if the classifier proves sensitive
to it on hard cases.

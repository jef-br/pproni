# core::shot_classifier::crop_plan and saliency

[Up: module pages](TOC-module-architecture.md)

R2's square (ticket #28). The decision is in [work state 2026-12-02](../../work-state/2026-12-02-r2-saliency-crop.md);
the route that cuts it is [crop_square](core-processor-routes.md).

## Two paths
* `from_mask`: the mask and EIX frame the subject (left+right bled, or all four). The largest square,
  centred on the frame. No saliency.
* `from_saliency`: no usable mask (`mask_too_small`). Saliency places the square.

## saliency.rs
Spectral residual (Hou and Zhang) on a 64 px luma copy of the working picture:

* The mean is taken out, and the picture is mirrored four ways before the transform. Without the mean
  the zero-frequency term swamps the map; without the mirror the picture's borders read as hard edges
  and light up (they did, on 6).
* Log amplitude minus its 3x3 average, back with the original phase, squared, blurred (sigma 3),
  scaled to 1.
* Salient = above `R2_SALIENCY_THRESHOLD_X_MEAN` x the mean. The MSR is the box round those pixels;
  the CoG is their saliency-weighted centre.
* A plain DFT, not an FFT: the mirrored map is at most 128 px a side.

## crop_plan.rs: where the square goes
1. Side = the short side of the frame. Always the largest real square.
2. A touched edge keeps its place: on the long axis the square starts at 0 (or ends at the far edge).
   Otherwise it centres on the CoG, slid only as far as needed to hold the whole MSR when that fits.
3. If it keeps at least 80% of the MSR along the long axis (`R2_LOSS_MAX`): done, real pixels only.
4. Otherwise new canvas on the short axis, up to the MSR's long side, on untouched edges only. Both
   free: split by where the CoG sits across the short axis (the nearer side gets less). One touched:
   the other takes all of it. Each side at most `R2_STRETCH_MAX` of the background band on that side.
5. If the cap stopped it short, the long axis goes where the most salient pixels fit.

`crop_square` fills the new canvas by stretching the background band on each side of the MSR
(`stretch_line`, R1's one stretch function). The MSR itself is copied untouched.

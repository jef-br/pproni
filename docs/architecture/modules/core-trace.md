# core::trace

[Up: module pages](TOC-module-architecture.md)

The per-stage debug trace, on only under the `PPRONI_DEBUG_TAGS` marker: [debug tags](../02-debug-tags.md).

## Stage pictures and their colours

What each stage number in `core::trace::stage` writes as `<stem>  -  <NN>.jpg`.

| NN | Constant | Picture |
|---|---|---|
| 01 | `ORIGINAL` | Preprocessing: the original after EXIF rotation and flattening onto white, saved before the colour-profile conversion |
| 02 | `LETTERBOX` | Preprocessing: the flat-bar check on the original. Emitted for every image |
| 03 | `TRIM` | Preprocessing: the two trims on the colour-balanced working copy. Emitted for every image |
| 10 | `PRIMARY` | Shot classifier: the model input; 11, 12 and 15 follow from it |
| 90 | `R1_PLAN` | Plan view on the original. Emitted for every image |

* **02, the flat-bar check.** A bar along each edge: green = backdrop, orange = flat in another
  colour, magenta = varied. Dimmed = the bars the check would trim. Cyan = the product proxy; the
  bright rest is where texture is measured.
* **03, the trims.** Cyan = trim 1's tight box. Yellow = trim 2's tight box (drawn only when it
  replaced trim 1). Green = the backed-off crop BiRefNet is shown.
* **10 and up, the model.** 10 = model input; +1 = ImageNet-normalised input; +2 = raw logits,
  stretched per image so the lowest becomes black and the highest white; +5 = segmask at the size of
  the model input (the optimiser's crop), before it is pasted back into the full frame.
* **90, the plan view.** Subject box (cyan), R1's planned square (yellow), grey = invented area, and
  semi-transparent edge bars for the gate/verdict: red = touches, orange = gated but cleared. Subject
  and square are optional: a missing verdict or an impossible plan still produce a useful picture.
  The grey padding is exactly what R1 has to invent by stretching; a missing subject skips the cyan
  outline, a missing plan the yellow square and the grey padding.

## Files per image
Into the output image's folder:

* `<stem>  -  <NN>.jpg`: seven per image, always (01, 02, 03, 11, 12, 15, 90). `NN` is fixed per
  stage in `core::trace::stage`. A stage never reached (too small, nothing but backdrop, a model
  error) gets a small grey placeholder, so every image has the same set.
  Every image also leaves `<stem>_segmask.jpg` and an export: with no verdict the segmask is a grey
  placeholder; an image left in INPUT gets a grey `IMG = KO` picture named `<stem>--EIX=____.<ext>`.
  So every image leaves ten files.
* `<stem>  -  log.txt`: one fixed layout for every image, filled from a `trace::Record` (one field
  per slot) and written by `trace::render` when the image is done. Header (file name, sizes,
  colour profile, BGC/FGC), then a block per stage: 01, 02 (letterbox check, trims, levels),
  03 (one-line conclusion: flat or not, bars, second layer), 11/12/15 (model sizes, `EIX`, mask
  coverage and aspect ratio, `Mask_too_small`, and the headcut switch) and 90 (route, bbox,
  canvas, note), then a fixed legend. A slot with no value prints `_`. Numbers marked `xxxx` are
  4 wide, padded on the left; a longer number widens the row. Edge kinds print as `BG`,
  `FlatOther`, `Varied`. After a frame peel or headcut the edge check runs again: block 15 shows
  the re-check's numbers only (`EIX`, coverage, aspect ratio, `Mask_too_small`). The graze test,
  the gate's flags, trim 1's insets, the frame box and verdict and the canvas overhang are not
  logged: `EIX` and block 90's canvas already carry them. Full-res coordinates: `Bbox` (02) and
  block 90. Working-resolution coordinates: `Crop`. A `→ Model error: <text>` row appears under
  block 12 only when the model run really failed. The colour profile reads `sRGB`,
  `<name> → sRGB` or `none, taken as sRGB`.

To add a log slot: a field in `Record`, a line in `render`, and `trace::record(|r| ...)` where the
value is known (the closure runs only while tracing). A test in `core/trace.rs` compares `render`
with `tests/fixtures/log_layout_sample.txt`.

A stage's picture is built by a closure that runs only while tracing, so an overlay costs nothing
in a normal run.

## Stage 90 in detail (`trace_stage_90`, `plan_view`)
* The same drawing code runs on every image; a value that is absent (no bbox, no plan, no overhang)
  is not drawn and shows as `_` in the log.
* The header names the route the classifier chose, which is the route that runs, so the picture and
  the routing decision are read together, not from two separate places.

# core::preprocessor::maria_antonieta

[Up: module pages](TOC-module-architecture.md)

Detail moved out of the `src/core/preprocessor/maria_antonieta.rs` comments. The headcut rules are
[work state 2026-12-03: the headcut epic plan](../../work-state/2026-12-03-headcut-epic-plan.md); the model
and the section size are [work state 2026-10-28: headcuts](../../work-state/2026-10-28-headcuts.md); how
the model is embedded is [5. Single hardened exe](../05-single-exe.md). The module never sees bars or a
frame: `core::run_file` calls it after framing, with the content box (white bars) or the letterbox's keep
box when there is one.

## Public items

* `cut_line(picture, mask, bars) -> Option<u32>`: the first row the cut keeps, or `None` for no cut.
  YuNet looks in a square at the top of the mask box of the picture (working resolution, true colour).
  One face: the cut is at its philtrum. Two or more: a cut only if every face has a philtrum line and
  the highest and lowest lines differ by at most `HEADCUT_SAME_HEIGHT_TOLERANCE` of the picture's
  height; the cut is at their mean. Zero faces: no cut. With `bars` set, the cut also needs `bars_room`
  (the rows kept must reach the share of the mask box's width that `HEADCUT_BARS_MAX_SHORTFALL` leaves).
* `square_frame(width, height, cut_y) -> Rect`: what the cut keeps. Every row below the cut; if that
  height is less than the width, left and right are cropped equally to a square (the odd pixel comes
  off the right).
* `cut_verdict(before, judged, route_of) -> Option<ShotClassification>`: the cut picture is routed with
  its EIX forced to `11x1`, then `1xxx`, then `1x1x` (`x` as judged). The first that `route_of` sends to
  R1 or R2 wins and is the verdict used from then on (routing, R1's pins, the EIX tag, the log). If the
  image had Left and Right touched before the cut, only R2 wins. None: no cut.
* `preflight()`: builds the model's session at startup, so a broken model stops Pproni before any image.

`core::run_file` keeps the cut only if the cut picture is not KO (`check_ko`, `check_mask_ko`). Otherwise
the uncut picture and verdict, moved aside with `std::mem::replace`, go on unchanged, and the log rows
the trial judge wrote are put back.

## YuNet's input and outputs

Verified against `face_detection_yunet_2026may.onnx`:

* Input `input`: `[1, 3, H, W]`, dynamic H and W, float32, **BGR** order, pixels 0–255 (no mean
  subtraction, no std division). The module runs it at a fixed `INPUT_SIZE` square (320) to keep anchor
  counts predictable; 320 is enough resolution for a face that already fills a headcut section. The
  section is already square-ish, so a plain resize suffices.
* 12 outputs grouped as `{cls, obj, bbox, kps}` × strides `{8, 16, 32}`. `cls_*` and `obj_*` are
  already sigmoid-ed in the graph; `bbox_*` and `kps_*` are raw regression tensors.
* One anchor per spatial cell. Final score = `cls[i] * obj[i]`.

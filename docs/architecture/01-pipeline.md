# 1. Pipeline

[Up: table of contents](TOC-architecture.md)

`core::process_file` runs the stages of the [spec](../specs/02-pipeline-overview.md) in order for one image. It is two steps: `core::detect` (everything up to and including the face line) and `core::cut` (the headcut's cut, then colours, route and export).
`app::batch::run` does not call `process_file`; it runs `detect` and `cut` itself, per group of files (see below).
On success the source file is moved to the backup folder (`PPRONI-BACKUP`), on failure it is left in place.

```
detect: load ──▶ preprocess ──▶ KO check ──▶ classify ──▶ framing ──▶ [face line]
cut:    [headcut cut] ──▶ dispatch ──▶ route ──▶ export
```

`detect` returns a `Detected` (the picture after framing, the verdict and mask, the face line as a `Face`). It drops the full-size picture, because a group holds several images at once. `cut` decodes it again with `preprocessor::rebuild_original` and applies the framing peel to it.
A failure in `detect` takes out only that image.

| Stage | Module | In → Out |
|---|---|---|
| **load** | `core::preprocessor::load` | path → `Decoded` (image + ICC profile, EXIF applied) |
| **preprocess** | `core::preprocessor::preprocess` | `Decoded` → `Prepared` (sRGB, alpha flattened, + true-colour working copy + the optimiser's crop); `Err` for an image with nothing but backdrop |
| *KO check* | `core::check_ko`, `core::check_mask_ko` (private, in `detect`; `check_ko` again in `cut` for a kept cut) | source and trimmed image before **classify**, mask box after it → `Err` when too small ([spec §5](../specs/05-routing.md)) |
| **classify** | `core::classify` (private) | `Prepared` → `Option<(ShotClassification, Mask)>` |
| **framing** | `core::framing::decide` (in `detect`) | trims + mask → `Keep`, `Centre` or `Peel`; `Peel` crops the picture, `Centre` sets `Prepared::framing` |
| *face line* | `core::face_line` (private, in `detect`) with `maria_antonieta::cut_line` (only when `Options::enable_headcuts` is `true`) | the picture after framing + mask → the cut line (a row), or none. One face: its philtrum. Zero faces and a free top edge: the no-face [heuristic](modules/core-preprocessor-heuristic.md). On a bars image it sees only the content box (white bars) or the letterbox's keep box |
| *headcut* | `core::headcut` (private, in `cut`) with `maria_antonieta::square_frame` and `cut_verdict` | `Prepared` + verdict + cut line → the picture cut below the philtrum, edges judged again, a forced verdict; or unchanged when no cut is kept. It returns the `ma:` mark (share kept below the cut, `kept_share`) and whether the cut picture is forced to R3, only when the cut is kept |
| **dispatch** | `core::shot_classifier::route::decide` | `Prepared` + verdict → `Decision` (the route) |
| **route** | `core::shot_classifier::route::send` | `Prepared` + verdict + route → `RgbImage` |
| **export** | `core::exporter::export` | `RgbImage` (+ optional `ShotInputs`) + optional `mark` → size envelope → JPEG on disk (with the `ma:` comment segment when a mark is given), source moved to `PPRONI-BACKUP` |

`classify` carries the segmentation `Mask` out with the verdict; the exporter needs it for the
[debug tags](02-debug-tags.md).

## The batch

`app::batch::run` groups the files by name (`app::groups::groups`, key rule in [app](modules/app.md)) and runs the groups in parallel with `rayon`.
Inside a group one thread runs `detect` on every member, then `cut` on every member that detected, in name order.
Each image has its own `trace::Session`, so several images share a thread without sharing debug state.
A member that fails in `detect` or in `cut` is reported when it fails; the other members go on.

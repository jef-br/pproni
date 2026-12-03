# 1. Pipeline

[Up: table of contents](TOC-architecture.md)

`core::process_file` runs the stages of the [spec](../specs/02-pipeline-overview.md) in order. `app::batch::run` fans this over every image in the input folder and its subfolders one level down,
with `rayon`; on success the source file is moved to the backup folder (`PPRONI-BACKUP`),
on failure it is left in place.

```
load ──▶ preprocess ──▶ classify ──▶ framing ──▶ [headcut] ──▶ dispatch ──▶ route ──▶ export
```

| Stage | Module | In → Out |
|---|---|---|
| **load** | `core::preprocessor::load` | path → `Decoded` (image + ICC profile, EXIF applied) |
| **preprocess** | `core::preprocessor::preprocess` | `Decoded` → `Prepared` (sRGB, alpha flattened, + true-colour working copy + the optimiser's crop); `Err` for an image with nothing but backdrop |
| *KO check* | `core::check_ko` (private, in `process_file`) | source and trimmed image before **classify**, mask box after it → `Err` when too small ([spec §5](../specs/05-routing.md)) |
| **classify** | `core::classify` (private) | `Prepared` → `Option<(ShotClassification, Mask)>` |
| **framing** | `core::framing::decide` (in `process_file`) | trims + mask → `Keep`, `Centre` or `Peel`; `Peel` crops the picture, `Centre` sets `Prepared::framing` |
| *headcut* | `core::headcut` (private, in `process_file`) with `core::preprocessor::maria_antonieta` (only when `Options::enable_headcuts` is `true`) | `Prepared` + verdict, after framing → the same cut below the philtrum (`cut_line`, `square_frame`) with edges judged again and a forced verdict (`cut_verdict`), or unchanged when no cut is kept. It returns the `ma:` mark (share kept below the cut, `kept_share`) only when the cut is kept |
| **dispatch** | `core::shot_classifier::route::decide` | `Prepared` + verdict → `Decision` (the route) |
| **route** | `core::shot_classifier::route::send` | `Prepared` + verdict + route → `RgbImage` |
| **export** | `core::exporter::export` | `RgbImage` (+ optional `ShotInputs`) + optional `mark` → size envelope → JPEG on disk (with the `ma:` comment segment when a mark is given), source moved to `PPRONI-BACKUP` |

`classify` carries the segmentation `Mask` out with the verdict; the exporter needs it for the
[debug tags](02-debug-tags.md).

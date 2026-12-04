# core::exporter

[Up: module pages](TOC-module-architecture.md)

The last pipeline stage: size envelope, JPEG save, original moved to the backup folder. Public
surface: [module map](../02-modules-core.md). File names and segmask under the debug marker:
[debug tags](../02-debug-tags.md).

## mod.rs

* **Save, then move.** Every route ends in `export`, so the output size envelope is applied here,
  in one place, and no route can bypass it. The original is moved out of `PPRONI-INPUT` into
  `PPRONI-BACKUP` only after a successful save, so a write failure leaves the source untouched for
  a retry. Originals are never lost: they are moved, or copied to `PPRONI-BACKUP` and then removed from `PPRONI-INPUT` when a move is not possible. They keep their original name and extension under `PPRONI-BACKUP`,  in the same subfolder layout the output uses.
* The debug marker (why a file, the segmask, a run of all `EIX=____`): [debug tags](../02-debug-tags.md).

* `export` takes a last argument `mark: Option<f32>`. It passes the mark to `save_jpeg_marked`, so the picture carries it.
* The real export carries the mark, on the plain path and on the `PPRONI_DEBUG_TAGS` path. Trace pictures and the segmask never carry it.

## save.rs

* **The mark is a JPEG comment segment.** `save_jpeg_marked(img, path, quality, mark)` writes the JPEG. With a mark it inserts a comment segment `ma:<v>` right after the first two bytes (SOI, the start-of-image marker). Any JPEG reader skips a comment, so the picture looks the same. The segment comes before the JFIF header segment; a strict JPEG reader may warn about that order.
* The decimals of `<v>` come from `MARK_DECIMALS` in `src/core/config.rs`.
* `save_jpeg_srgb` calls `save_jpeg_marked` with no mark, so it writes no segment.
* `read_mark(bytes) -> Option<f32>` reads the first `ma:` segment from JPEG bytes. `read_mark_file(path)` does the same for a file.
* The value is the share of the picture, after framing, that the headcut keeps below the cut. `core::headcut` in `src/core/mod.rs` returns it (as `kept_share`) only when the cut is kept; `core::cut` passes it to `export`. [Plan](../../work-state/2026-12-03-headcut-epic-plan.md).

## resize.rs

The envelope itself (`MIN_SIZE` to `MAX_SIZE` on the longest side, 800 to 2000 px) is [spec §1](../../specs/01-principles.md). It is set in `src/core/config.rs`; `to_envelope` applies them."

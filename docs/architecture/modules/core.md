# core

[Up: module pages](TOC-module-architecture.md)

Detail moved out of the comments of the top-level `src/core/` files. The module table is
[2. Modules: `core`](../02-modules-core.md); the stages are [1. Pipeline](../01-pipeline.md).

## mod.rs

### Why the per-image work is two steps
* `detect` and `cut` exist so that `app::batch` can detect every image of a group before it cuts any, which #42 needs: a group's cuts are compared.
* `detect` holds everything that needs only the one image: decode, mask, EIX, the KO checks, framing and the face line. A KO in `detect` takes out only that image.
* `cut` holds everything that may need the group: the headcut's cut, colours, route and export.
* `process_file` is `detect` then `cut` for one image; the batch does not call it.

### What `Detected` carries
* `prep`: the picture after framing, both resolutions. Its `original` is empty, because `detect` drops the full-size picture to hold a group's memory near one image's.
* `peeled`: the crop the framing peel made of `original`, in the coordinates of the picture as decoded, or `None`. `cut` decodes the picture again (`preprocessor::rebuild_original`) and applies it.
* `classified`: the verdict and mask, or `None` for a model error (R3).
* `face`: a `Face` (the content box `maria_antonieta` sees, whether the image has bars, the cut line), or `None` when headcuts are off or there is no verdict.

### The headcut step
* `headcut` (private, in `cut`) turns the cut line into the cut: `square_frame` gives what is kept, `peel` crops, `judge` judges the edges again, `cut_verdict` picks the verdict.
* The uncut picture and verdict are moved aside with `std::mem::replace`, never copied, and come back when no verdict keeps the cut.
* A kept cut goes through `check_ko` and `check_mask_ko`; a failure there fails the whole image, which stays in INPUT.
* When the cut is kept, `headcut` returns the mark (`kept_share`) and whether the cut picture is forced to R3 (`to_r3`).
* `cut` forces `Route::Fallback` for `to_r3`; the routes know nothing of headcuts.

## options.rs

### How `Options` travels
The frontend builds one `Options` before the batch starts and passes it to `core::process_file`.
Only `detect` reads it, to decide on headcuts. It also passes it on to `preprocessor::prepare`,
which does not use it. Nothing changes it after that.

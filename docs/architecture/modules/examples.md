# examples

[Up: module pages](TOC-module-architecture.md)

The dev harnesses in `examples/`: `run_dir` (batch-runs the shot classifier), `inspect_birefnet` (prints a model's tensors) and
`calibrate_heuristic` (below). None ships in the exe.

## calibrate_heuristic
* Run: `cargo run --release --example calibrate_heuristic -- <image folder>`. It starts the runtime as the exe does (`core::preflight`).
* For every image where YuNet finds exactly one face it prints one CSV row: `file,yunet_cut_row,heuristic,height`.
* Both cut rows are on the picture after framing, the box `core::detect` hands the headcut; `height` is that picture's height.
* `heuristic` is its cut row or `no cut: <check>`. It runs whatever the top edge says, so every one-face image gets a row.
* Images with no face or several faces are skipped.
* Use: set the `HEURISTIC_*` values by hand against YuNet's lines. It never runs in the shipped exe.

## run_dir: files written
For every input, into `<output_dir>`:

```
<stem>--EIX=<trbl>[--BGC=<hex>][--FGC=<hex>].<ext>
        step 0: the input image, copied verbatim, renamed with the shot code derived so far
<stem>___3-class_10_SEGMASK.png
        step 1: BiRefNet foreground mask, full frame
<stem>___3-class_20_REFINE.png
        step 2: white canvas the size of the segmask, with each gated edge's refined region
        pasted back where it sits in the frame (only if an edge was gated)
```

Plus `zzz_results.json` (named to sort last) for a folder run, or `<stem>_results.json` for a
single-file run. Snapshot names (`<stem>___<moduleindex>_<substep>_<TAG>.png`) follow the
[run_dir tag protocol](../../diagrams/run-dir-tag-protocol.md): sorting them alphabetically
reproduces pipeline order, and the flat output keeps each image's files together.

* run_dir skips the preprocessor: the model sees the opened file as it is.
* That file serves as both the working and the original image.
* The gate band is a fixed 20 pixels.

## run_dir: the shot code
Partial: the BG type comes later.

* **EIX** — the edge verdict: [spec: EIX](../../specs/03-eix.md). A `mask_too_small` flag
  (the mask is too small to be a subject, often a close-up where the product fills the picture
  and the model reads it as background) is reported separately
  (console/JSON) and never overrides it.
* **BGC** — background colour: dominant colour of the inverse BiRefNet mask, emitted only when it
  covers at least `BGC_PRESENCE` of that region (`src/core/exporter/colors.rs`, 0.9 at the time
  of writing).
* **FGC** — foreground colour: weighted-median colour of the largest colour blob inside the mask.
  Omitted if the subject is too small to sample.
* `--` separates the stem from the tags; `=` stands in for the spec's `:` (a colon is illegal in
  Windows filenames).

The EIX bits come from `pproni::core::shot_classifier::shotcode`, the colours from
`pproni::core::exporter::colors` — the same code the pipeline exporter uses for its
`PPRONI_DEBUG_TAGS` output ([debug tags](../02-debug-tags.md)).

## Both: they use the exe's own runtime
Both harnesses get the ONNX Runtime from `core::runtime::onnxruntime_dylib()`, the call the exe
makes: the embedded DirectML build, unpacked to a per-user cache folder (see
[5. Single hardened exe](../05-single-exe.md)). So a run here uses the same runtime and the same
graphics card, else the CPU, as the shipped exe, and no loose `onnxruntime.dll` is needed in the
repo.

* `ORT_DYLIB_PATH` sets the runtime when it names a file that exists, for the harnesses and the exe
  alike.
* That path is used as written: a relative path is read from the current folder.
* Without it, the unpacked copy is loaded by its full path, so Windows never picks up System32's
  own, older `onnxruntime.dll`.

`inspect_birefnet` reads a model *file*; its default is the file `birefnet.rs` embeds
(`models/birefnet_512_nodeform_op19.onnx`). Change both together.

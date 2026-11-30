# core::shot_classifier

[Up: module pages](TOC-module-architecture.md)

Detail moved out of the small files in `src/core/shot_classifier/`: `mod.rs`, `gate.rs`
and `gpu_adapters.rs`. The two passes are [spec §3.1](../../specs/03-shot-classifier.md);
the module table is [2. Modules: `core::shot_classifier`](../02-modules-shot-classifier.md).

## mod.rs: how the classifier is wired
* `segmentation::SegmentationModel` hides the BiRefNet call behind one method, so `CroppedModel`
  can wrap it and tests can use a stand-in model. Gate and refine never see the model: they read
  only the `Mask`.
* `core::classify` (`super::classify`) shows the real BiRefNet only the optimiser's crop, through
  `CroppedModel`, which pastes the mask back into the full working frame. `core::judge` then feeds
  `classify_instance` the mask and the preprocessor's two resolutions.
* Last, `route` reads the verdict, picks the route and sends the image to it.
* `plan` is the square R1 is told to cut, which the choice of route depends on.
* Pass 1 (`gate`) keeps pass 2 off the common case: a subject nowhere near an edge.

## gate.rs: pass 1
What pass 1 does and why a hit is not a verdict: [spec §3.1](../../specs/03-shot-classifier.md).
Scanning only the border band is what keeps it fast across a batch.

## gpu_adapters.rs: which graphics card is best
DirectML addresses a card by its position in DXGI's adapter list, so an `Adapter`'s `device_id` is
simply that position. "Best" means most dedicated video memory: a real card (NVIDIA, AMD) carries
gigabytes of its own, a shared-memory chip (Intel Iris) has little of its own and borrows system
RAM. The software adapter ("Microsoft Basic Render Driver") is left out: it is the CPU in disguise
and slower than the CPU path.

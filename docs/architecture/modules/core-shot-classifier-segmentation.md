# core::shot_classifier::segmentation

[Up: module pages](TOC-module-architecture.md)

Detail moved out of the `src/core/shot_classifier/segmentation.rs` comments. Why the model is
abstracted behind `SegmentationModel`: [2. Modules: `core::shot_classifier`](../02-modules-shot-classifier.md).
What `CroppedModel` does and why: [1. Why two resolutions](../01-why-two-resolutions.md).

## Why the mask is not pixel-accurate (`Mask`)
A `Mask` is in working-resolution coordinates: the preprocessor's output space (longest side
`config::WORKING_SIZE`). The model does not see that whole image. It sees only the optimiser's
crop (`Prepared::model_input`), and `CroppedModel` pastes the mask back into the full working
frame.

BiRefNet works at one fixed square side. That side is read from the model on every run
(`birefnet::input_dims` refuses a model whose size is not fixed), so it follows whichever model
`birefnet.rs` embeds. The crop is squashed to that square, and the mask is resized back to the
crop's size. That round trip is why the mask boundary is not pixel-accurate, and why the pass-2
refinement in `refine` exists at all.

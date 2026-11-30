# tests

[Up: module pages](TOC-module-architecture.md)

The integration tests in `tests/`.

## tests/pipeline.rs
The export invariant, which is independent of routing, plus the preprocessor checks (working-copy
bounds, alpha flattening).

## tests/shot_classifier.rs
The edge verdict on small made-up images: which edges a subject touches, when pass 2 extends the
mask to the border, and the graze test (a subject the frame cuts off touches the border; one that
only grazes it does not).

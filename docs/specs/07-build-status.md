# 7 · Build status

[Up: table of contents](TOC-specs.md)

| Piece | State |
|---|---|
| Load / orient / flatten / sRGB | `BUILT` |
| Working-resolution copy | `BUILT` |
| Shot Classifier — BiRefNet + gate/refine | `BUILT` |
| Edge intersections | `BUILT` |
| KO check (too small to process) | `BUILT` — see [§5](05-routing.md) |
| Route selection (R1/R2/R3) | `BUILT` |
| R3 · Fallback | `BUILT` |
| R1 · Center & Stretch | `BUILT` |
| R2 · CropSquare | `BUILT` — largest square: centred on the frame when the mask frames the subject, on the saliency map when there is no usable mask |
| R2 · CoG/MSR guided crop | `BUILT` — spectral-residual saliency, only when there is no usable mask (ticket #28); see [crop_plan](../architecture/modules/core-shot-classifier-crop-plan.md) |
| Output size envelope | `BUILT` — in the exporter |
| Save JPEG + ICC | `BUILT` |
| Single hardened exe, no install | `BUILT` — models + runtime embedded; see [architecture §5](../architecture/05-single-exe.md) |
| Headcuts | `ONGOING` |
| · via YuNet (heads with a detectable face) | `BUILT` — switched off for now (`PERMIT_HEADCUTS = false`) until the feature is complete |
| · without YuNet, by heuristics (heads with no clear face) | `BACKLOG` — not started. Signals so far: skin colour inside the image; the box has an aspect ratio a human could also have; the top edge is not touched (EIX); images with similar filenames had a headcut. More signals may be needed |

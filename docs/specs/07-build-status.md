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
| · the cut keeps R1/R2, or goes to R3 with the uncut image; several faces cut only on one row | `BUILT` |
| · the `ma:` mark on a cut export | `BUILT` |
| Grouped batch (groups by file name, parallel, detect then cut, size cap) | `BUILT` |
| Neighbour lookup of `ma:` marks | `BUILT` — nothing calls it yet; the carry-over of a neighbour's cut (#42) is `PLANNED` |
| · via YuNet (heads with a detectable face) | `BUILT` |
| · without YuNet, from the mask's shape (heads with no clear face) | `ONGOING` — built for a head with a neck; a head under long hair gets no cut yet; calibration on real runs is still to do; a neighbour's cut as benchmark (#42) is `PLANNED` |

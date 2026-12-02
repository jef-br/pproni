# Decided 2026-12-02: R2 crops on the saliency map when there is no usable mask (ticket #28)

[Up: table of contents](TOC-work-state.md)

* Two R2 paths now. **Mask frames the subject** (left+right bled, or all four): the largest square,
  centred on the frame, as before; saliency is not used and does not nudge it (user: "keep it simple").
  **No usable mask** (`mask_too_small`): saliency places the square.
* Saliency is spectral residual on a 64 px luma copy. The salient region (MSR) is the box round the
  pixels above 4 x the map's mean (3 x reached into the grey corner on 6). The centre of gravity (CoG)
  is the saliency-weighted centre of the MSR.
* The square is always the largest real square (the short side). No tight crop-in, no size floor.
  Touched edges never move. Along the long axis it centres on the CoG.
* New canvas only when that square would keep less than 80% of the MSR (`R2_LOSS_MAX` 20%). Then only
  on untouched short-axis edges (one touched edge: the other takes all of it), each side stretched by
  at most 42% (`R2_STRETCH_MAX`), never more.
* Checked on the core set: only 6 changed (the square sits at y=125; the user's hand-made crop at 119).
  3 is byte-identical to before; 12 goes through R1 and is unchanged.
* Not reached on the core set: new canvas, and a touched short edge on this path.
* Code: [crop_plan](../architecture/modules/core-shot-classifier-crop-plan.md).

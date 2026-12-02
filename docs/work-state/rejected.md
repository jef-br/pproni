# Rejected

[Up: table of contents](TOC-work-state.md)

* Raw-colour retry (adds another path).
* Blind zoom-to-65% retry.
* Mirroring or blurring to invent background (2026-10-22/23).
* The ring fill for grazed lines on a textured background, ring by ring with grain (2026-11-18): noise, no recurring pattern. Replaced by the patch fill.
* A gate on the colour share or the luma spread to catch creased paper (2026-11-19): they rank core 34's smooth floor as less flat than 51. Replaced by the steepest step.
* One global colour for the edge gradients (2026-11-18): it darkened core 22's bottom. Replaced by the colour at each zone's own edge.
* The border trim: leaving the photo's outermost 3 pixels out of the stretch source, in case they hold a stray line along the border. It made no core image worse, but no core image has such a line on a stretched edge.
* The counter-balance before BiRefNet (2026-10-29): it squeezed the model's input range and gave empty masks on boot photos (core 1, 10, 19). Removed. Do not re-add.

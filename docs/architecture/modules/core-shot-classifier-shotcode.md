# core::shot_classifier::shotcode

[Up: module pages](TOC-module-architecture.md)

Detail moved out of `src/core/shot_classifier/shotcode.rs`.

The tag's file names (`EIX`/`BGC`/`FGC`) are described in [2. Modules: debug tags](../02-debug-tags.md).

What `EIX` means and why it must stay the classifier's real verdict: [spec: EIX](../../specs/03-eix.md).

## What `mask_too_small` catches
A mask is too small only when both of these hold: it covers less than `MASK_MIN_COVERAGE` of the frame, and its longest side, in original pixels, is shorter than `MASK_MIN_LONGEST_SIDE_PX`. The second test keeps a thin but long subject. Nothing about why the mask is small is measured. 

The images this catches are close-ups where the frame was already all product and the segmenter latched
onto the highest-contrast detail in it, but the route does not need that story to be true, only that
there is no subject here worth framing around.

## A condition measured and left out
A further condition — "and no uniform background was found" — was measured and left out. It is the
only thing that would tell a genuinely small product on clean paper, jewellery being the obvious
case, from this. There is no representative picture as part of the core dataset today.

## The background-type tag still to come
In the future, the shot code might be further refined with an added background-type (`BG`) tag.
It supports the `mask_too_small` reports today — a mask covering too little of the frame to be a subject.
Routing (`route::decide`) reads only `touches_edges` and `mask_too_small`.


# core::processor::routes

[Up: module pages](TOC-module-architecture.md)

The three routes that turn a classified picture into its square. What each one does and which
verdict picks it: [routing](../03-routing.md) and [spec §5](../../specs/05-routing.md). Why the
decisions sit in `shot_classifier::route` and not in the routes:
[work state 2026-10-29](../../work-state/2026-10-29-routing-in-shot-classifier.md).

## processor/mod.rs

`core::processor` holds one thing: `routes`, the routes a classified image can take to reach its
square canvas.

## routes/mod.rs

The three routes: R1 `center_and_stretch` ([its own page](core-processor-routes-center-and-stretch.md)),
R2 `crop_square`, R3 `fallback`. Each one turns the input picture into the output picture, and
nothing else. Which route runs, and with what plan, is decided before it by
`shot_classifier::route` (`decide`), and `send` then hands the image to the route. A route never
hands the image on to another one. The one check left inside a route is R1's seam-carve quality
gate on a textured scene, which needs the pixels it has just produced.

## crop_square.rs (R2)

The route for images where framing *around* the subject is the wrong move, either because there is
no usable subject to frame around or because the frame cannot grow to hold one. It takes the largest
square the image already contains. Where it sits: with a mask that frames the subject, centred on the
frame; with no usable mask, on the salient part of the picture
([crop_plan](core-shot-classifier-crop-plan.md)). The only thing it can add is a little stretched
background on untouched edges, when the square would cut off more than 20% of the salient region.

Why each of its three verdicts (decided in `shot_classifier::route::decide`) lands here:

* 1. **The mask covers too little of the frame to be a subject.** A close-up where the segmenter
  latched onto one high-contrast detail. Cropping to that detail magnifies a speck; padding around
  the whole image adds white to a picture that is already all product. Taking a square out of it is
  the only move that neither invents nor magnifies.
* 2. **Left and right both bled, and nothing else.** The subject spans the full width, so the square
  can be at most that wide, and the subject is taller than that. R1 would have to stretch a blocked
  axis to fit, which would paint background over a subject running off-frame. Cropping into the
  height is the answer instead.
* 3. **All four edges bled.** The subject's box *is* the frame. Nowhere to put a margin, no background
  band anywhere to stretch from.

**Centred on the frame in cases 2 and 3.** The subject runs off the frame, so its box is the frame on
at least one side, and the mask and EIX decide: the largest square, centred. Saliency does not nudge
it (2026-12-02: kept simple).

**Placed on the saliency map in case 1.** The mask is not to be trusted, so spectral-residual
saliency finds the part of the picture that stands out (the jewel on 6) and the square centres on it.
Touched edges never move. The how and why: [crop_plan](core-shot-classifier-crop-plan.md) and
[work state 2026-12-02](../../work-state/2026-12-02-r2-saliency-crop.md).

## fallback.rs (R3)

Reached when no square can be planned around the subject, or with no verdict (a model error).
The route makes no claim about where the subject is: it fits the *whole* image, uncropped, into a square canvas sized to the original's
largest dimension, centred, with the remainder filled white.

Because a wrong guess here costs framing, never pixels ([routing](../03-routing.md)), it is the safe
answer when no square fits the subject, and when there is no verdict, which is why it is a route of its own rather than a degenerate case of
R1.

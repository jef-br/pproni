# core::shot_classifier::route

[Up: module pages](TOC-module-architecture.md)

Detail moved out of the `src/core/shot_classifier/route.rs` comments. The routes, R2's verdicts and
why the bleed cases stay inside R1 are [spec §5 and §5.1](../../specs/05-routing.md); the three routes
at a glance are [3. Routing](../03-routing.md). The decision to route here is
[Decided 2026-10-29: routing lives in the shot classifier](../../work-state/2026-10-29-routing-in-shot-classifier.md).

## R3 in the current code
R3 `Route::Fallback` takes "no verdict, or no square can be planned": it fits the whole image into a
square canvas. The R1-declines case is §5.1's "Impossible case".

## What `decide` checks, in order
`decide` takes an `Option<Shot>`. `None` is no verdict (a model error) and goes straight to R3.
With a verdict:
1. `mask_too_small` → R2, placed on the saliency map: nothing to frame around. An empty mask is always too small, so it lands here too.
2. Left+right bled and nothing else, or all four bled → R2, centred on the frame: no room to frame in.
3. Flat bars trimmed around a textured scene → R1 reframe.
4. A square that respects the bled edges → R1 stretch; no such square → R3.

## R1's square under white bars (`plan_square`)
Normally the square is planned from the subject by `SquarePlan::new`: the edges the subject bleeds
off are the ones the square may not move. When `core::framing` found white bars on one axis
(`Framing::CentreContent`), the square is cut from the content box instead:

* as wide as the content box's longer side, with no margin;
* centred on the box: equal padding either side of the shorter axis, aligned on nothing (not on
  the subject);
* the content box is in working coordinates and is scaled to the original, one factor per axis.

Whatever of the square falls outside the picture is filled as always.

# core::preprocessor::heuristic

[Up: module pages](TOC-module-architecture.md)

Detail moved out of the `src/core/preprocessor/heuristic.rs` comments. The decisions behind it are the "#38" section of
[work state 2026-12-03: the headcut epic plan](../../work-state/2026-12-03-headcut-epic-plan.md). Every number is a
`HEURISTIC_*` constant, listed in [core::config](core-config.md).

## What it does
* It cuts the head of a picture in which YuNet found no face, from the BiRefNet mask alone; it cannot count or identify faces.
* `find_cut(image, mask) -> Result<u32, NoCut>` returns the first row the cut keeps, or the check that refused the picture.
* `image` and `mask` are the picture after framing, at working resolution, the same size. Rows count from the top.
* `maria_antonieta::cut_line` calls it only when headcuts are on, YuNet found zero faces and the top edge is free (EIX `0xxx`).
* It uses no new model.

## The checks, in order
The first failure answers; `NoCut` has one variant per check.
1. **Pattern** (`NoCut::NoPattern`): the mask's width profile shows head, neck, then shoulders.
   * The profile is the mask's left-most to right-most pixel per row, smoothed over `HEURISTIC_SMOOTH_ROWS` rows.
   * The search band runs from the crown down to `HEURISTIC_FIRST_BAND_SHARE` of the mask box height. Once a neck dip shows the head, it reaches `HEURISTIC_BAND_HEADS` head heights.
   * A neck is a row at or below `HEURISTIC_NECK_MAX_SHARE` of the head width; shoulders start at `HEURISTIC_SHOULDER_RATIO` times the head width.
   * The chin is the neck's narrowest row plus `HEURISTIC_CHIN_BELOW_NECK_SHARE` of the head height; this also fits a back view.
   * With no neck dip, long hair over shoulders counts when `hair_confirmed` holds: at least `HEURISTIC_HAIR_MIN_X_SHARE` of the brightness steps inside the mask run along x, because vertical strands give horizontal steps. Head height is then (shoulder row - crown) / `HEURISTIC_HEADS_TO_SHOULDERS`.
2. **Proportions** (`NoCut::Proportions`): the mask box's height over width lies between `HEURISTIC_HUMAN_ASPECT_MIN` and `HEURISTIC_HUMAN_ASPECT_MAX`.
3. **Red veto** (`NoCut::RedVeto`): at least one mask pixel between crown and chin has red as its strongest channel, because skin always does. Skin colour supports; it is not required beyond this.
4. **Long hair** (`NoCut::LongHair`): a long-hair picture that passed every check gets no cut. This is a temporary stop until a calibration run shows that path works; it is not part of the design.

The cut row is the crown plus `HEURISTIC_PHILTRUM_SHARE` of the crown-to-chin height (the head canon in `docs/humpropcalc.jpg`).

## Where the outcome goes
* `cut_line` writes the outcome to the debug trace's `Heuristic` row: `line at row N` or `no cut: <check>`. The row exists only when the heuristic ran: [debug tags](../02-debug-tags.md).
* The bars-room rule can still refuse the line afterwards; the row then still says `line at row N`.
* A neighbour's cut as a benchmark (#42) is not built yet; the heuristic does not read neighbours.

## The calibration tool
* `examples/calibrate_heuristic.rs` is a dev tool, never part of the exe: [examples](examples.md).
* It prints, per one-face image, YuNet's cut row beside the heuristic's, so `HEURISTIC_*` values can be set by hand.

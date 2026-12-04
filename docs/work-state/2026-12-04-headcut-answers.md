# Decided 2026-12-04: the user's answers on the headcut epic (#37, #41)

[Up: table of contents](TOC-work-state.md)

Adds to [2026-12-03: the headcut epic plan](2026-12-03-headcut-epic-plan.md). Where a line here and a
line there differ, this file holds the current rule.

## #37: three answers (2026-12-03, built 2026-12-04)
* R2 keeps a headcut only when the cut picture is not taller than wide, because R2 then trims nothing below the cut.
* A cut picture taller than wide goes on down the forced-verdict cascade, so R1 can widen it left and right with stretched background.
* The head stays cut off, and nothing is removed from the bottom; the new side pixels are stretched background, as in the last release.
* Two or more faces are cut only when every face's cut line is on the same row; otherwise there is no cut.
* `HEADCUT_SAME_HEIGHT_TOLERANCE` is therefore zero: exact equality of rows.
* One person is the normal case; a group photo with all heads on one row is also cut.
* A headcut whose picture would go to R3 without the cut keeps its cut when no forced verdict reaches R1 or R2.
* That cut picture goes to R3, which centres the whole picture on a white square, so nothing below the cut is lost.
* The routes stay unaware of headcuts: `core::cut` forces the route to R3 for this case.

## #37: a cut that is too small
* A kept cut that fails the KO checks (`check_ko`, `check_mask_ko`) fails the whole image.
* The whole image stays in INPUT, uncut and unprocessed, as any KO image does.

## #41: the grouped batch
* The group cap is `GROUP_MAX_MEMBERS`; a bigger group is cut into consecutive groups of at most that size, in name order.
* The grouping key is the exact key only, as PRISM's first pass builds it; PRISM's looser second pass is not used.
* A file with an empty key, or with no partner, is a group of one and is processed as it always was.
* The other grouping values (`SHOT_WORDS`, `CODE_MAX_LETTERS`, `SHOT_NUMBER_MAX_DIGITS`, `NOISE_SHARE`, `NOISE_FLOOR_FILES`) are PRISM's, and stay until the user changes them.
* Groups run in parallel; inside a group one thread detects every member, then cuts them.
* The full-size picture is dropped after detect and decoded again for the cut, to hold memory near one image's.

## #39: the mark
* `MARK_DECIMALS` is a starting value; the number of decimals is the user's call.

## Open (no answer yet)
* YuNet sees the picture after framing in true colour, not the optimiser's colour-balanced crop; keep it?
* The `ma:` segment sits right after the first two bytes, before the JFIF header; keep it there?
* Remove the unused per-file function and keep the bars flag for #42?
* Group by visual hash too, or by file name only?
* The seven grouping questions of ticket #41 (view codes like `F2`, `TOP` and `BOTTOM`, joined outfit names, season-code names, numbered against lettered shots, the "more than half the batch" rule, how "similar content" is judged).

# Decided 2026-12-03: the headcut epic plan (#34, #37, #38, #39, #41, #42)

[Up: table of contents](TOC-work-state.md)

Answers given after this plan, which replace the lines they touch (R2 after a cut, the same-height rule, R3 to R3, a too-small cut): [2026-12-04: the user's answers](2026-12-04-headcut-answers.md).

Earlier answers per ticket: `headcut-questions.md` (repo root). This file holds the plan and the
decisions made on 2026-12-03 after those answers. Proposal it grew from: `t38-proposal.md` (repo root).

## Where the code is today
* The headcut block sits in `run_file` (`src/core/mod.rs`), before the framing step.
* `headcut_eligible`, `headcut_in_bars` and `plan_headcut` live in `src/core/mod.rs`.
* `detect_philtrum` (`src/core/preprocessor/maria_antonieta.rs`) turns zero faces and many faces into the same `None`.
* `prep = peel(&prep, frame)` drops the uncut image; no other copy of it survives.
* `headcut_eligible` refuses every image with Left and Right touched (EIX `x1x1`, order Top Right Bottom Left).

## #37: the groundwork
* All headcut logic moves into `maria_antonieta`; `run_file` stays the caller that runs the steps.
* The headcut runs after the framing step, so `maria_antonieta` never sees bars or a frame.
* A frame is peeled by the framing step before the headcut, as today.
* On a bars image `maria_antonieta` gets only the content box; with no cut, the image goes on as today (bars, R1 Reframe).
* `headcut_in_bars` and the bars branch of the headcut block go away.
* The 75% bars room rule: a run of image 46 under the square frame rule shows whether it still adds anything.
* The uncut route uses the image as it is after framing; a cut-off frame stays cut off.
* The uncut `Prepared` and verdict are moved aside (`std::mem::replace`), not copied.
* The cut is kept only if the image is not KO and does not go from R1/R2 to R3.
* Images with Left and Right touched may get a headcut; they cannot go to center & stretch.
* Square frame rule after a cut: use every pixel below the cut; if that height is less than the width, crop left and right equally to a square.
* Example: 1000×2000 with 1500 px kept below the cut gives 1000×1500, no side crop.
* Example: 1000×1500 cut at y=600 keeps 900 px, crops 50 px left and 50 px right, gives 900×900.
* The cut image is `11x1`; if routing does not take it to R1/R2, it is judged as `1xxx`, then as `1x1x`; the first that routes to R1/R2 wins, else no cut.
* YuNet returns every face; the caller decides: one face → face cut; two or more → same-height rule, else no cut; zero → the heuristic.

## #38: the heuristic
* The heuristic cannot count or identify faces; it returns a cut line or "no cut".
* It runs when headcuts are on, YuNet found zero faces, and the top edge is free (EIX `0xxx`).
* It works on the BiRefNet mask; no new model. MoveNet (#43) is not an option.
* Search band: crown down to 40% of the mask height, extended to crown + 2 head heights once the head is found.
* Per row it measures the mask width, smoothed over a few rows, and looks for wide → narrower → widest (head, neck, shoulders).
* Shoulders start at ≥ 1.5 × head width; calibration stays inside 1.33 to 2.0.
* Long hair: vertical strands give mostly horizontal gradients; that confirms hair.
* With hair confirmed and no neck dip: head height ≈ (shoulder row − crown) / 1.4.
* Until long hair is handled, those images get no cut; the goal is to handle them well.
* Cut line starting value: philtrum ≈ 0.74 of crown-to-chin, from the head canon in `docs/humpropcalc.jpg`; calibrated on real runs.
* Back view: the chin is the neck's narrowest row, adjusted by a share of the head height; the bias is measured in calibration.
* Required checks, in order: zero faces → top free → head/neck/shoulder pattern (or hair + shoulders) → mask proportions in a human range → red veto.
* Red veto: zero red in the head region means no cut, because skin always has red as its strongest channel.
* Skin colour supports; it is not required.
* A neighbour's cut (#42) is the benchmark when present; the heuristic too far from it means no cut.
* Calibration against YuNet's one-face images is a development tool, run by hand; never in the shipped exe.
* Targets: 28 cut; 30 no cut; 33 no cut; 36 cut by YuNet (not a heuristic case); 44 no cut; one-face images unchanged.

## #39: the mark
* The mark is a JPEG comment segment `ma:<v>`; it only has to survive one Pproni run.
* `jpeg-encoder` has no comment function: the segment goes in right after the first two bytes of the encoded buffer, in `exporter/save.rs`.
* Only the real export carries the mark, not trace or segmask images.
* `ma` is the share kept below the cut, relative to the image after framing (bars and frames gone); this replaces "relative to the whole source image".

## #41: grouped batch
* Every #41 sub-ticket is done and verified before the heuristic is wired in; the heuristic may be written in parallel.
* 41.1: the debug trace gets a per-image handle instead of one-image-per-thread state (`src/core/trace.rs`).
* 41.2: `run_file` splits into detect (decode → mask → EIX → KO checks → faces/heuristic) and cut (frame → peel → route → export); a KO in detect takes out only that image.
* 41.3: grouping key from the filename rules in `C:\Users\JefB\Documents\JBGITROOT\prism\jb\docs\PRISM-match.md` (read by a fresh agent, only what is needed).
* 41.3: the usual name is `<numeric stem, 7+ digits>_det<n>.jpg`, not always; more real names come later, so tests use made-up names plus `JB headcut images`.
* 41.4: `src/app/batch.rs` builds groups, runs groups in parallel, detects every member, then cuts.
* 41.4: the full-size image is dropped after detect and decoded again for cut, to hold memory near today's level.
* 41.5: neighbour lookup in the batch's input and output folders and subfolders reads `ma:` marks and strips debug-tag suffixes.
* 41.6: docs and the JBA2B diagram.
* 41.1, 41.2 and 41.4 change no output: verified against a baseline run of the core set and the R3 set.

## Proof (T34.1)
* One fixed proof script writes one CSV row per image: file, EIX, route, cut or not, `ma:`.
* Three independent runs must match; three reviewers per proof set, driven by an orchestrator.
* Tolerance: the `ma:` spread across 25-27 is the maximum; 28 and 29 must fall within it, 30 outside.
* An image without `ma:` (30 gets no cut) counts as outside tolerance.

## Test images
* `JB headcut images` (git-ignored) holds the 20 R3 images from the 576-image test run.
* 14 of them are `0111`; 10 of those show one person with the face visible, now headcut candidates.

## Order of work
1. #37 (the groundwork above).
2. #39 (the mark).
3. #41, 41.1 to 41.6, verified in full.
4. #38: wire the heuristic in, then calibrate; then check whether the search band needs calibrating.
5. #42: carry the cut over; the heuristic confirms.
* One session per ticket.

# Proposal: heuristic headcut for heads without a clear face (#38), and what it means for the epic (#34)

Status: proposal for review, 2026-12-03. Nothing here is decided until the user says so.
Marked **[UNSURE]**: places where I am guessing, or where a choice is the user's.

---

## 1. What exists today (checked in the code)

- The headcut runs in `run_file` ([src/core/mod.rs](src/core/mod.rs)), after the edge verdict and before framing and routing.
- Gate: `headcut_eligible` refuses only when Left and Right are both touched (`x1x1`).
- `plan_headcut` cuts a square from the top of the mask box (side = larger of a third of the mask height and the mask width plus a margin), and hands it to YuNet.
- YuNet (`maria_antonieta::cut_above_philtrum`) returns the cut, or `None`. `None` covers both "zero faces" and "two or more faces".
- After a cut, the picture is cropped and the edges judged again (`peel` + `judge`). Then it routes.
- The KO checks (`check_ko`, `check_mask_ko`) run **before** the headcut, not after.

### Gaps between the code and the 2026-12-03 decisions
These are #37 work, but #38 builds on them:

1. **Headcut logic is split.** `headcut_eligible`, `headcut_in_bars` and `plan_headcut` live in `core/mod.rs`, not in `maria_antonieta`. Decision: everything lives in `maria_antonieta`. Proposal: move them, with no change in behaviour.
2. **No check after the cut.** Decision: no headcut if it makes the image KO or moves it from R1/R2 to R3. Today neither is checked after the cut. Proposal: route the uncut image and the cut image, and keep the cut only if it is not KO and does not go from R1/R2 to R3. This costs one extra `route::decide` per cut image; no extra model run.
3. **"Zero faces" and "many faces" look the same.** The heuristic must run on zero faces only, and many faces need the same-height rule. Proposal: the detector returns all faces; the caller decides.

---

## 2. Proposal for #38

### 2.1 When it runs
1. Headcuts are on, and the Left/Right gate passes (as today).
2. YuNet finds **zero** faces in the section. (One face: today's cut. Two or more: same-height rule, else no cut.)
3. **The top edge is free** (EIX `0xxx`). The crown must be visible to measure the head.

**[UNSURE] EIX scope for the first version.** You said `0000` is a sure candidate and other EIX values need study. I propose the first version accepts any EIX with the **top free** (`0xxx`), because a touched bottom or side does not hide the head. That covers 28 (cut by the bottom edge). Top touched (`1xxx`) is left for later: no cut. That also gives the wanted result on 30 and 34 (face already cut by the top edge). Your signal "top edge touched by hair or face colour" would come in a later version.

### 2.2 How it finds head, neck and shoulders
Work on the BiRefNet mask (working resolution, already there; no new model):

1. Take the top part of the mask box, from the crown down to about 40% of the mask height. **[UNSURE]** 40% is a guess; it must reach below the shoulders on a cropped fashion shot.
2. For each row, measure the mask's width (left-most to right-most mask pixel).
3. Smooth this width profile over a few rows, so hair strands and fingers do not create false dips.
4. Look for the pattern **wide → narrower → widest**: head, neck, shoulders.
   - Head: the first plateau of width from the crown.
   - Neck: the narrowest row below the head.
   - Shoulders: below the neck, the width jumps to clearly more than the head (starting value: shoulders ≥ 1.5 × head width, **[UNSURE]**).
5. If the pattern is not found, no cut.

**[UNSURE] Long hair.** On a back view with long hair (likely in fashion shots), the hair hides the neck in the silhouette: the width can grow steadily from crown to shoulders, with no narrow neck. Then step 4 fails, so no cut. That is safe, but it may miss many back views. Ways out, all needing your say:
- the MoveNet investigation (#43): ears and shoulders as points, not a silhouette;
- skin colour inside the silhouette to find the nape (only works if the neck shows);
- the neighbour's cut (#42), with the heuristic only confirming it.

### 2.3 Where the cut line goes
With crown (top of the head) and chin known, the philtrum sits at a fixed share of the head height, using an average female face. Starting value: about **0.70** of the way from crown to chin. **[UNSURE]** This needs calibrating (2.5).

The chin is hidden in a back view. Proposal: take the chin as the neck's narrowest row, minus a small share of the head height. **[UNSURE]** In a back view the narrowest row is the nape, which sits higher than the chin; that bias must be measured (2.5).

### 2.4 Signals, and how they combine (the blocker in #34)
You parked this for a new plan. My proposal, to start that plan from:

- **Required, in order, all must pass:** zero faces → Left/Right gate → top free → head/neck/shoulder pattern found → mask proportions inside a human range.
- **Supporting, not required:** a neighbour's cut (#42). If present, it is the benchmark: the heuristic's line must be close to it, else no cut (decided 2026-12-03).
- **Skin colour: [UNSURE] whether it should be required.** Beige or pink clothes look like skin, and many skin tones need wide colour ranges. Image 33 (pink on near-white) is a trap for it. I would rather use it to support than as a gate.
- **Mask proportions: [UNSURE] the range.** Fashion shots are cropped anywhere (head to knee, head to waist), so the height-to-width ratio of the mask box varies a lot. The head/neck/shoulder pattern is the stronger test; proportions only rule out the obvious (a wide flat object).

Why a chain of gates and not a combined score: a chain is deterministic, easy to log (the first failing step says why there was no cut), and prudent. A score needs weights, and weights need tuning data we do not have yet.

### 2.5 Calibrating from the images YuNet already handles (new idea)
Every image where YuNet finds one face gives a **true** philtrum line for free. On those images, also run the heuristic and compare its line with YuNet's. This gives:
- the real crown-to-philtrum share (2.3), measured, not guessed;
- the error of the heuristic in pixels and as a share of the head height;
- a pass/fail test that needs no human: "heuristic within X% of YuNet on N face images".

Front views will flatter the heuristic: the chin and neck look different from behind. **[UNSURE]** how much; back views with a known answer (a neighbour with a face, #42 sets like 28/29) are the check.

### 2.6 Targets
| Image | EIX (expected) | Wanted | Why the proposal gets there |
|---|---|---|---|
| 28 | bottom touched, top free | cut | top free, back view; works if the neck shows (**[UNSURE]** hair) |
| 30 | top touched | no cut | top touched → no cut |
| 33 | `1010` | no cut | top touched → no cut; pattern fails too |
| 36 | **[UNSURE]** | cut | unknown whether YuNet already finds her face (then it is not a heuristic case); one run answers it |
| 44 | — | no cut | nine faces at different heights; never reaches the heuristic |
| all one-face images | — | unchanged | the heuristic does not run on them |

### 2.7 Tests
- Unit tests on drawn masks: a head/neck/shoulder silhouette gives a cut at the expected row; a long-hair silhouette, a rectangle and a half figure give none.
- The core set with `--enable-headcuts`, against a baseline run: only the intended images change.
- The YuNet comparison from 2.5, as a number, not by eye.

---

## 3. What this means for the epic (#34)

### 3.1 Order of work
1. **#37:** refactor (move logic into `maria_antonieta`, return all faces), then the "not KO, not R1/R2 → R3" check. No change in output for today's one-face cuts, except where a cut now makes an image KO or sends it to R3.
2. **The blocker:** settle how the signals combine (2.4).
3. **#38:** first version as above; calibrate via 2.5.
4. **#43** (MoveNet) in parallel; it may replace step 2.2.
5. **#39:** write and read `ma:<v>`.
6. **#41:** group the batch by filename, detect for all, then cut.
7. **#42:** carry the cut over; the heuristic confirms.

### 3.2 The proof process (T34.1)
- **Proposal:** one fixed proof script that runs the exe on a copy of the test set and writes one CSV row per image: file, EIX, route, cut or not, `ma:` value. Three agents run it on their own; their CSVs must match. Reviewers then judge the pictures, with the CSV as the index.
- **[UNSURE] Matching runs.** The GPU (DirectML) may not give byte-identical masks between runs. The CSV comparison needs a tolerance on `ma:` (for example ±0.005). You allowed "near identical"; the number is yours to set.
- **[UNSURE] Cost.** Three runs × three reviewers per proof set, plus an orchestrator, is many agents. Reusing one proof set for several tickets (allowed) keeps that down.

### 3.3 Where to write the mark (#39), for later
- **[UNSURE]** which JPEG metadata field. A JPEG comment segment is the smallest; XMP survives more image tools. Both stay inside the file. To decide when #39 starts.

### 3.4 Batch order (#41) touches the app
Grouping by filename before processing changes the batch loop in `src/app/batch.rs`, not only the core. **[UNSURE]** how big that change is; I have not read `batch.rs` yet.

---

## 4. All open points in one list
1. **Signals:** how they combine (2.4). Blocker for the epic.
2. **EIX:** first version accepts top free (`0xxx`), not only `0000` (2.1)?
3. **Long hair:** accept "no cut" on long-hair back views for now, or wait for #43 (2.2)?
4. **Skin colour:** required or only supporting (2.4)?
5. **Numbers:** the 40% search band, the 1.5 × shoulder ratio, the 0.70 philtrum share: starting values, set by the calibration in 2.5?
6. **Image 36:** does YuNet already find her face? One run answers it.
7. **Proof tolerance:** how much may `ma:` differ between the three runs (3.2)?
8. **Mark field:** comment segment or XMP (3.3)?
9. **R3:** 20 of the 576 test-folder images land on R3 without headcuts. All show a person.
   - 14 are `0111` (top free, sides and bottom touched), and 10 of those show one person with the face visible.
   - Today's gate refuses every `x1x1` image, so none of those 10 can get a headcut. Trying a headcut on R3 means loosening that gate. **[UNSURE]** whether to.
   - List and run: scratchpad `r3-hunt` folder (not in the repo).

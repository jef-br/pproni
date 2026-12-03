# Headcut questions (open items from the headcut tickets)

Source: open tickets in epic #34 (#37 to #42), plus the open item in the bars-image decision.
Each answer is the user's to give.

## T34.1: What must be done before the headcut epic counts as complete and merges into `main`?
* **tickets:** [https://github.com/jef-br/pproni/issues/34](https://github.com/jef-br/pproni/issues/34)
* **...docs:** [docs/specs/07-build-status.md](docs/specs/07-build-status.md), [docs/architecture/modules/core-config.md](docs/architecture/modules/core-config.md)

→ `main` still has the headcut switched off (`PERMIT_HEADCUTS = false`). Only you decide when that changes, so the finish line should be written down.

### Answer:
All tickets need to be done in full and held up against actual proof from running code and evaluating input+output.
* The proof needs to be generated independently by three agents and produce identical results.
* Byte-identical proof is the north star, but marginal variation caused by image processing (birefnet or rust) is permitted. Marginal means visually near identical results here.
 * the 3 proof sets can be reused to verify multiple tickets.
 * each set of proof data needs to be reviewed by 3 independent agents.
	 * The 3 agents are driven by an orchestrator agent.
	 * You control the orchestrator agents.
	 * The orchestrator surfaces the final verdict to you. (pass, fail, or "needs a human")
---

## T34.2: In the shipped exe, should the desktop flow ask the headcut question on every run, or answer yes on its own?
* **tickets:** [https://github.com/jef-br/pproni/issues/34](https://github.com/jef-br/pproni/issues/34)
* **...docs:** [docs/architecture/01-pipeline.md](docs/architecture/01-pipeline.md), [docs/architecture/02-modules-app.md](docs/architecture/02-modules-app.md)

→ Today the work branch always asks, and a temporary branch answers yes without asking. The merged version needs one behaviour.
### Answer:
Yes, the shipped exe on desktop should ask the headcut question each run.
Another usecase for pproni (out of scope for this epic) is to turn it into a nodejs library. Here, there will be noone to answer the question and so the question should be answered via an argument just like arguments are provided to commandline tools. Without arguments, pproni should default to "no headcuts".

---

## T34.3: Only image 46 tests the 75% room rule for headcuts on bars images. Can you supply more bars images with a face, and is calibrating that rule part of this epic?
* **tickets:** [https://github.com/jef-br/pproni/issues/34](https://github.com/jef-br/pproni/issues/34), [https://github.com/jef-br/pproni/issues/36](https://github.com/jef-br/pproni/issues/36)
* **...docs:** [docs/work-state/2026-10-30-headcut-on-bars-image.md](docs/work-state/2026-10-30-headcut-on-bars-image.md), [docs/architecture/modules/core-config.md](docs/architecture/modules/core-config.md), [docs/agent-knowledge/core-image-roles.md](docs/agent-knowledge/core-image-roles.md)

→ The 25% value is a gut value, checked on one image only. The bars decision lists this as open.

### Answer:
A huge set of test images is available and its location will be disclosed at the appropriate time.
The raw source for one of the test images can be found here
`C:\Users\JefB\Documents\JBGITROOT\prism\test\datasets\MMERO26\images\25W\800 X 1200`

It's important to note that this is a very heavy folder containing 577 images so it should only be handled by a fresh agent or session.
Ideally a subset is filtered out and stored inside a gitignored repo folder. That folder should be called "pproni-headcut-testset-1"

### Follow-up (2026-12-03):
Calibrating the bars rule is not part of this epic. The calibration is done: 75%.

---

## T37.1: When a detector finds a human but no face, what should it return: a body box, a head box, a cut line (y), or a mask?
* **tickets:** [https://github.com/jef-br/pproni/issues/37](https://github.com/jef-br/pproni/issues/37), [https://github.com/jef-br/pproni/issues/38](https://github.com/jef-br/pproni/issues/38)
* **...docs:** [docs/architecture/modules/core-preprocessor-maria-antonieta.md](docs/architecture/modules/core-preprocessor-maria-antonieta.md), [docs/work-state/2026-10-28-headcuts.md](docs/work-state/2026-10-28-headcuts.md)

→ Today YuNet returns a face box, a score and five face points; nothing exists for a human without a face. #38 cannot start until this is fixed.

### Answer:
This question implies a working definition of "a human but no face" we don't have that yet.
We will develop this definition in other tickets, look for it there.
The short version of this definition: the detector is built to scan for a couple of signals using a lower res image + the birefnet mask. if all signals return true, it'll conclude a human is present.
This in itself is not useful. We care about the cut line.
After a human but no face is detected, it aims to return a cut line if it can do so with high enough confidence.
If it cannot, it will return something that assures the headcut operation isn't performed for that image.

---

## T37.2: Should R2's crop use the human signal, and if so how: keep the head out, centre on the body, or weigh it with the saliency map?
* **tickets:** [https://github.com/jef-br/pproni/issues/37](https://github.com/jef-br/pproni/issues/37)
* **...docs:** [docs/specs/05-routing.md](docs/specs/05-routing.md), [docs/work-state/2026-12-02-r2-saliency-crop.md](docs/work-state/2026-12-02-r2-saliency-crop.md), [docs/specs/07-build-status.md](docs/specs/07-build-status.md)

→ R2 already crops on a saliency map when there is no usable mask, but uses no human signal. The ticket asks whether that should change.

### Answer:
Headcutting needs to happen early enough (prior to getting into a route) so that when headcut is enabled, both route R1 and route R2 behave identically. As far as they are concerned, in terms of their behavior, the image they receive is the original image.

Said differently: R1 and R2 and R3 are and need to remain 100% unaware of headcutting.

* "Headcutting" should sit entirely inside the "Maria antonieta" module and be called on.
* "Headcutting" logic cannot exist inside any route. 

You didn't mention R1 or R3 here, so I will do that for you:
* R1 + R2 should behave identically
* R3 is a fallback route. My gut feeling tells me that we should also attempt a headcut and we should do so in the exact same way as R1 + R2.

* if a headcut would change the route of an image that is ok.
* If a headcut would "KO" an image, upscaling the image (Within limits. Already established, reuse)  is permissible if it prevents the KO, AND it stays in R1 or R2. If it would shift from R1 or R2 to R3, do not perform the headcut.

### Follow-up (2026-12-03):
* The KO check already includes `UPSCALE_MAX`, so the rule is: no headcut if it makes the image KO.
* R3: possibly attempt a headcut. Collect enough R3 images first to see what can be done.

---

## T37.3: Today `None` means "zero faces" and also "more than one face". Should the result tell these cases apart: no human, human without face, one face, many faces?
* **tickets:** [https://github.com/jef-br/pproni/issues/37](https://github.com/jef-br/pproni/issues/37), [https://github.com/jef-br/pproni/issues/38](https://github.com/jef-br/pproni/issues/38)
* **...docs:** [docs/work-state/2026-10-28-headcuts.md](docs/work-state/2026-10-28-headcuts.md), [docs/architecture/modules/core-preprocessor-maria-antonieta.md](docs/architecture/modules/core-preprocessor-maria-antonieta.md)

→ Back-of-head, non-human and many-faces images all give the same `None` today. The heuristic should run on some of these and never on others (image 44, nine faces).
### Answer:

No it should not be able to tell them apart.
The focus is on "cuttable" and "non-cuttable".
* cuttable = "one human with one head, whether it has visible facial features or not."
* non-cuttable = all other cases

The behavior of maria antonieta is designed to be prudent. It will only cut heads when it is sure.

### Follow-up (2026-12-03):
"One human only" is the north star. Exception: if 2+ faces ALL have a cut line (`ma` value) within a small tolerance of the same height, all heads must be cut. Highly unlikely in practice.

---

## T38.1: For heads without a clear face, may a new neural model be used, or must it stay native code with traditional computer vision?
* **tickets:** [https://github.com/jef-br/pproni/issues/38](https://github.com/jef-br/pproni/issues/38), [https://github.com/jef-br/pproni/issues/42](https://github.com/jef-br/pproni/issues/42)
* **...docs:** [docs/specs/07-build-status.md](docs/specs/07-build-status.md), [docs/architecture/05-single-exe.md](docs/architecture/05-single-exe.md), [docs/work-state/standing-decisions.md](docs/work-state/standing-decisions.md)

→ The ticket says "no new neural model unless the user decides so". A new model would also need to be embedded in the exe and have a licence that allows commercial use.
### Answer:
Propose such a model to me if you can find one without a full indiana jones deepdive research on this. You may do a quick web search.
If nothing pops up, we'll start from / stay with traditional computer vision solutions so that we know what we're building.

### Follow-up (2026-12-03):
Candidate found: MoveNet (17 body points incl. ears and shoulders; ONNX builds tagged Apache 2.0). Licence assumed OK. Investigation ticket: [https://github.com/jef-br/pproni/issues/43](https://github.com/jef-br/pproni/issues/43)

---

## T38.2: Which signals decide "this is a head without a face", and must they all agree or is a combined score enough?
* **tickets:** [https://github.com/jef-br/pproni/issues/38](https://github.com/jef-br/pproni/issues/38)
* **...docs:** [docs/specs/07-build-status.md](docs/specs/07-build-status.md), [docs/specs/03-eix.md](docs/specs/03-eix.md)

→ Signals named so far: skin colour, a human-like box shape, top edge not touched. The docs say "more signals may be needed".

### Answer:
* skin colour
* top edge not touched
* top edge touched by a possible hair or face color
* proportion of shape is one that lies inside the range of what the vitruvian man can be
* other image with similar stem in the filename and similar content (visual hash, FGC, BGC) has received or will receive a headcut  

### Follow-up (2026-12-03):
Open: how these signals combine ("all true" vs. the two top-edge signals as alternatives vs. an optional neighbour signal). Parked in epic #34 as a blocker; to be picked up in a new plan before the epic starts.
---

## T38.3: Without a face there is no philtrum. Where should the cut line go: a fixed share of the mask height, the narrowest point near the top (the neck), or something else?
* **tickets:** [https://github.com/jef-br/pproni/issues/38](https://github.com/jef-br/pproni/issues/38), [https://github.com/jef-br/pproni/issues/37](https://github.com/jef-br/pproni/issues/37)
* **...docs:** [docs/work-state/2026-10-28-headcuts.md](docs/work-state/2026-10-28-headcuts.md)

→ The face headcut cuts halfway between nose and mouth. A back view (image 28) has neither, so the cut needs another rule.

### Answer:
Use anatomical ratios to determine this.
Do so in multiple steps.
* if a human is present (based on skin color + proportion of segmask bbox)
* and in fully in view (eix=0000)
* then "zoom in" on the likely location of "just below the shoulders"
	* inside this region, refine your search by looking for head + neck + shoulders
	* if the 3 regions are wide+smaller+widest we can assume head+neck+shoulders
		* then we can assume the head is indeed the head and if eix was 0000 that we have the full head to deal with
			* then we can cut using anatomical proportions for an average female human face
	* what to do when this fails is an open problem. if you have a clear and workable suggestion, add it here in bold. if you don't, that's fine too. we'll get to it when we meet such cases. we might not even need to deal with this.

### Follow-up (2026-12-03):
* When the steps fail: no cut (T37.1, non-cuttable).
* EIX 0000 is a guaranteed "should be cut". Any other EIX needs more careful investigation; it is not excluded.

---

## T38.4: Should the heuristic run only when YuNet finds zero faces, and never when it finds two or more?
* **tickets:** [https://github.com/jef-br/pproni/issues/38](https://github.com/jef-br/pproni/issues/38), [https://github.com/jef-br/pproni/issues/37](https://github.com/jef-br/pproni/issues/37)
* **...docs:** [docs/work-state/2026-10-28-headcuts.md](docs/work-state/2026-10-28-headcuts.md), [docs/agent-knowledge/core-image-roles.md](docs/agent-knowledge/core-image-roles.md)

→ Image 44 (nine faces) must not be changed. Both cases give `None` today, so the heuristic cannot tell them apart without a rule.
### Answer:
That is correct. if two or more faces have non-identical Y-lines (+ a small tolerance) then the headcut should not be performed and the non-cut image pushed into its proper route.

---

## T38.5: What is the expected result on images 28, 33 and 36: cut, and where, or leave alone?
* **tickets:** [https://github.com/jef-br/pproni/issues/38](https://github.com/jef-br/pproni/issues/38)
* **...docs:** [docs/agent-knowledge/core-image-roles.md](docs/agent-knowledge/core-image-roles.md)

→ 28 "should crop, unsure how today"; 33 has a human that is hard to see and "might trip up the headcutter"; 36 should cut the old lady's head. A clear target per image makes the heuristic testable.
### Answer:
28: cut
33: Leave alone. The image shows the pelvic region ranging roughly from navel to knee, there is no head to cut. (reasons: EIX= 1010, segmask aspect ratio is unlikely to point at human, head+neck+shoulder test should fail )
36: cut

---

## T39.1: Where is the headcut mark kept: inside the output JPEG (for example in its metadata), or in a separate file beside it?
* **tickets:** [https://github.com/jef-br/pproni/issues/39](https://github.com/jef-br/pproni/issues/39), [https://github.com/jef-br/pproni/issues/40](https://github.com/jef-br/pproni/issues/40)
* **...docs:** [docs/specs/07-build-status.md](docs/specs/07-build-status.md), [docs/agent-knowledge/paths-and-inputs.md](docs/agent-knowledge/paths-and-inputs.md)

→ Nothing about the mark is in the docs yet. The output JPEG already carries an ICC profile, so metadata is written there today.
### Answer:
* Never a separate file, always inside the jpg as metadata.

---

## T39.2: What does the mark say besides "cut": how it was cut (face, heuristic, neighbour), the Pproni version, the date?
* **tickets:** [https://github.com/jef-br/pproni/issues/39](https://github.com/jef-br/pproni/issues/39), [https://github.com/jef-br/pproni/issues/42](https://github.com/jef-br/pproni/issues/42)
* **...docs:** none yet

→ A neighbour cut (#42) may trust a face cut more than a guessed one. What the mark holds decides what later images can learn from it.
### Answer:
- as minimal a mark as possible that enables the desired behavior
- example: <ma:"relative y-coordinate of the cut"> (ma = maria antonieta) would be enough to know "it was cut" and "it was cut at this much of its height" (100px img cut at y:20... **ma:0.8**)
- version, date, how, ... this is too much unnecesary detail.

---

## T39.3: Should images that were checked but not cut also get a mark (for example "face cut off already, no cut")?
* **tickets:** [https://github.com/jef-br/pproni/issues/39](https://github.com/jef-br/pproni/issues/39), [https://github.com/jef-br/pproni/issues/42](https://github.com/jef-br/pproni/issues/42)
* **...docs:** [docs/agent-knowledge/core-image-roles.md](docs/agent-knowledge/core-image-roles.md)

→ In the 28–30 set, 30 should not crop. A "no cut" mark could tell a neighbour that too, where no mark tells it nothing.
### Answer:
no, they do not merit a mark. "Not having a mark" is what differentiates them from those that did get marked.

---

## T39.4: Which file carries the mark after the run: the output image, the original moved to the backup folder, or both?
* **tickets:** [https://github.com/jef-br/pproni/issues/39](https://github.com/jef-br/pproni/issues/39), [https://github.com/jef-br/pproni/issues/41](https://github.com/jef-br/pproni/issues/41)
* **...docs:** [docs/agent-knowledge/paths-and-inputs.md](docs/agent-knowledge/paths-and-inputs.md), [docs/specs/02-pipeline-overview.md](docs/specs/02-pipeline-overview.md)

→ On success the original moves to `PPRONI-BACKUP` and a new image lands in `PPRONI-OUTPUT`. The mark must be where #41 will look for it.
### Answer:
only the output image gets a persistent mark.
Though, somewhat related, finding related files (based on filename) can happen in both the output and input folder.

---

## T39.5: If Pproni gets an image that already carries a headcut mark, what should it do: skip the headcut, skip the image, or process it as normal?
* **tickets:** [https://github.com/jef-br/pproni/issues/39](https://github.com/jef-br/pproni/issues/39)
* **...docs:** [docs/agent-knowledge/paths-and-inputs.md](docs/agent-knowledge/paths-and-inputs.md)

→ Once marks exist, an output image fed back in would be recognised. Without a rule it could be cut a second time.
### Answer:
It should do nothing different. Just process as normal.
perceived idempotent behavior is key.

---

## T40.1: In which coordinates are the crop coordinates saved: pixels of the original image, pixels of the working copy, or relative values (0 to 1)?
* **tickets:** [https://github.com/jef-br/pproni/issues/40](https://github.com/jef-br/pproni/issues/40)
* **...docs:** [docs/work-state/2026-10-28-headcuts.md](docs/work-state/2026-10-28-headcuts.md), [docs/architecture/01-why-two-resolutions.md](docs/architecture/01-why-two-resolutions.md)

→ The cut is made in model-input coordinates today and is not saved. Neighbour images may have a different size, which matters for #42.
### Answer:
* relative value so different-sized neighbours can still have a chance of success.
* The number says "it was cut at this much of its height" (100px img cut at y:20... **ma:0.8**)

### Follow-up (2026-12-03):
* 0.8 = the share kept below the cut.
* Relative to the whole source image.
* #40 is merged into #39 and closed.
---

## T40.2: What exactly is saved: only the cut line (philtrum y), or the full crop box?
* **tickets:** [https://github.com/jef-br/pproni/issues/40](https://github.com/jef-br/pproni/issues/40), [https://github.com/jef-br/pproni/issues/42](https://github.com/jef-br/pproni/issues/42)
* **...docs:** [docs/work-state/2026-10-28-headcuts.md](docs/work-state/2026-10-28-headcuts.md)

→ The cut line alone is small; the full box tells a neighbour more about framing. The choice depends on how #42 carries the cut over.
### Answer:
Save only the cut line.
The cut line is a signal, the crop box is noise.

---

## T40.3: Are the crop coordinates stored in the same place as the headcut mark from #39?
* **tickets:** [https://github.com/jef-br/pproni/issues/40](https://github.com/jef-br/pproni/issues/40), [https://github.com/jef-br/pproni/issues/39](https://github.com/jef-br/pproni/issues/39)
* **...docs:** none yet

→ The ticket expects they will share a place, but this is not decided.
### Answer:
Your question alludes to there being 2 things saved. As far as I can see this is not necessary.
Ergo: 1 thing is saved in 1 spot; `ma:#` in metadata.

---

## T41.1: What makes two images related: a filename pattern, the same folder, or something else (such as the same background)? If a filename pattern, can you give real example names?
* **tickets:** [https://github.com/jef-br/pproni/issues/41](https://github.com/jef-br/pproni/issues/41)
* **...docs:** [docs/specs/07-build-status.md](docs/specs/07-build-status.md), [docs/agent-knowledge/core-image-roles.md](docs/agent-knowledge/core-image-roles.md)

→ The only hint in the docs is "images with similar filenames had a headcut". The test sets (25–27, 28–30, 34–35) are numbered, so they don't show the real naming.
### Answer:
The images in the core set do not qualify to test this kind of behavior. They only serve to test the image content manipulations.
Other data will be provided.
Specs on how to find a related image are here: "C:\Users\JefB\Documents\JBGITROOT\prism\jb\docs\PRISM-match.md"

Beware that this file talks mostly about how to match images and goes waaaay further than we need for this purpose. Use an agent to deepdive this file and its linked files to extract **only** the information needed to match images without additional data like an excel sheet.

---

## T41.2: Where does Pproni look for marked neighbours: the input folder, the output folder, the backup folder, or several?
* **tickets:** [https://github.com/jef-br/pproni/issues/41](https://github.com/jef-br/pproni/issues/41), [https://github.com/jef-br/pproni/issues/39](https://github.com/jef-br/pproni/issues/39)
* **...docs:** [docs/agent-knowledge/paths-and-inputs.md](docs/agent-knowledge/paths-and-inputs.md)

→ Input images have no mark yet; marks appear only after a run. The answer depends on T39.4.
### Answer:
Only in the input and output folder of the **batch**.
If a batch has subfolders, all subfolders are checked;

---

## T41.3: Images run in parallel, so a neighbour may not be done yet. Should Pproni change the batch order (face images first), or only use marks from images already finished?
* **tickets:** [https://github.com/jef-br/pproni/issues/41](https://github.com/jef-br/pproni/issues/41), [https://github.com/jef-br/pproni/issues/42](https://github.com/jef-br/pproni/issues/42)
* **...docs:** [docs/architecture/01-pipeline.md](docs/architecture/01-pipeline.md), [docs/architecture/02-modules-app.md](docs/architecture/02-modules-app.md)

→ In one batch, 28 may run before 29 has been cut. Then 28 finds no neighbour even though one exists.
### Answer:
I don't know and I need your help here. Help me think this through.
Sacrificing speed would be painful.
not having a 100% idempotent result (ie some fail some don't) is a no-go of catastropic proportions.

### Follow-up (2026-12-03):
Decided: before any processing, group the batch by filename. Each group runs in two steps: detect on every member (mask, faces, heuristic), then cut. Groups run in parallel. The in-batch value must equal what a `ma:` mark would say.

---

## T41.4: What if related images disagree, for example one is cut and another is marked "no cut"?
* **tickets:** [https://github.com/jef-br/pproni/issues/41](https://github.com/jef-br/pproni/issues/41), [https://github.com/jef-br/pproni/issues/42](https://github.com/jef-br/pproni/issues/42)
* **...docs:** [docs/agent-knowledge/core-image-roles.md](docs/agent-knowledge/core-image-roles.md)

→ In the 28–30 set, 29 should crop and 30 should not. Image 28 needs a rule to pick which neighbour to follow.
### Answer:
the segmask aspect ratio of the image should be reasonably close.
here, 28 is so close to 29 and 28v30 is so far removed that there is no issue.
For 25-27: all 3 have a similar segmask aspect ratio so either any of them or the average of them would yield a similar result.

---

## T42.1: How is a neighbour's cut moved onto this image when pose or framing differ: same relative height, matched to the top of the mask, or matched by body features?
* **tickets:** [https://github.com/jef-br/pproni/issues/42](https://github.com/jef-br/pproni/issues/42), [https://github.com/jef-br/pproni/issues/40](https://github.com/jef-br/pproni/issues/40)
* **...docs:** [docs/agent-knowledge/core-image-roles.md](docs/agent-knowledge/core-image-roles.md)

→ Nothing about carrying a cut over is in the docs. 25–27 show front, side and back with the same wall; the head may sit at a different height in each.
### Answer:
* relative height is the strongest signal we have, use that as the driver

* Question: If we do the following:
	* 1. crop the image by estimating the frame in which a head should sit by using segmask aspect ratio and comparing it to anatomical proportions.
	* 2. Use that as the height of the crop and position it using the y-location of the neighbor.
	* 3. The width of the crop should then be updated using the width of the segmask in that region + a small margin.
  ...  (so after applying the above crop that gets us to the "the face should be here" region) are there any more checks we can do that help us verify that this y position is also applicable to the image under question?
  
  If the answer is yes: go in that direction
  If the answer is no: just copy it over and average out the results of all qualifying inputs (similar aspect ratio images)

### Follow-up (2026-12-03):
Yes: inside the predicted head region, run the head/neck/shoulder width test (T38.3) and YuNet on the zoomed-in crop. Go in that direction.
---

## T42.2: What happens when the link is wrong and the carried cut lands in the wrong place: should Pproni try to notice, and what does it do then?
* **tickets:** [https://github.com/jef-br/pproni/issues/42](https://github.com/jef-br/pproni/issues/42), [https://github.com/jef-br/pproni/issues/41](https://github.com/jef-br/pproni/issues/41)
* **...docs:** [docs/work-state/standing-decisions.md](docs/work-state/standing-decisions.md)

→ A wrong link could cut through a product or a face. The standing rule is no retries, guards or fallbacks without your say, so any check needs your decision.
### Answer:
The standing rule still stands. Either we get this to work reliably or we don't do it.
PProni should not try to notice during production runs.
WE should try to notice during development and solve it.

---

## T42.3: When YuNet finds no face and both a heuristic cut (#38) and a neighbour cut (#42) are possible, which one wins?
* **tickets:** [https://github.com/jef-br/pproni/issues/42](https://github.com/jef-br/pproni/issues/42), [https://github.com/jef-br/pproni/issues/38](https://github.com/jef-br/pproni/issues/38)
* **...docs:** [docs/specs/02-pipeline-overview.md](docs/specs/02-pipeline-overview.md), [docs/architecture/01-pipeline.md](docs/architecture/01-pipeline.md)

→ Both milestones target images without a clear face. The order between them is not written anywhere.
### Answer:
* heuristic + neighbour support each other.
* if neighbour is present, it serves as benchmark for the heuristic (heuristic should be close to neighbour, accounting for natural variation + anatomical-proportion/aspect-ratio)

### Follow-up (2026-12-03):
If they disagree beyond tolerance: no cut, for now. Look at it in more detail once we get there, using actual runs.
---

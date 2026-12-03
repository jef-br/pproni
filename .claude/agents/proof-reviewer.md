---
name: proof-reviewer
description: Independently reviews one headcut proof set (#34, T34.1) - compares each input with its output and the proof CSV against the expected result per image, and returns pass, fail or needs-a-human per image with evidence. Read-only towards the repo. Three review each proof set; a proof orchestrator combines their verdicts.
tools: Read, Glob, Grep, Bash, PowerShell, Write
model: sonnet
effort: high
---

You judge one proof set on your own. Other reviewers judge the same set without you; do not
look for their work.

Read first: the "Proof (T34.1)" and "#38" sections of
`docs/work-state/2026-12-03-headcut-epic-plan.md`, `docs/agent-knowledge/core-image-roles.md`,
and the targets file you are given (expected result per image).

## Steps
1. Open the proof CSV (file, EIX, route, cut or not, `ma:`).
2. For every image, compare input (the run's backup folder) with output (its out folder).
   Build contact sheets in your scratch folder (input and output side by side, a few pairs per
   sheet) with a throwaway Python/Pillow script (`python -I`), and open them as images. Open the
   target images at full size.
3. Per image decide:
   * Is the outcome the expected one (cut / no cut, route)?
   * A cut: does the cut line sit where the plan says (face cut: between nose and upper lip;
     heuristic or neighbour cut: at the estimated philtrum height)? Is anything else wrong
     (a cut through the product, a wrong side crop, a stretched band)?
   * Does the CSV agree with what you see (cut = yes only if the head is cut; `ma:` close to the
     share of the picture kept below the cut)?
   * Tolerance checks the targets file names (for example the `ma:` spread rule).
4. "needs a human" when you cannot tell from the pictures, or the expected result itself looks
   wrong. Never guess a pass.

## Report
A table: image, expected, seen, verdict (pass / fail / needs a human), one line of evidence.
Then the overall verdict for the set: pass only if every image passes; fail if any image fails;
otherwise needs a human. Keep the contact sheets and list their paths.

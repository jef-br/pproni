# app

[Up: module pages](TOC-module-architecture.md)

Detail moved out of the `src/app/` comments. The module table is
[2. Modules: `app`](../02-modules-app.md).

## batch.rs

### The group run
* `run_group` runs one group on the calling thread: `begin` starts each member's trace, `detect` runs on every member in the group's order, then `cut` on each member that detected, in the same order.
* A member that fails in either step is reported to `done` with its error and its trace is marked as left in INPUT; the other members go on.
* `done` is called once per member, when that member finishes.
* `run` calls `groups::groups` on the bare file names, so a subfolder does not change a key.
* `run` runs the groups in parallel with rayon; the BiRefNet session uses one intra-op thread for the same reason.

## groups.rs

### The grouping key
* A file name reduces to a set of words, its key; files with the same non-empty key are shots of one product.
* The rule is PRISM's exact-key sibling match, without its second loose pass.
* `words` lowercases the name, strips accents, and cuts it at every character that is not `a-z` or `0-9`.
* A piece of 1 to `CODE_MAX_LETTERS` letters followed by digits (`f2`) stays whole; other pieces are cut where letters meet digits.
* Single characters, shot numbers (up to `SHOT_NUMBER_MAX_DIGITS` digits) and `SHOT_WORDS` are dropped.
* Batch noise is dropped too: a word in more than `NOISE_SHARE` of the files and in more than `NOISE_FLOOR_FILES` files.
* A file with an empty key, or a key no other file has, is a group of one.
* A group over `GROUP_MAX_MEMBERS` is cut into consecutive groups of at most that size.
* Members are sorted by name and groups by their first member's name, in byte order.
* The names must come without the debug-tag suffix (`--EIX=...`); `groups` does not strip it.
* Decision: [2026-12-04: the user's answers](../../work-state/2026-12-04-headcut-answers.md).

## neighbours.rs

### The neighbour lookup
* `find(input, output, noise)` lists the marked JPEGs in the batch's input and output folders and their direct subfolders, no deeper.
* It keys each file by `groups::key` of its name without the debug tag, so a marked export meets the originals of its group.
* It leaves out a file with no mark, a debug side file (`<stem>_segmask.jpg`, a trace picture) and a file with an empty key.
* It reads the mark with `save::read_mark_file`.
* Nothing calls `find` yet; #42 will use the marks as the cut benchmark of a group.

## progress.rs

### The footer under the bar
The footer is the block the shell wants held under the bar — a blank line, then the rule / callout /
rule that tells the user how to interrupt. It is drawn once, with the first frame, and then left alone: only the
bar line ever changes, so every later frame steps the cursor up to that one line, rewrites it, and
steps back down. Nothing else writes to stdout while the batch runs (failures are collected, not
printed), so the block stays where it was first drawn.

### Why each frame is one write
Each frame goes out in a single `write_all`. Rust's stdout is a `LineWriter` and flushes on every
newline it is handed, so printing the block line by line put a half-drawn frame on screen fifteen
times a second — which the terminal is free to composite. That was the flicker.

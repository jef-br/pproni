# 2 · Pipeline overview

[Up: table of contents](TOC-specs.md)

Eight stages. The Shot Classifier decides which route an image takes; everything downstream hangs
off that one decision.

| Stage | Does | Status |
|---|---|---|
| **A · Load** | Decode, apply EXIF orientation, read the embedded ICC profile. | `BUILT` |
| **B · Preprocess** | Flatten alpha onto white, colour-manage to sRGB, derive the working-resolution copy, then run the optimiser: colour-balance (Levels, once) then trim crop, producing the image the model sees. Detail in [architecture: why two resolutions](../architecture/01-why-two-resolutions.md). | `BUILT` |
| **C · Classify** | Segment the image the optimiser produced, then decide per edge whether the subject reaches it. Emits the [EIX](03-eix.md) verdict — or no verdict. | `BUILT` |
| **D · Headcut** | Optional. Runs after Framing, on the picture Framing leaves. Cut above the face (found by YuNet, or by the mask's shape when YuNet finds none and the top edge is free), then judge the edges again. The cut is kept only when the cut picture still routes to R1 or R2 (or the uncut picture goes to R3 and the cut picture goes there too), and is not KO. Its own step, not part of Classify. | `ONGOING ` |
| **E · Framing** | Reads the two trims and the mask. White bars on one axis: centre the content. A frame all round: cut it off and judge the edges again. Anything else: leave as it is. | `BUILT` |
| **F · Dispatch** | EIX verdict → one of three routes ([§5](05-routing.md)). | `BUILT` |
| **G · Route** | R1/R2 shape the square; R3 frames it safely. | `BUILT` |
| **H · Export** | Size envelope, then JPEG + ICC (a kept headcut writes its `ma:` mark into the file), then move the original into the backup folder on success. | `BUILT` |

The batch groups images by file name. A group runs on one thread: every member goes through A to E and the face line, then every member goes through D's cut and F to H.

Segmentation produces the mask and the edge verdict in one pass — no intermediate box to find and
then classify.

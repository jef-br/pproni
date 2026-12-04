# core::config

[Up: module pages](TOC-module-architecture.md)

Each constant's unit and owner stay at the constant in `src/core/config.rs`. Where the constants are explained:

* Trim constants (`TRIM_*`): [core::preprocessor::optimizer](core-preprocessor-optimizer.md) and
  [1. Pipeline: why two resolutions](../01-why-two-resolutions.md).
* R1 constants (`R1_*`): [core::processor::routes::center_and_stretch](core-processor-routes-center-and-stretch.md)
  and [spec §5.1](../../specs/05-routing.md).
* Shot classification (`WORKING_SIZE`, `GATE_MARGIN_PX`, `REFINE_*`, `GRAZE_RATIO_MAX`):
  [spec §3](../../specs/03-shot-classifier.md) and [1. Pipeline: why two resolutions](../01-why-two-resolutions.md).
* R2 constants (`R2_*`): [core::shot_classifier::crop_plan](core-shot-classifier-crop-plan.md) and
  [2026-12-02: R2 saliency crop](../../work-state/2026-12-02-r2-saliency-crop.md).
* Mask size (`MASK_*`): [spec §5](../../specs/05-routing.md) and [debug tags](../02-debug-tags.md).
* White bars (`FRAMING_*`): [core::framing](core-framing.md) and
  [Decided 2026-10-21: trims and framing](../../work-state/2026-10-21-trims-and-framing.md).
* Output size (`MIN_SIZE`, `MAX_SIZE`): [core::exporter](core-exporter.md) and [spec §1](../../specs/01-principles.md).
* Edge detector (`T_*`): [core::preprocessor::optimizer](core-preprocessor-optimizer.md) and [core::framing](core-framing.md).
* Headcut on a bars image (`HEADCUT_BARS_MAX_SHORTFALL`, used by `bars_room` in `maria_antonieta`):
  [2026-10-30: headcut on a bars image](../../work-state/2026-10-30-headcut-on-bars-image.md).
* Headcut with two or more faces (`HEADCUT_SAME_HEIGHT_TOLERANCE`, used by `face_cut` in `maria_antonieta`): how much of the
  picture's height the highest and lowest philtrum lines may differ by and still count as one height. It is zero: every line on the same row.
  [2026-12-04: the user's answers](../../work-state/2026-12-04-headcut-answers.md).
* Grouping a batch (`SHOT_WORDS`, `CODE_MAX_LETTERS`, `SHOT_NUMBER_MAX_DIGITS`, `NOISE_SHARE`, `NOISE_FLOOR_FILES`, used by `app::groups`)
  and the group size cap (`GROUP_MAX_MEMBERS`): [app](app.md) and
  [2026-12-04: the user's answers](../../work-state/2026-12-04-headcut-answers.md).
* The no-face heuristic (`HEURISTIC_*`, used by `preprocessor::heuristic`): [core::preprocessor::heuristic](core-preprocessor-heuristic.md). Each constant's comment says whether the plan set it or it is a starting value the user decides.
* Decimals of the `ma:` mark value (`MARK_DECIMALS`, used by `mark_segment` in `save.rs`): [core::exporter](core-exporter.md).
* Output JPEG quality (`JPEG_QUALITY`): [spec §1](../../specs/01-principles.md).
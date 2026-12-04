//! Compile-time tuning constants.

/// JPEG quality for the saved output.
pub const JPEG_QUALITY: u8 = 95;

// ---- Embedded models --------------------------------------------------------------------------
// Where each ONNX model sits, relative to the repo root. A new model gets its path here too.
// These are macros, not `const`s: `include_bytes!` only takes a string literal, and a `const` is
// not one. Use: `include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), model_path!()))`.
// See docs/architecture/05-single-exe.md.

/// The BiRefNet model (`shot_classifier::birefnet`).
macro_rules! birefnet_model_path {
    () => {
        "/models/birefnet_512_nodeform_op19.onnx"
    };
}
pub(crate) use birefnet_model_path;

/// The YuNet face model (`preprocessor::maria_antonieta`, headcuts).
macro_rules! yunet_model_path {
    () => {
        "/models/face_detection_yunet_2026may.onnx"
    };
}
pub(crate) use yunet_model_path;

// ---- Shot classification ----------------------------------------------------------------------
// `GATE_MARGIN_PX` and `REFINE_NARROW_BAND_PX` are in working-resolution pixels, so they are coupled
// to `WORKING_SIZE` — change one and the others shift meaning. R1's flat-edge gradients reuse both
// as original-image pixels, unscaled (docs/architecture/modules/core-processor-routes-center-and-stretch.md).
// See docs/architecture/01-why-two-resolutions.md.

/// Longest side of the working-resolution copy. The segmentation model sees only the optimiser's
/// crop of it.
pub const WORKING_SIZE: u32 = 1024;

/// Pass 1 and 2 band width: an edge is worth refining when foreground appears within this many
/// pixels of it, and it is how far the refinement looks.
pub const GATE_MARGIN_PX: u32 = 20;

/// Pass-2 graze test, narrow band.
pub const REFINE_NARROW_BAND_PX: u32 = 5;

/// Pass-2 graze test threshold on A/B, A the band sized to `REFINE_NARROW_BAND_PX`, B the one sized
/// to `GATE_MARGIN_PX`. Below it, direction changes: it only grazes the edge.
/// At or above it both bands hold the same product width: the product touches the image edge.
/// See docs/architecture/modules/core-shot-classifier-refine.md.
pub const GRAZE_RATIO_MAX: f32 = 0.80;

/// Below this fraction of the frame, a mask is not a subject — unless its longest side reaches
/// `MASK_MIN_LONGEST_SIDE_PX`. See `shotcode::mask_too_small`. JB-calibrated.
pub const MASK_MIN_COVERAGE: f64 = 0.05;

/// A mask under `MASK_MIN_COVERAGE` is still a subject when its longest side, in original pixels,
/// is at least this long: `MIN_SIZE` less R1's margin (800 − 8.4% = 732.8 → 733), so it follows
/// `MIN_SIZE` and `R1_MARGIN`. The user's rule.
/// See docs/work-state/2026-10-29-routing-in-shot-classifier.md.
pub const MASK_MIN_LONGEST_SIDE_PX: u32 = (MIN_SIZE as f64 * (1.0 - R1_MARGIN as f64) + 0.5) as u32;

// ---- Optimiser trim ---------------------------------------------------------------------------
//
// The optimiser's backdrop trim (`preprocessor::optimizer`), so the 512px model sees the product
// larger. Working-resolution pixels or shares. See docs/architecture/01-why-two-resolutions.md.

/// Backdrop samples per edge of the frame, evenly spaced from the edge's start (4: 0, 25, 50 and
/// 75%; 100% is the next edge's 0%).
pub const TRIM_SAMPLES_PER_EDGE: u32 = 4;

/// Outlier drop on the border samples: kept when the L1 colour distance (0 to 765) to the
/// per-channel median is at most `TRIM_OUTLIER_FLOOR + TRIM_OUTLIER_K * MAD`; the `TRIM_MIN_KEEP`
/// closest always stay. See docs/architecture/modules/core-preprocessor-optimizer.md.
pub const TRIM_OUTLIER_FLOOR: u32 = 120;
pub const TRIM_OUTLIER_K: f64 = 1.5;
pub const TRIM_MIN_KEEP: usize = 4;

/// Margin grown on every side of the squared product box: the larger of `TRIM_MARGIN_MIN_PX` and
/// `TRIM_MARGIN_SHARE` of its side (`optimizer::square_crop`).
pub const TRIM_MARGIN_MIN_PX: u32 = 10;
pub const TRIM_MARGIN_SHARE: f64 = 0.10;

/// Trim 2, the control (`optimizer::recheck_box`): it counts as moved when a side of the re-run box
/// differs from trim 1's by MORE than this many pixels — a mono-colour frame (a passe-partout) may
/// sit round the picture. Starting value, to be calibrated.
/// See docs/architecture/01-why-two-resolutions.md.
pub const TRIM_RECHECK_TOLERANCE_PX: u32 = 2;

/// How far, in working pixels, the segmask's box may sit from a trim box and still count as "equal"
/// to it (`core::framing`): the mask's own edge is only good to a few pixels. Starting value.
pub const TRIM_SEGMASK_TOLERANCE_PX: u32 = 8;

/// `core::framing`: trim 1 only counts as padding on ONE axis (white bars) when the other axis loses
/// no more than this share of its length, summed over both its sides. Starting value.
pub const FRAMING_OTHER_AXIS_SLACK: f32 = 0.02;

/// `core::framing`: bars are padding only when the thinner cut side is at least this share of the
/// thicker (padding is added evenly; backdrop round an off-centre product is not). Starting value.
/// See docs/work-state/2026-10-21-trims-and-framing.md.
pub const FRAMING_BARS_SYMMETRY: f32 = 0.3;

/// `core::framing`: trim 1's box counts as square when its sides differ by no more than this share
/// of the longer one. Starting value.
pub const FRAMING_SQUARE_TOLERANCE: f32 = 0.02;

/// Pass-2 safety margin excluded around the mask when sampling background colour.
pub const REFINE_SAFETY_PX: u32 = 10;

/// Pass-2 context grown around the band-intersection region before cropping, so the colour
/// samplers have enough pixels to work with.
pub const REFINE_CONTEXT_PX: u32 = 30;

// ---- Output envelope --------------------------------------------------------------------------
//
// Applied by the exporter, which every route ends at, so no route can bypass it. The scale is
// uniform, so a square in stays a square out.

/// Minimum output square side.
pub const MIN_SIZE: u32 = 800;
/// Maximum output square side.
pub const MAX_SIZE: u32 = 2000;
/// The most the exporter may scale a source up, as a fraction (ticket #28). A source that cannot
/// reach `MIN_SIZE` within `1 + UPSCALE_MAX` is KO. See docs/specs/05-routing.md.
pub const UPSCALE_MAX: f32 = 0.40; // Max upscaling factor

// ---- R1 · Center & Stretch --------------------------------------------------------------------

/// Margin R1 leaves around the subject, as a fraction of the square's side: an axis with both sides
/// free needs `extent * (1 + R1_MARGIN)`, 4.2% a side. The square is the larger of the two axes'
/// needs (`shot_classifier::plan::SquarePlan::new`). See docs/specs/05-routing.md §5.1.
pub const R1_MARGIN: f32 = 2.0 * 0.042;

/// Standard deviation of the per-channel noise added to a flat BGC/white fill, so a line with no
/// background left to stretch does not read as a dead-flat seam against its JPEG-noisy neighbours.
pub const R1_INPAINT_NOISE_SIGMA: f32 = 2.0;

// ---- R1 · mask-aware fill ----------------------------------------------------------------------
//
// Drive the segmask-aware stretch (`center_and_stretch::compose`). Working values: the user allows
// tuning when an image shows a problem. See docs/work-state/2026-10-21-trims-and-framing.md.

/// The product-to-background distance the fill uses, in
/// *working*-resolution pixels (scaled at use). The silhouette grown by it is the product band,
/// never a stretch source. See docs/architecture/modules/core-processor-routes-center-and-stretch.md.
pub const R1_FILL_SOURCE_CLEARANCE_WORKING_PX: u32 = GATE_MARGIN_PX;

/// How fast the product band's edge may move from one line to the next, in pixels per line (1 is a
/// 45° slope). The band is only widened, so it still covers the product, until no edge moves faster;
/// this stops a visible step where a second object starts a few lines after the first.
/// See docs/work-state/2026-10-21-fixes-after-review.md.
pub const R1_BAND_SLOPE_PX_PER_LINE: u32 = 1;

// ---- R1 · flat background: the stretch and the edge gradients -----------------------------------
//
// `center_and_stretch::flatness` decides whether the background is flat. On a flat one the stretch
// starts from the subject's box and `center_and_stretch::gradients` fades the invented edges into one
// flat colour; on a textured one neither happens. Reuses `GATE_MARGIN_PX`, `REFINE_NARROW_BAND_PX`,
// `R1_MARGIN` and `R1_FILL_SOURCE_CLEARANCE_WORKING_PX`.
// See docs/work-state/2026-11-13-flat-edge-gradients.md.

/// Side of one block of the flatness measure, in working-resolution pixels (the mask's own size).
pub const R1_FLAT_BLOCK_PX: u32 = 24;

/// A block is rough when the standard deviation of its pixels' luma, after the slow changes are taken
/// out, is above this (0..255). Slow changes are what a Gaussian of `R1_FLAT_SLOW_SIGMA` keeps.
pub const R1_FLAT_BLOCK_STD: f32 = 2.0;

/// Sigma, in working-resolution pixels, of the Gaussian whose result counts as a slow change.
pub const R1_FLAT_SLOW_SIGMA: f32 = 8.0;

/// A block counts only when no mask pixel lies within this many working-resolution pixels of it: the
/// clearance round the product plus 3 px, so the product's own edge never reads as texture.
pub const R1_FLAT_BLOCK_GAP_PX: u32 = R1_FILL_SOURCE_CLEARANCE_WORKING_PX + 3;

/// The background is flat when at most this share of the counted blocks is rough. Measured on the core
/// set: the images that should be flat reach 0.05 at most, the textured ones start at 0.20.
pub const R1_FLAT_ROUGH_SHARE_MAX: f32 = 0.10;

/// The bottom gradient reaches full colour this share of the subject box's height below the box
/// (at least `GATE_MARGIN_PX`, at most the border). The user's value, from the 104388851 targets.
pub const R1_FLAT_EDGE_FADE_SHARE: f32 = 0.25;

// ---- R1 · grazed edges: the second test and the patch fill -------------------------------------
//
// `center_and_stretch::grazes` leaves the lines the product grazes unstretched. A flat edge fills them
// with a plain colour or ramp; any other edge hands them to `center_and_stretch::patch`.
// See docs/work-state/2026-11-13-flat-edge-gradients.md.

/// Second test, the edge counts as flat (no variance) when its outermost pixel line, safe lines only,
/// spans at most this many levels (0..255) between its 5th and 95th percentile. 3 was proposed on
/// 2026-11-18 and confirmed by the user on 2026-11-20; the cores' flat edges measure 0 to 13.
pub const R1_GRAZE_FLAT_TOLERANCE: u32 = 3;

/// Side of the patch the fill copies, in canvas pixels (odd).
pub const R1_PATCH_PX: usize = 11;

/// How far from a gap the fill looks for source patches, in canvas pixels.
pub const R1_PATCH_SEARCH_HALO_PX: usize = 500;

/// How many random source patches are tried per target patch, besides the offsets of the last patches.
pub const R1_PATCH_CANDIDATES: usize = 4000;

/// A gap's pixel is dropped from the patch context this many canvas pixels round the product (its own
/// anti-aliased edge).
pub const R1_PATCH_PRODUCT_EDGE_PX: u32 = 2;

// ---- R1 · the solid-background look (creased flat backgrounds) ---------------------------------
//
// `center_and_stretch::solid`. Used when the flat gate says flat, no background colour was found, a
// flagged edge has grazed lines, and the background is creased. The sizes are shares of the canvas, in
// the mask's pixels. See docs/work-state/2026-11-13-flat-edge-gradients.md.

/// The background is creased when its steepest step (the 99th percentile of the difference between
/// adjacent luma pixels, after a 1 px blur, on the mask's grid) is above this. Core 34's smooth floor
/// measures 0.36, 51's creases 0.64, the loafers' 0.62; a cut at 0.5 is the user's choice of 2026-11-19.
pub const R1_SOLID_CREASE_STEP: f32 = 0.5;

/// The product's margin and feather, in mask pixels.
pub const R1_SOLID_MARGIN_PX: usize = 1;
pub const R1_SOLID_FEATHER_SIGMA: f32 = 0.5;

/// The shadow band: the mask moves down by this share of the grid's side (also the length of the
/// blur down), then a Gaussian of `R1_SOLID_BLUR_SIGMA_SHARE`. 40 px and 20 px on a 2000 px output.
pub const R1_SOLID_SHADOW_SHARE: f32 = 0.02;
pub const R1_SOLID_BLUR_SIGMA_SHARE: f32 = 0.01;

/// The band is off down to this share of the mask's height and fully on from the second share.
pub const R1_SOLID_RAMP_START: f32 = 0.33;
pub const R1_SOLID_RAMP_END: f32 = 0.66;

// ---- R2 · Crop square (ticket #28) -------------------------------------------------------------
//
// `shot_classifier::crop_plan` places R2's square on the saliency map (`shot_classifier::saliency`);
// `processor::routes::crop_square` cuts it and stretches the background. See ticket #28.

/// Longest side of the saliency map, in pixels (spectral residual works on a small copy).
pub const R2_SALIENCY_SIDE: u32 = 64;

/// Sigma, in saliency-map pixels, of the Gaussian that smooths the saliency map.
pub const R2_SALIENCY_BLUR_SIGMA: f32 = 3.0;

/// A map pixel is salient when its value is above this many times the map's mean. 4, not 3: at 3
/// the region on image 6 reaches into the grey corner and the square misses the jewel.
pub const R2_SALIENCY_THRESHOLD_X_MEAN: f32 = 4.0;

/// The most of the salient region (MSR) a real-pixel square may cut off before R2 adds canvas
/// instead. The user's value, 2026-12-01.
pub const R2_LOSS_MAX: f32 = 0.20;

/// The most a background band may be stretched to fill the new canvas: `(band + ext) / band` is at
/// most `1 + R2_STRETCH_MAX`. Never exceeded. The user's value, 2026-12-01.
pub const R2_STRETCH_MAX: f32 = 0.42;

// ---- Per-edge trim + texture detector (textured scenes with flat bars) --------------------------
//
// A preprocessor-stage primitive, upstream of the mask. Working values, tuned only when an image shows a problem.

/// Max per-channel span (0..255) across one edge's kept border samples
/// for that edge to count as `flat`.
pub const T_EDGE_FLAT: u16 = 12;

/// Mean high-pass response (0..255) outside the subject proxy above which the trimmed background
/// reads as *textured* (a scene R1 reframes) rather than flat (left to `core::framing`).
pub const T_TEXTURE_HIGHPASS: f32 = 12.5;

/// Seam-carve perceptual quality gate (the reframe's second choice). The max mean per-pixel energy
/// (forward-difference luma gradient `|dL/dx| + |dL/dy|`, 0..~510) of the seams a round inserts.
/// Above it there is no low-energy corridor to grow through, so the carve would visibly warp and
/// `extend::seam_carve_to_square` rejects — the chain falls through to white-pad.
pub const R1_SEAM_CARVE_MAX_SEAM_ENERGY: f32 = 24.0;

/// Headcut on a bars image: the room below the cut may fall short of the mask's width by at most this
/// share, or no headcut is done and the bars rule centres the whole picture. The user's value, settled;
/// never change unasked. See docs/work-state/2026-10-30-headcut-on-bars-image.md.
pub const HEADCUT_BARS_MAX_SHORTFALL: f32 = 0.25;

/// Headcut with two or more faces: their philtrum lines count as one height when the highest and the
/// lowest differ by at most this share of the picture's height (the picture after framing); the cut
/// is then at their mean. 0 = every face's line on the same row, exact equality. User's value, 2026-12-04.
/// See docs/work-state/2026-12-03-headcut-epic-plan.md.
pub const HEADCUT_SAME_HEIGHT_TOLERANCE: f32 = 0.0;

// The no-face heuristic (`preprocessor::heuristic`): every number it uses. "Plan value": the plan
// sets it; the rest are starting values the user decides. See docs/work-state/2026-12-03-headcut-epic-plan.md.

/// First search band: crown down to this share of the mask box height. Plan value.
pub const HEURISTIC_FIRST_BAND_SHARE: f32 = 0.40;

/// Once the head is found, the band reaches crown + this many head heights. Plan value.
pub const HEURISTIC_BAND_HEADS: f32 = 2.0;

/// Rows in the centred moving average of the width profile; odd. Starting value, user's call.
pub const HEURISTIC_SMOOTH_ROWS: usize = 5;

/// Neck dip: width at or below this share of the head width. Starting value, user's call.
pub const HEURISTIC_NECK_MAX_SHARE: f32 = 0.85;

/// Shoulders start at this x head width. Plan value; calibration keeps it within 1.33 to 2.0.
pub const HEURISTIC_SHOULDER_RATIO: f32 = 1.5;

/// Chin = narrowest neck row + this share of head height (< 1). Starting value, user's call.
pub const HEURISTIC_CHIN_BELOW_NECK_SHARE: f32 = 0.10;

/// Long hair, no neck dip: head height = (shoulder row - crown) / this. Plan value.
pub const HEURISTIC_HEADS_TO_SHOULDERS: f32 = 1.4;

/// Hair: at least this share of brightness steps run along x. Starting value, user's call.
pub const HEURISTIC_HAIR_MIN_X_SHARE: f32 = 0.6;

/// Cut row = crown + this x (chin - crown), from docs/humpropcalc.jpg. Plan's starting value.
pub const HEURISTIC_PHILTRUM_SHARE: f32 = 0.74;

/// Lowest mask box height / width counted as human. Starting value, user's call.
pub const HEURISTIC_HUMAN_ASPECT_MIN: f32 = 0.5;

/// Highest mask box height / width counted as human. Starting value, user's call.
pub const HEURISTIC_HUMAN_ASPECT_MAX: f32 = 7.0;

/// Decimals of the headcut mark's value in the export (`ma:0.8000`). Starting value, user's call.
/// See docs/work-state/2026-12-03-headcut-epic-plan.md.
pub const MARK_DECIMALS: usize = 4;

// ---- Batch grouping ---------------------------------------------------------------------------
// How `app::groups` reduces a file name to its key. The rule is PRISM's exact-key sibling match.

/// Words that name the shot, not the product: never part of a grouping key. PRISM's list, user's call.
pub const SHOT_WORDS: &[&str] = &[
    "front",
    "back",
    "side",
    "top",
    "detail",
    "ret",
    "retouch",
    "retouched",
    "copy",
];

/// Most letters a code may start with: `f2` and `p213662` stay whole, `det0` is cut into `det`
/// and `0`. PRISM's value, user's call.
pub const CODE_MAX_LETTERS: usize = 2;

/// Most digits of a shot number (`_2`, ` (2)`, `543`). Shot numbers are dropped; longer numbers (a
/// year, a 7-8 digit stem) stay in the key. PRISM's value, user's call.
pub const SHOT_NUMBER_MAX_DIGITS: usize = 3;

/// Batch noise (a brand, a collection): a word carried by more than `NOISE_SHARE` of the batch's
/// files and by more than `NOISE_FLOOR_FILES` files. PRISM's values, user's call.
pub const NOISE_SHARE: f64 = 0.5;
pub const NOISE_FLOOR_FILES: usize = 10;

/// Most files in one group: a bigger one is cut into consecutive groups of at most this many.
/// User's value, 2026-12-04.
pub const GROUP_MAX_MEMBERS: usize = 15;

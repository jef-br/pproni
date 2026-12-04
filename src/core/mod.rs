//! Imaging core: load → preprocess → classify → frame → route (the classifier's last step) → export.

pub mod config;
pub mod exporter;
pub mod framing;
pub mod options;
pub mod preprocessor;
pub mod processor;
pub mod runtime;
pub mod shot_classifier;
pub mod trace;

use options::Options;
use preprocessor::{maria_antonieta, Framing, Prepared, Trims};
use shot_classifier::geometry::Rect;
use shot_classifier::{Edge, Instance, Mask, ShotClassification};
use std::path::Path;

/// Full per-file pipeline.
pub fn process_file(input: &Path, output: &Path, backup: &Path, options: &Options) -> Result<(), String> {
    let mut trace = trace::begin(output);
    trace.record(|r| {
        r.filename = input.file_name().map(|n| n.to_string_lossy().into_owned());
        r.headcut_on = options.enable_headcuts;
    });
    let done = detect(input, options, &mut trace).and_then(|detected| cut(detected, input, output, backup, &mut trace));
    // An image the batch leaves in INPUT (too small, nothing but backdrop): its unreached stage
    // pictures say so.
    if done.is_err() {
        trace.record(|r| r.left_in_input = true);
    }
    done
}

/// What [`detect`] found out about one image, everything [`cut`] needs.
pub struct Detected {
    /// The picture after framing (bars centred or frame peeled), both resolutions. Its `original` is
    /// empty: [`detect`] dropped it to hold memory down and [`cut`] builds it again, see `peeled`.
    pub prep: Prepared,
    /// The crop (`original` coordinates, of the picture as decoded) the framing peel made of
    /// `original`; `None` when it did not peel. [`cut`] applies it to the rebuilt picture.
    pub peeled: Option<Rect>,
    /// The verdict and mask; `None` = the model run returned an error, so the image goes down R3.
    pub classified: Option<(ShotClassification, Mask)>,
    /// The headcut's input; `None` when headcuts are off or there is no verdict.
    pub face: Option<Face>,
}

/// The headcut's input, found by [`detect`] on the picture after framing.
pub struct Face {
    /// The picture `maria_antonieta` sees, `working` coordinates: the whole picture, or the content
    /// box (white bars) or the letterbox's keep box on a bars image.
    pub content: Rect,
    /// The image has bars.
    pub bars: bool,
    /// The cut line, a row of `content`; `None` for no cut.
    pub cut_y: Option<u32>,
}

/// First half of the per-file pipeline: decode, mask, EIX, the KO checks, the framing step and, when
/// headcuts are on, the face line. `Err` takes out this image only.
/// See docs/work-state/2026-12-03-headcut-epic-plan.md.
pub fn detect(input: &Path, options: &Options, trace: &mut trace::Session) -> Result<Detected, String> {
    let mut prep = preprocessor::prepare(input, options, trace)?;
    // KO: too small to process, so it fails and the batch leaves it in INPUT.
    // See docs/specs/05-routing.md.
    check_ko("source image", prep.original.width().max(prep.original.height()), UPSCALE)?;
    check_ko("trimmed image", longest_in_original(&prep, prep.trims.first), UPSCALE)?;
    let mut classified = classify(&prep, trace);
    if let Some((class, mask)) = &classified {
        check_mask_ko(&prep, class, mask)?;
    }

    // Framing: is what trim 1 cut off padding (bars, centred by R1) or a frame (peeled here, the edge
    // check re-run, no second model run)? See docs/architecture/02-modules-core.md.
    let decision = classified.as_ref().map(|(class, mask)| {
        framing::decide(
            prep.working.dimensions(),
            prep.trims.first,
            prep.trims.second,
            class.touches_edges.len(),
            mask_bounds(mask),
        )
        .0
    });
    let mut peeled = None;
    match decision {
        Some(framing::Decision::Centre(content)) => prep.framing = Framing::CentreContent(content),
        Some(framing::Decision::Peel(first)) => {
            if let Some((_, mask)) = &classified {
                // Trim 1 can stop inside a frame the product runs into; go on while it is still frame.
                let frame = framing::deepen_peel(&prep.working, mask, first, framing::border_colour(&prep.working));
                let instance = Instance {
                    mask: mask.cropped(frame),
                    bbox: Rect { x: 0, y: 0, w: frame.w, h: frame.h },
                    class_id: 0,
                    confidence: 1.0,
                };
                peeled = Some(original_box(prep.original.dimensions(), prep.working.dimensions(), frame));
                prep = peel(&prep, frame);
                classified = Some(judge(&prep, instance, trace));
            }
        }
        _ => {}
    }

    // The face line (`maria_antonieta`), on the picture after framing.
    let face = if options.enable_headcuts { face_line(&prep, &classified, trace) } else { None };
    // The full-size picture is not needed again until `cut`, which builds it from the file again;
    // dropping it holds a group's memory near one image's.
    prep.original = image::RgbImage::new(0, 0);
    Ok(Detected { prep, peeled, classified, face })
}

/// Second half of the per-file pipeline: the headcut's cut when [`detect`] found a line, then colours,
/// route and export.
pub fn cut(detected: Detected, input: &Path, output: &Path, backup: &Path, trace: &mut trace::Session) -> Result<(), String> {
    let Detected { mut prep, peeled, mut classified, face } = detected;
    // The picture `detect` dropped, built again as `preprocess` built it, then cropped as the peel did.
    prep.original = preprocessor::rebuild_original(input)?;
    if let Some(b) = peeled {
        prep.original = image::imageops::crop_imm(&prep.original, b.x, b.y, b.w, b.h).to_image();
    }
    let (mark, to_r3) = match face {
        Some(face) => match headcut(&mut prep, &mut classified, &face, trace)? {
            Some((share, to_r3)) => (Some(share), to_r3),
            None => (None, false),
        },
        None => (None, false),
    };

    // BGC/FGC, sampled once on every image with a verdict (R1 holds every pixel it invents to the
    // BGC), shared by the stage-90 log, the exporter's filename tag and R1.
    let colors = classified.as_ref().map(|(_, mask)| exporter::colors::sample(&prep.working, mask));
    let bgc = colors
        .as_ref()
        .and_then(|c| c.bgc.as_deref())
        .and_then(exporter::colors::parse_hex);
    let shot = classified
        .as_ref()
        .map(|(class, mask)| shot_classifier::route::Shot { class, mask, bgc });
    let mut decision = shot_classifier::route::decide(&prep, shot);
    // R3 to R3: the cut picture goes to R3 whatever its verdict routes to; the routes know nothing of it.
    if to_r3 {
        decision.route = shot_classifier::route::Route::Fallback;
    }
    trace_stage_90(&prep, shot.as_ref(), &decision, colors.as_ref(), trace);
    let img = shot_classifier::route::send(&prep, shot, &decision.route, trace);
    let shot = classified
        .as_ref()
        .zip(colors.as_ref())
        .map(|((class, mask), colors)| exporter::ShotInputs {
            working: &prep.working,
            mask,
            class,
            colors,
        });
    exporter::export(&img, output, input, backup, shot, mark, trace)
}

/// The picture cropped to `frame` (`working` coordinates): both resolutions, so R1 and the edge check
/// see the picture without the frame. The model's crop and the trims are spent, and the bar detector's
/// box was in the old coordinates, so they are cleared.
fn peel(prep: &Prepared, frame: Rect) -> Prepared {
    let b = original_box(prep.original.dimensions(), prep.working.dimensions(), frame);
    let original = image::imageops::crop_imm(&prep.original, b.x, b.y, b.w, b.h).to_image();
    let working = image::imageops::crop_imm(&prep.working, frame.x, frame.y, frame.w, frame.h).to_image();
    let crop = Rect { x: 0, y: 0, w: working.width(), h: working.height() };
    Prepared {
        original,
        working,
        model_input: image::RgbImage::new(1, 1),
        crop,
        trims: Trims::NONE,
        framing: Framing::Free,
        letterbox: None,
    }
}

/// `frame` (`working` coordinates) as a box of the `original` picture, both given as (width, height):
/// one scale factor per axis, rounded to whole pixels and kept inside the picture.
fn original_box(original: (u32, u32), working: (u32, u32), frame: Rect) -> Rect {
    let ((ow, oh), (ww, wh)) = (original, working);
    let (fx, fy) = (ow as f32 / ww.max(1) as f32, oh as f32 / wh.max(1) as f32);
    let x0 = ((frame.x as f32 * fx).round() as u32).min(ow.saturating_sub(1));
    let y0 = ((frame.y as f32 * fy).round() as u32).min(oh.saturating_sub(1));
    let x1 = (((frame.x + frame.w) as f32 * fx).round() as u32).clamp(x0 + 1, ow);
    let y1 = (((frame.y + frame.h) as f32 * fy).round() as u32).clamp(y0 + 1, oh);
    Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
}

/// Run the shot classifier, once: the model sees the optimiser's crop (trim 1's), the edge checks the
/// true-colour image. The mask comes out with the verdict for the exporter's debug tags.
///
/// `None` means no verdict: the model run on this image returned an error, not a batch error:
/// `shot_classifier::route` sends it down R3, which frames it without knowing where the subject is.
/// The error text goes into the image's `log.txt` (debug mode only), under block 12.
/// See docs/architecture/01-why-classification-is-optional.md.
fn classify(prep: &Prepared, trace: &mut trace::Session) -> Option<(ShotClassification, Mask)> {
    use crate::core::shot_classifier::{CroppedModel, SegmentationModel};

    // The model is shown only the optimiser's crop; its mask is put back into the full working frame.
    let found = model()
        .and_then(|m| CroppedModel::new(m, prep.working.dimensions(), prep.crop).segment(&prep.model_input, trace));
    let instances = match found {
        Ok(instances) => instances,
        Err(e) => {
            trace.record(|r| r.model_error = Some(e));
            return None;
        }
    };
    let instance = instances.into_iter().next()?;
    Some(judge(prep, instance, trace))
}

/// The edge verdict for one instance: pass 1 gate, pass 2 refinement. Needs no model.
fn judge(prep: &Prepared, instance: Instance, trace: &mut trace::Session) -> (ShotClassification, Mask) {
    use crate::core::shot_classifier::{classify_instance, RefineParams, RefinementInput};

    let input = RefinementInput {
        working_image: &prep.working,
        original_image: &prep.original,
        instance: &instance,
    };
    let params = RefineParams {
        band_px: config::GATE_MARGIN_PX,
        safety_px: config::REFINE_SAFETY_PX,
        context_px: config::REFINE_CONTEXT_PX,
        narrow_band_px: config::REFINE_NARROW_BAND_PX,
        graze_ratio_max: config::GRAZE_RATIO_MAX,
    };
    let class = classify_instance(&input, config::GATE_MARGIN_PX, params, trace);
    // The final mask's numbers: a peel or headcut judges again, and its numbers replace the first's.
    trace.record(|r| {
        r.mask_coverage = Some(trace::coverage_pct(&instance.mask));
        r.mask_aspect = mask_bounds(&instance.mask).map(|b| b.w as f64 / b.h as f64);
    });
    (class, instance.mask)
}

/// The face line, in [`detect`]: `maria_antonieta` finds the cut line on the picture after framing.
/// `None` when there is no verdict, so no headcut.
fn face_line(
    prep: &Prepared,
    classified: &Option<(ShotClassification, Mask)>,
    trace: &mut trace::Session,
) -> Option<Face> {
    let (class, mask) = classified.as_ref()?;
    // `maria_antonieta` never sees bars: on a bars image it gets only the content box (white bars)
    // or the letterbox's keep box; what the cut keeps is offset back by it.
    let (content, bars) = match (prep.framing, prep.letterbox) {
        (Framing::CentreContent(content), _) => (content, true),
        (Framing::Free, Some(keep)) => (inside_in_working(prep, keep), true),
        (Framing::Free, None) => (Rect { x: 0, y: 0, w: prep.working.width(), h: prep.working.height() }, false),
    };
    let picture = image::imageops::crop_imm(&prep.working, content.x, content.y, content.w, content.h).to_image();
    let top_free = !class.touches_edges.contains(&Edge::Top);
    let cut_y = maria_antonieta::cut_line(&picture, &mask.cropped(content), bars, top_free, trace);
    Some(Face { content, bars, cut_y })
}

/// The headcut step, in [`cut`]: given the cut line, `maria_antonieta` finds what the cut keeps and
/// the verdict the cut picture is routed on; this cuts (`peel`, then `judge`). The cut is kept when
/// there is such a verdict; with none, `prep` and `classified` go on as they were. `Err`: a kept
/// cut fails the KO checks (too small), which fails the image as any KO does. Returns, when the cut
/// is kept, the mark for the export (the share of the picture after framing that lies below the
/// cut, [`kept_share`]) and whether the cut picture is forced to R3 (R3 to R3); `None` for no cut.
/// See docs/work-state/2026-12-03-headcut-epic-plan.md.
fn headcut(
    prep: &mut Prepared,
    classified: &mut Option<(ShotClassification, Mask)>,
    face: &Face,
    trace: &mut trace::Session,
) -> Result<Option<(f32, bool)>, String> {
    let Some((_, mask)) = classified.as_ref() else { return Ok(None) };
    let content = face.content;
    let Some(cut_y) = face.cut_y else { return Ok(None) };
    let keep = maria_antonieta::square_frame(content.w, content.h, cut_y);
    let share = kept_share(content.h, keep);
    let frame = Rect { x: content.x + keep.x, y: content.y + keep.y, ..keep };
    let instance = Instance {
        mask: mask.cropped(frame),
        bbox: Rect { x: 0, y: 0, w: frame.w, h: frame.h },
        class_id: 0,
        confidence: 1.0,
    };

    // The uncut picture and verdict move aside, never copied, and come back if the cut is not kept;
    // so do the log rows the trial `judge` overwrites, so an uncut image logs as without headcuts.
    let mut logged = None;
    trace.record(|r| logged = Some((r.eix.clone(), r.mask_too_small, r.mask_coverage, r.mask_aspect)));
    let cut = peel(prep, frame);
    let uncut = (std::mem::replace(prep, cut), std::mem::replace(classified, None));
    let (judged, cut_mask) = judge(prep, instance, trace);
    let route_of = |verdict: &ShotClassification| {
        let shot = shot_classifier::route::Shot { class: verdict, mask: &cut_mask, bgc: None };
        shot_classifier::route::decide(prep, Some(shot)).route
    };
    // The route the picture takes without the cut, decided as `cut` decides it.
    let verdict = uncut.1.as_ref().and_then(|(before, before_mask)| {
        let uncut_route = || {
            let shot = shot_classifier::route::Shot { class: before, mask: before_mask, bgc: None };
            shot_classifier::route::decide(&uncut.0, Some(shot)).route
        };
        maria_antonieta::cut_verdict(before, &judged, (frame.w, frame.h), route_of, uncut_route)
    });
    match verdict {
        Some(verdict) => {
            // A kept cut that is too small fails the whole image.
            check_ko("cut image", prep.original.width().max(prep.original.height()), UPSCALE)?;
            check_mask_ko(prep, &verdict.verdict, &cut_mask)?;
            // The log's EIX is the verdict the cut picture is routed on, as in the file name's tag.
            let eix = shot_classifier::shotcode::eix_bits(&verdict.verdict.touches_edges);
            trace.record(|r| r.eix = Some(eix));
            *classified = Some((verdict.verdict, cut_mask));
            Ok(Some((share, verdict.to_r3)))
        }
        None => {
            (*prep, *classified) = uncut;
            if let Some(logged) = logged {
                trace.record(|r| (r.eix, r.mask_too_small, r.mask_coverage, r.mask_aspect) = logged);
            }
            Ok(None)
        }
    }
}

/// The mark's value: the rows `keep` (the square frame rule's result) takes below the cut, over the
/// `picture_h` rows of the picture after framing (bars and frames gone). The rule's side crop
/// changes the width only, so it does not change the value.
fn kept_share(picture_h: u32, keep: Rect) -> f32 {
    keep.h as f32 / picture_h as f32
}

/// `r` (`original` coordinates) in `working` coordinates, rounded inward so it takes in no pixel
/// outside `r`.
fn inside_in_working(prep: &Prepared, r: Rect) -> Rect {
    let (ow, oh) = prep.original.dimensions();
    let (ww, wh) = prep.working.dimensions();
    let start = |v: u32, to: u32, from: u32| (v as u64 * to as u64).div_ceil(from.max(1) as u64) as u32;
    let end = |v: u32, to: u32, from: u32| (v as u64 * to as u64 / from.max(1) as u64) as u32;
    let (x0, y0) = (start(r.x, ww, ow), start(r.y, wh, oh));
    let (x1, y1) = (end(r.x + r.w, ww, ow), end(r.y + r.h, wh, oh));
    Rect { x: x0, y: y0, w: x1.saturating_sub(x0), h: y1.saturating_sub(y0) }
}

/// The tight box around everything the mask marks, or `None` for an empty mask.
fn mask_bounds(mask: &Mask) -> Option<Rect> {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
    for y in 0..mask.height {
        for x in 0..mask.width {
            if mask.get(x, y) {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    (x0 != u32::MAX).then(|| Rect::from_bounds(x0, y0, x1, y1))
}

/// The most the exporter may scale a source up.
const UPSCALE: f32 = 1.0 + config::UPSCALE_MAX;

/// KO: `Err` unless `longest_px` (full-resolution pixels) × `factor` reaches `MIN_SIZE`.
fn check_ko(what: &str, longest_px: u32, factor: f32) -> Result<(), String> {
    let reach = longest_px as f32 * factor;
    if reach < config::MIN_SIZE as f32 {
        return Err(format!(
            "too small (KO): {what} longest side {longest_px} px × {factor:.3} = {reach:.0} px, under MIN_SIZE {} px",
            config::MIN_SIZE
        ));
    }
    Ok(())
}

/// KO on the segmask's box, counting R1's margin round it. A mask R2 already takes as too small (an
/// empty one included) is not checked: it goes to R2 as before, and only the trimmed image's size
/// counts for it.
fn check_mask_ko(prep: &Prepared, class: &ShotClassification, mask: &Mask) -> Result<(), String> {
    if class.mask_too_small {
        return Ok(());
    }
    match mask_bounds(mask) {
        Some(b) => check_ko("segmask", longest_in_original(prep, b), UPSCALE * (1.0 + config::R1_MARGIN)),
        None => Ok(()),
    }
}

/// `r`'s longest side (`working` coordinates) in `original` pixels.
fn longest_in_original(prep: &Prepared, r: Rect) -> u32 {
    let original = prep.original.width().max(prep.original.height()) as f32;
    let working = prep.working.width().max(prep.working.height()).max(1) as f32;
    (r.w.max(r.h) as f32 * original / working).round() as u32
}

/// The one shared model instance.
///
/// `batch::run` fans `process_file` across cores with rayon, so this must not load per image — the
/// session is ~180MB. Loaded once on first use; the outcome is cached either way.
fn model() -> Result<&'static shot_classifier::BiRefNetModel, String> {
    use shot_classifier::{BiRefNetConfig, BiRefNetModel};
    use std::sync::OnceLock;

    static MODEL: OnceLock<Result<BiRefNetModel, String>> = OnceLock::new();
    MODEL
        .get_or_init(|| {
            // The embedded runtime is unpacked first: `ort`'s loader needs a path.
            // See docs/architecture/05-single-exe.md.
            BiRefNetModel::init_runtime(runtime::onnxruntime_dylib()?)?;
            BiRefNetModel::load(BiRefNetConfig::default())
        })
        .as_ref()
        .map_err(|e| e.clone())
}

/// Stage 90: "what we know" about the image, from which the route is picked. An absent value (no
/// bbox, no plan, no overhang) is not drawn and shows as `_` in the log; the header names the route
/// that runs.
/// See docs/architecture/modules/core-trace.md.
fn trace_stage_90(
    prep: &Prepared,
    shot: Option<&shot_classifier::route::Shot<'_>>,
    decision: &shot_classifier::route::Decision,
    colors: Option<&exporter::colors::ShotColors>,
    trace: &mut trace::Session,
) {
    if !trace.active() {
        return;
    }

    let subject = decision.subject;
    let plan = decision.plan;
    let gated: Vec<_> = shot
        .map(|s| s.class.refinements.iter().map(|r| r.edge).collect())
        .unwrap_or_default();
    let touching: Vec<_> = shot.map(|s| s.class.touches_edges.clone()).unwrap_or_default();
    let plan_tuple = plan.as_ref().map(|p| (p.x, p.y, p.side));
    trace.image(trace::stage::R1_PLAN, || {
        trace::plan_view(&prep.original, subject, plan_tuple, &gated, &touching)
    });

    // The slots of block 90 and the header's colours. EIX and the mask numbers were recorded by the
    // edge check itself. BGC/FGC come from the one sample taken in `process_file`.
    let (bgc, fgc) = (colors.and_then(|c| c.bgc.clone()), colors.and_then(|c| c.fgc.clone()));
    trace.record(|r| {
        r.route = Some(decision.route.label().to_owned());
        r.bbox = subject;
        r.canvas = plan_tuple;
        r.bgc = bgc;
        r.fgc = fgc;
        if let Some(why) = &decision.note {
            r.note.push(why.clone());
        }
    });
}

/// Check the classifier can actually run, before any image is touched. Callers run this once at
/// startup and abort on `Err`: a missing runtime or a session that will not build is an environment
/// fault, not an R3 image. It also builds the ~180MB session off the batch's critical path.
pub fn preflight() -> Result<(), String> {
    model()?;
    // The headcut session too: a corrupt or missing embedded model must stop the run loudly, not
    // fail every image once headcuts are on. See docs/architecture/05-single-exe.md.
    maria_antonieta::preflight()?;
    Ok(())
}

/// Where the classifier runs — a graphics card's name, or "CPU" — once [`preflight`] has built it.
pub fn backend() -> String {
    model().map(|m| m.backend().to_owned()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 2000x1000 original with a 1000x500 working copy (scale 2), trim 1 box `first`.
    fn ko_prep(first: Rect) -> Prepared {
        Prepared {
            original: image::RgbImage::new(2000, 1000),
            working: image::RgbImage::new(1000, 500),
            model_input: image::RgbImage::new(1, 1),
            crop: Rect { x: 0, y: 0, w: 1000, h: 500 },
            trims: Trims { first, second: None },
            framing: Framing::Free,
            letterbox: None,
        }
    }

    /// A mask of `w`x`h` with the box `on` set.
    fn ko_mask(w: u32, h: u32, on: Option<Rect>) -> Mask {
        let mut data = vec![0u8; (w * h) as usize];
        if let Some(r) = on {
            for y in r.y..r.y + r.h {
                for x in r.x..r.x + r.w {
                    data[(y * w + x) as usize] = 255;
                }
            }
        }
        Mask { width: w, height: h, data }
    }

    /// The longest side `n` for which `n × factor` first reaches `MIN_SIZE`.
    fn ko_floor(factor: f32) -> u32 {
        (config::MIN_SIZE as f32 / factor).ceil() as u32
    }

    /// KO unless the source's longest side × `UPSCALE` reaches `MIN_SIZE`.
    #[test]
    fn a_source_under_the_ko_size_is_refused() {
        let floor = ko_floor(UPSCALE);
        assert!(check_ko("source image", 416, UPSCALE).is_err());
        assert!(check_ko("source image", floor - 1, UPSCALE).is_err());
        assert!(check_ko("source image", floor, UPSCALE).is_ok());
    }

    /// The trimmed image is measured in original pixels (`ko_prep` scales by 2).
    #[test]
    fn a_trimmed_image_under_the_ko_size_is_refused() {
        let floor = ko_floor(UPSCALE);
        let small = ko_prep(Rect { x: 0, y: 0, w: (floor - 2) / 2, h: 200 });
        assert!(check_ko("trimmed image", longest_in_original(&small, small.trims.first), UPSCALE).is_err());
        let big = ko_prep(Rect { x: 0, y: 0, w: floor.div_ceil(2), h: 200 });
        assert!(check_ko("trimmed image", longest_in_original(&big, big.trims.first), UPSCALE).is_ok());
    }

    /// A usable mask counts R1's margin: its box × `UPSCALE` × (1 + `R1_MARGIN`) must reach `MIN_SIZE`.
    #[test]
    fn a_segmask_under_the_ko_size_is_refused() {
        let floor = ko_floor(UPSCALE * (1.0 + config::R1_MARGIN));
        let prep = ko_prep(Rect { x: 0, y: 0, w: 1000, h: 500 });
        let class = ShotClassification::default();
        let small = ko_mask(1000, 500, Some(Rect { x: 100, y: 100, w: (floor - 2) / 2, h: 100 }));
        assert!(check_mask_ko(&prep, &class, &small).is_err());
        let big = ko_mask(1000, 500, Some(Rect { x: 100, y: 100, w: floor.div_ceil(2), h: 100 }));
        assert!(check_mask_ko(&prep, &class, &big).is_ok());
    }

    /// R2 is unchanged: an empty mask, or one R2 already takes as too small, is never KO; only the
    /// trimmed image's size counts for it.
    #[test]
    fn a_mask_r2_takes_is_not_ko_only_the_trim_counts() {
        let class = ShotClassification { mask_too_small: true, ..ShotClassification::default() };
        let empty = ko_mask(1000, 500, None);
        let tiny = ko_mask(1000, 500, Some(Rect { x: 100, y: 100, w: 10, h: 10 }));

        let big_trim = ko_prep(Rect { x: 0, y: 0, w: 1000, h: 500 });
        assert!(check_ko("trimmed image", longest_in_original(&big_trim, big_trim.trims.first), UPSCALE).is_ok());
        assert!(check_mask_ko(&big_trim, &class, &empty).is_ok());
        assert!(check_mask_ko(&big_trim, &class, &tiny).is_ok());
        assert!(check_mask_ko(&big_trim, &ShotClassification::default(), &empty).is_ok());

        let small_trim = ko_prep(Rect { x: 0, y: 0, w: 200, h: 200 });
        assert!(check_ko("trimmed image", longest_in_original(&small_trim, small_trim.trims.first), UPSCALE).is_err());
    }

    /// A white `w`x`h` picture (original and working alike) with a subject block `subject`, and the
    /// face line `cut_y`, for [`headcut`].
    fn headcut_case(w: u32, h: u32, subject: Rect, cut_y: u32) -> (Prepared, Option<(ShotClassification, Mask)>, Face) {
        let img = image::RgbImage::from_pixel(w, h, image::Rgb([255, 255, 255]));
        let prep = Prepared {
            original: img.clone(),
            working: img,
            model_input: image::RgbImage::new(1, 1),
            crop: Rect { x: 0, y: 0, w, h },
            trims: Trims::NONE,
            framing: Framing::Free,
            letterbox: None,
        };
        let classified = Some((ShotClassification::default(), ko_mask(w, h, Some(subject))));
        (prep, classified, Face { content: Rect { x: 0, y: 0, w, h }, bars: false, cut_y: Some(cut_y) })
    }

    /// A kept cut that is too small (KO) fails the image instead of going on uncut; the same picture
    /// large enough keeps the cut.
    #[test]
    fn a_kept_cut_that_is_too_small_fails_the_image() {
        let mut trace = trace::Session::inert();
        // Large: 1000x1600 cut at 400 keeps 1000x1200.
        let (mut prep, mut classified, face) = headcut_case(1000, 1600, Rect { x: 300, y: 200, w: 400, h: 1200 }, 400);
        let kept = headcut(&mut prep, &mut classified, &face, &mut trace);
        assert_eq!(kept.map(|k| k.map(|(share, _)| share)), Ok(Some(0.75)));
        assert_eq!(prep.working.dimensions(), (1000, 1200));

        // Small: 300x480 cut at 80 keeps 300x400, longest side 400 x 1.4 under MIN_SIZE.
        let (mut prep, mut classified, face) = headcut_case(300, 480, Rect { x: 100, y: 60, w: 100, h: 360 }, 80);
        let kept = headcut(&mut prep, &mut classified, &face, &mut trace);
        assert!(kept.unwrap_err().contains("cut image"));
    }

    /// The mark is rows kept over the framed picture's height: 100 rows cut at row 20 give 0.8, and
    /// the square frame rule's side crop (a 1000-wide, 100-tall picture crops to 80x80) leaves it.
    #[test]
    fn the_mark_is_the_share_of_rows_kept_below_the_cut() {
        let wide = maria_antonieta::square_frame(1000, 100, 20);
        assert_eq!(wide.w, 80, "the side crop applies");
        assert_eq!(kept_share(100, wide), 0.8);
        assert_eq!(kept_share(100, maria_antonieta::square_frame(50, 100, 20)), 0.8);
    }

    /// The letterbox's keep box (`original` coordinates) in `working` ones: rounded inward, and
    /// unchanged when the two are the same size.
    #[test]
    fn a_keep_box_in_working_coordinates_takes_in_no_bar() {
        let mut prep = ko_prep(Rect { x: 0, y: 0, w: 1000, h: 500 });
        // Scale 0.5: x 101..1899 becomes 50.5..949.5, so 51..949 inward; y 50..950 becomes 25..475.
        assert_eq!(
            inside_in_working(&prep, Rect { x: 101, y: 50, w: 1798, h: 900 }),
            Rect { x: 51, y: 25, w: 898, h: 450 }
        );
        prep.original = image::RgbImage::new(1000, 500);
        let same = Rect { x: 101, y: 50, w: 798, h: 400 };
        assert_eq!(inside_in_working(&prep, same), same);
    }
}


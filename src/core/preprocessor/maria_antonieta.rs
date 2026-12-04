//! Headcutting: every headcut rule lives here. [`cut_line`] finds where to cut the picture after
//! framing (faces found by YuNet in a square at the top of the mask box; with zero faces, the
//! no-face `heuristic`), [`square_frame`] what the
//! cut keeps, and [`cut_verdict`] the verdict the cut picture is routed on, or none (no cut);
//! [`preflight`] builds the session at startup. `core::run_file` runs these steps and does the
//! cutting itself; this module never sees bars or a frame.
//!
//! Model: YuNet, a tiny face detector with five landmarks per face. The rules: see
//! docs/work-state/2026-12-03-headcut-epic-plan.md. The model and the earlier decisions: see
//! docs/work-state/2026-10-28-headcuts.md. Embedding: see docs/architecture/05-single-exe.md.
//! YuNet's input and outputs: see docs/architecture/modules/core-preprocessor-maria-antonieta.md.

use super::heuristic;
use crate::core::config;
use crate::core::shot_classifier::geometry::Rect;
use crate::core::shot_classifier::route::Route;
use crate::core::shot_classifier::{Edge, Mask, ShotClassification};
use crate::core::trace;
use image::{imageops, RgbImage};
use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;
use ort::value::Tensor;
use std::sync::OnceLock;

/// The philtrum weights (YuNet), compiled in from `models/`. A missing file breaks the build.
static MODEL: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    crate::core::config::yunet_model_path!()
));

/// Side of the fixed input square the model runs on, px. Why fixed, and why 320: see
/// docs/architecture/modules/core-preprocessor-maria-antonieta.md.
const INPUT_SIZE: u32 = 320;

/// YuNet default score cutoff. Below this a detection is ignored; faces that miss it are not what
/// the user asked us to cut on, and the back-of-head / non-face cases fall well below it.
const SCORE_THRESHOLD: f32 = 0.6;

/// IoU cutoff for non-max suppression. 0.3 is YuNet's reference default.
const NMS_IOU: f32 = 0.3;

/// Strides the model emits predictions at. `cls_<s>`, `obj_<s>`, `bbox_<s>`, `kps_<s>` live in the
/// graph for each `s` here, in this order.
const STRIDES: [u32; 3] = [8, 16, 32];

/// YuNet's keypoint order inside each `kps_<s>` row of 10 floats.
const KP_NOSE: usize = 2;
const KP_MOUTH_RIGHT: usize = 3;
const KP_MOUTH_LEFT: usize = 4;

/// The verdicts the cut picture is routed on, in turn: the edges set to touched over its own judged
/// verdict. EIX order Top Right Bottom Left, `x` as judged: `11x1`, then `1xxx`, then `1x1x`.
const CASCADE: [&[Edge]; 3] = [&[Edge::Top, Edge::Right, Edge::Left], &[Edge::Top], &[Edge::Top, Edge::Bottom]];

/// Shared philtrum-detection session: the embedded YuNet model wrapped in an ORT `Session`, plus
/// the input name read from the model at load time. All other sizes are fixed by `INPUT_SIZE` and
/// `STRIDES`.
pub struct PhiltrumSession {
    session: Session,
    input_name: String,
}

/// Build (or return the cached) philtrum session. Mirrors `core::model`: `OnceLock` so the small
/// session is paid for once per process, off the batch's critical path when [`preflight`] calls
/// this at startup.
fn session() -> Result<&'static PhiltrumSession, String> {
    static S: OnceLock<Result<PhiltrumSession, String>> = OnceLock::new();
    S.get_or_init(|| {
        let session = Session::builder()
            .map_err(|e| format!("philtrum session builder: {e}"))?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(|e| format!("philtrum optimisation level: {e}"))?
            .with_intra_threads(1)
            .map_err(|e| format!("philtrum intra threads: {e}"))?
            .commit_from_memory(MODEL)
            .map_err(|e| format!("philtrum commit from memory: {e}"))?;

        let input_name = session
            .inputs
            .first()
            .ok_or_else(|| "philtrum model has no inputs".to_owned())?
            .name
            .clone();

        // Sanity-check every output this module reads is actually declared.
        let declared: std::collections::HashSet<&str> =
            session.outputs.iter().map(|o| o.name.as_str()).collect();
        for prefix in ["cls", "obj", "bbox", "kps"] {
            for s in STRIDES {
                let name = format!("{prefix}_{s}");
                if !declared.contains(name.as_str()) {
                    return Err(format!(
                        "philtrum model is missing output '{name}'; is this a YuNet export?"
                    ));
                }
            }
        }

        Ok(PhiltrumSession { session, input_name })
    })
    .as_ref()
    .map_err(|e| e.clone())
}

/// Build the session now (startup), surfacing a corrupt model as an abort rather than a per-image
/// failure. Called from `core::preflight`.
pub fn preflight() -> Result<(), String> {
    session()?;
    Ok(())
}

/// Where to cut `picture` (working resolution, after framing, bars left out), whose subject is
/// `mask` (the same size): the first row the cut keeps, or `None` for no cut. YuNet looks for faces
/// in a square at the top of the mask box; `face_cut` turns what it finds into the line. With zero
/// faces and `top_free` (the verdict's top edge is not touched, EIX `0xxx`), the `heuristic` gives the
/// line and its outcome goes to `trace`. `bars`: `picture` is the box inside bars, so the line must
/// also pass `bars_room`, whichever found it.
pub fn cut_line(picture: &RgbImage, mask: &Mask, bars: bool, top_free: bool, trace: &mut trace::Session) -> Option<u32> {
    let faces = face_lines(picture, mask)?;
    let cut_y = if faces.is_empty() {
        heuristic_line(picture, mask, top_free, trace)?
    } else {
        face_cut(&faces, picture.height())?
    };
    (!bars || bars_room(picture.height(), cut_y, mask.bounds()?.w)).then_some(cut_y)
}

/// The no-face heuristic's line, asked only when the top edge is free (`top_free`); its outcome, a
/// cut row or the check that refused, goes to `trace`.
fn heuristic_line(picture: &RgbImage, mask: &Mask, top_free: bool, trace: &mut trace::Session) -> Option<u32> {
    if !top_free {
        return None;
    }
    let found = heuristic::find_cut(picture, mask);
    trace.record(|r| {
        r.heuristic = Some(match found {
            Ok(row) => format!("line at row {row}"),
            Err(why) => format!("no cut: {why:?}"),
        })
    });
    found.ok()
}

/// What YuNet finds in `picture` (as for [`cut_line`]), one entry per face: its philtrum line in
/// `picture` rows, or `None` when the line is not valid. The outer `None`: no mask box, or the model
/// run failed.
pub fn face_lines(picture: &RgbImage, mask: &Mask) -> Option<Vec<Option<u32>>> {
    let s = session().ok()?;
    let at = section(picture.dimensions(), mask.bounds()?)?;
    let crop = imageops::crop_imm(picture, at.x, at.y, at.w, at.h).to_image();
    let faces = detect_philtra(s, &crop)?;
    Some(faces.into_iter().map(|line| line.map(|y| at.y + y)).collect())
}

/// The bars rule, for a picture that is the box inside bars: the rows a cut at `cut_y` keeps of a
/// picture `height` rows tall must fall short of the mask box's width `mask_w` by at most
/// `HEADCUT_BARS_MAX_SHORTFALL` of it. See docs/work-state/2026-10-30-headcut-on-bars-image.md.
fn bars_room(height: u32, cut_y: u32, mask_w: u32) -> bool {
    let room = height.saturating_sub(cut_y);
    room as f32 >= (1.0 - config::HEADCUT_BARS_MAX_SHORTFALL) * mask_w as f32
}

/// The square frame rule: what a cut at row `cut_y` keeps of a `width` x `height` picture, in its
/// coordinates. Every row from `cut_y` down; when that is less tall than the picture is wide, left
/// and right are cropped equally to a square (an odd pixel comes off the right).
pub fn square_frame(width: u32, height: u32, cut_y: u32) -> Rect {
    let h = height.saturating_sub(cut_y);
    if h >= width {
        return Rect { x: 0, y: cut_y, w: width, h };
    }
    Rect { x: (width - h) / 2, y: cut_y, w: h, h }
}

/// What [`cut_verdict`] decides for a kept cut.
#[derive(Debug, Clone)]
pub struct KeptCut {
    /// The verdict the cut picture is tagged, logged and (unless `to_r3`) routed on.
    pub verdict: ShotClassification,
    /// R3 to R3: the cut picture goes to R3 whatever `verdict` routes to; the caller forces it.
    pub to_r3: bool,
}

/// The verdict the cut picture is routed on from here on (routing, R1's pins, the EIX tag): the
/// first of `CASCADE` that `route_of` sends to a route `keeps_cut` accepts. Failing that, when the
/// uncut picture goes to R3, the cut is kept under the first of `CASCADE` and goes to R3 (`to_r3`);
/// else `None` (no cut). `before` is the verdict before the cut, `judged` the cut picture's own,
/// `cut_size` its (width, height); `uncut_route` is the route the picture takes without the cut,
/// asked only when no verdict of the cascade keeps the cut.
pub fn cut_verdict(
    before: &ShotClassification,
    judged: &ShotClassification,
    cut_size: (u32, u32),
    route_of: impl Fn(&ShotClassification) -> Route,
    uncut_route: impl FnOnce() -> Route,
) -> Option<KeptCut> {
    let mut forced = CASCADE.iter().map(|forced| with_touched(judged, forced));
    let first = forced.next()?;
    for verdict in std::iter::once(first.clone()).chain(forced) {
        if keeps_cut(before, cut_size, &route_of(&verdict)) {
            return Some(KeptCut { verdict, to_r3: false });
        }
    }
    (uncut_route() == Route::Fallback).then_some(KeptCut { verdict: first, to_r3: true })
}

/// The headcut gate, on the route the cut picture (`cut_size`, width x height) takes: R1 or R2 keeps
/// the cut, R3 does not. A picture with Left and Right touched before the cut (`x1x1`) cannot go to
/// R1 (center & stretch), so for it only R2 keeps the cut; R2 centres a square, which trims rows
/// below the cut when the picture is taller than wide, so R2 keeps the cut only when it is not.
fn keeps_cut(before: &ShotClassification, cut_size: (u32, u32), route: &Route) -> bool {
    let left_and_right =
        before.touches_edges.contains(&Edge::Left) && before.touches_edges.contains(&Edge::Right);
    match route {
        Route::CenterAndStretch(_) => !left_and_right,
        Route::CropSquare(_) => cut_size.1 <= cut_size.0,
        Route::Fallback => false,
    }
}

/// `judged` with the `forced` edges set to touched and the rest as judged, kept in EIX order.
fn with_touched(judged: &ShotClassification, forced: &[Edge]) -> ShotClassification {
    ShotClassification {
        touches_edges: Edge::ALL
            .into_iter()
            .filter(|e| forced.contains(e) || judged.touches_edges.contains(e))
            .collect(),
        mask_too_small: judged.mask_too_small,
        refinements: judged.refinements.clone(),
    }
}

/// The square YuNet looks in, in the coordinates of a `picture` (width, height): at the top of the
/// mask box `bbox`, centred on it, its side the larger of a third of the box's height and its width
/// plus the trim margin. Clamped to the picture, so it may come out smaller and not square.
/// See docs/work-state/2026-10-28-headcuts.md.
fn section(picture: (u32, u32), bbox: Rect) -> Option<Rect> {
    let (pw, ph) = picture;
    if pw == 0 || ph == 0 || bbox.w == 0 || bbox.h == 0 {
        return None;
    }
    let mx = bbox.x.min(pw - 1);
    let my = bbox.y.min(ph - 1);
    let mw_box = bbox.w.min(pw - mx);
    let mh_box = bbox.h.min(ph - my);

    let top_third_h = mh_box.div_ceil(3);
    let margin = ((config::TRIM_MARGIN_SHARE * mw_box as f64).round() as u32)
        .max(config::TRIM_MARGIN_MIN_PX);
    let side = top_third_h.max(mw_box + margin);

    // Centre the square horizontally on the mask box; it starts at the mask box's top.
    let cx = mx + mw_box / 2;
    let x = cx.saturating_sub(side / 2).min(pw - 1);
    Some(Rect { x, y: my, w: side.min(pw - x), h: side.min(ph - my) })
}

/// The face rules, on every face YuNet found: its philtrum line (rows), or `None` when it has no
/// valid line, in a picture `picture_h` rows tall. One face: its line. Two or more: their mean when
/// every face has a line and the highest and the lowest lie within `HEADCUT_SAME_HEIGHT_TOLERANCE`
/// of the picture's height, else no cut. Zero: no cut.
fn face_cut(faces: &[Option<u32>], picture_h: u32) -> Option<u32> {
    match faces {
        // Zero faces: no cut here; `cut_line` asks the heuristic.
        [] => None,
        [one] => *one,
        _ => {
            let lines = faces.iter().copied().collect::<Option<Vec<u32>>>()?;
            let (lo, hi) = (*lines.iter().min()?, *lines.iter().max()?);
            let tolerance = config::HEADCUT_SAME_HEIGHT_TOLERANCE * picture_h as f32;
            // The cut at the mean of the lines: starting value, user's call.
            let mean = lines.iter().map(|&y| y as f64).sum::<f64>() / lines.len() as f64;
            ((hi - lo) as f32 <= tolerance).then(|| mean.round() as u32)
        }
    }
}

/// One YuNet detection: score, bbox (in model-input coords), five 2-D landmarks.
#[derive(Debug, Clone)]
struct Face {
    score: f32,
    bbox: [f32; 4],
    /// `[right_eye, left_eye, nose, mouth_right, mouth_left]` — YuNet's keypoint order.
    landmarks: [[f32; 2]; 5],
}

/// Run YuNet on `section` and return one entry per face it finds (over the score cutoff, left by
/// non-max suppression): the face's philtrum line in `section` rows, or `None` when the line fails
/// [`philtrum_row`]'s checks. The outer `None`: the model run failed.
fn detect_philtra(s: &PhiltrumSession, section: &RgbImage) -> Option<Vec<Option<u32>>> {
    let input_side = INPUT_SIZE;

    // YuNet takes BGR 0..255 with no normalisation: write straight into CHW, channels swapped.
    let resized = imageops::resize(section, input_side, input_side, imageops::FilterType::Triangle);
    let plane = (input_side * input_side) as usize;
    let mut chw = vec![0f32; 3 * plane];
    for (i, px) in resized.pixels().enumerate() {
        chw[i] = px[2] as f32; // B
        chw[plane + i] = px[1] as f32; // G
        chw[2 * plane + i] = px[0] as f32; // R
    }

    let input = Tensor::from_array((
        [1usize, 3, input_side as usize, input_side as usize],
        chw,
    ))
    .ok()?;
    let input_values = ort::inputs![s.input_name.as_str() => input].ok()?;
    let outputs = s.session.run(input_values).ok()?;

    let mut faces: Vec<Face> = Vec::new();
    let fw = input_side as f32;
    for &stride in &STRIDES {
        let feat = input_side / stride;
        let locations = (feat * feat) as usize;

        let cls = extract(&outputs, &format!("cls_{stride}"))?;
        let obj = extract(&outputs, &format!("obj_{stride}"))?;
        let bbox = extract(&outputs, &format!("bbox_{stride}"))?;
        let kps = extract(&outputs, &format!("kps_{stride}"))?;

        if cls.len() < locations
            || obj.len() < locations
            || bbox.len() < locations * 4
            || kps.len() < locations * 10
        {
            return None;
        }

        for idx in 0..locations {
            // `cls` and `obj` are already sigmoid-ed in the graph.
            let score = cls[idx] * obj[idx];
            if score < SCORE_THRESHOLD {
                continue;
            }
            let col = (idx as u32) % feat;
            let row = (idx as u32) / feat;
            let b = &bbox[idx * 4..idx * 4 + 4];
            let cx = (col as f32 + b[0]) * stride as f32;
            let cy = (row as f32 + b[1]) * stride as f32;
            let w = b[2].exp() * stride as f32;
            let h = b[3].exp() * stride as f32;
            let x1 = (cx - 0.5 * w).clamp(0.0, fw);
            let y1 = (cy - 0.5 * h).clamp(0.0, fw);
            let x2 = (cx + 0.5 * w).clamp(0.0, fw);
            let y2 = (cy + 0.5 * h).clamp(0.0, fw);

            let kp = &kps[idx * 10..idx * 10 + 10];
            let mut landmarks = [[0f32; 2]; 5];
            for j in 0..5 {
                landmarks[j][0] =
                    ((col as f32 + kp[j * 2]) * stride as f32).clamp(0.0, fw);
                landmarks[j][1] =
                    ((row as f32 + kp[j * 2 + 1]) * stride as f32).clamp(0.0, fw);
            }

            faces.push(Face { score, bbox: [x1, y1, x2, y2], landmarks });
        }
    }

    let sh = section.height();
    Some(nms(faces, NMS_IOU).iter().map(|f| philtrum_row(f, sh)).collect())
}

/// `f`'s philtrum line in a section `sh` rows tall: midway between the nose and the mean of the two
/// mouth corners, which bracket it. `None` when it lies outside the face's box, or on the section's
/// first or last row (a cut there removes nothing, or leaves one row).
fn philtrum_row(f: &Face, sh: u32) -> Option<u32> {
    let nose_y = f.landmarks[KP_NOSE][1];
    let mouth_y = (f.landmarks[KP_MOUTH_RIGHT][1] + f.landmarks[KP_MOUTH_LEFT][1]) * 0.5;
    let philtrum_y_model = (nose_y + mouth_y) * 0.5;
    if philtrum_y_model < f.bbox[1] || philtrum_y_model > f.bbox[3] {
        return None;
    }

    // Translate back from model-input (`INPUT_SIZE` tall) to section rows (`sh` tall).
    let y = (philtrum_y_model * sh as f32 / INPUT_SIZE as f32)
        .round()
        .clamp(0.0, sh.saturating_sub(1) as f32) as u32;
    (y != 0 && y < sh.saturating_sub(1)).then_some(y)
}

/// Grab a named output as a flat `f32` slice. Returns `None` if the output is missing or not an
/// f32 tensor.
fn extract<'a>(
    outputs: &'a ort::session::SessionOutputs<'_, '_>,
    name: &str,
) -> Option<&'a [f32]> {
    let (_, data) = outputs[name].try_extract_raw_tensor::<f32>().ok()?;
    Some(data)
}

/// Standard IoU non-max suppression at `iou_threshold`, highest score first.
fn nms(mut faces: Vec<Face>, iou_threshold: f32) -> Vec<Face> {
    faces.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let n = faces.len();
    let mut suppressed = vec![false; n];
    let mut keep = Vec::new();
    for i in 0..n {
        if suppressed[i] {
            continue;
        }
        keep.push(faces[i].clone());
        for j in (i + 1)..n {
            if suppressed[j] {
                continue;
            }
            if iou(&faces[i].bbox, &faces[j].bbox) >= iou_threshold {
                suppressed[j] = true;
            }
        }
    }
    keep
}

/// Intersection over union of two `[x1, y1, x2, y2]` boxes.
fn iou(a: &[f32; 4], b: &[f32; 4]) -> f32 {
    let x1 = a[0].max(b[0]);
    let y1 = a[1].max(b[1]);
    let x2 = a[2].min(b[2]);
    let y2 = a[3].min(b[3]);
    let iw = (x2 - x1).max(0.0);
    let ih = (y2 - y1).max(0.0);
    let inter = iw * ih;
    let area_a = (a[2] - a[0]).max(0.0) * (a[3] - a[1]).max(0.0);
    let area_b = (b[2] - b[0]).max(0.0) * (b[3] - b[1]).max(0.0);
    let union = area_a + area_b - inter;
    if union <= 0.0 {
        0.0
    } else {
        inter / union
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::shot_classifier::plan::SquarePlan;
    use crate::core::shot_classifier::route::R1Job;
    use crate::core::shot_classifier::{crop_plan, shotcode};
    use std::cell::RefCell;

    /// A verdict from its EIX string (Top Right Bottom Left).
    fn verdict(eix: &str) -> ShotClassification {
        ShotClassification {
            touches_edges: Edge::ALL.into_iter().zip(eix.chars()).filter(|(_, c)| *c == '1').map(|(e, _)| e).collect(),
            ..ShotClassification::default()
        }
    }

    fn r1() -> Route {
        Route::CenterAndStretch(R1Job::Stretch(SquarePlan { side: 1, x: 0, y: 0 }))
    }

    fn r2() -> Route {
        Route::CropSquare(crop_plan::from_mask(&RgbImage::new(1, 1)))
    }

    /// A cut picture as wide as it is tall.
    const SQUARE: (u32, u32) = (1000, 1000);

    /// The cascade with a fake router: the EIX strings in `routes` go to their route, every other
    /// one to R3. The uncut picture goes to `uncut`. Gives the winner's EIX (`+r3` when the cut
    /// picture is forced to R3) and every EIX the router was asked about, in order.
    fn cascade_of(
        before: &str,
        judged: &str,
        size: (u32, u32),
        routes: &[(&str, Route)],
        uncut: Route,
    ) -> (Option<String>, Vec<String>) {
        let asked = RefCell::new(Vec::new());
        let won = cut_verdict(
            &verdict(before),
            &verdict(judged),
            size,
            |v| {
                let eix = shotcode::eix_bits(&v.touches_edges);
                asked.borrow_mut().push(eix.clone());
                routes.iter().find(|(e, _)| *e == eix).map_or(Route::Fallback, |(_, r)| *r)
            },
            || uncut,
        );
        let tag = |k: KeptCut| shotcode::eix_bits(&k.verdict.touches_edges) + if k.to_r3 { "+r3" } else { "" };
        (won.map(tag), asked.into_inner())
    }

    /// The cascade on a square cut picture whose uncut picture goes to R1 (so R3 to R3 is out).
    fn cascade(before: &str, judged: &str, routes: &[(&str, Route)]) -> (Option<String>, Vec<String>) {
        cascade_of(before, judged, SQUARE, routes, r1())
    }

    /// The gate refuses no verdict. R1 or R2 keeps the cut and R3 never does; with Left and Right
    /// touched before the cut (`x1x1`), only R2 does; R2 only when the cut picture is not taller
    /// than wide.
    #[test]
    fn the_headcut_gate_refuses_no_verdict() {
        for before in ["0000", "1000", "0001", "0100", "1100", "0010", "1010"] {
            let v = verdict(before);
            assert!(keeps_cut(&v, SQUARE, &r1()), "{before}");
            assert!(keeps_cut(&v, SQUARE, &r2()), "{before}");
            assert!(!keeps_cut(&v, SQUARE, &Route::Fallback), "{before}");
        }
        for before in ["0101", "1101", "0111", "1111"] {
            let v = verdict(before);
            assert!(keeps_cut(&v, SQUARE, &r2()), "{before}");
            assert!(!keeps_cut(&v, SQUARE, &r1()), "{before}");
            assert!(!keeps_cut(&v, SQUARE, &Route::Fallback), "{before}");
        }
    }

    /// R2 trims rows below the cut of a picture taller than wide, so it does not keep that cut; R1
    /// keeps it. A picture wider than tall, or square, may end in R2.
    #[test]
    fn r2_keeps_the_cut_only_when_the_picture_is_not_taller_than_wide() {
        let v = verdict("0000");
        assert!(keeps_cut(&v, (1000, 1000), &r2()));
        assert!(keeps_cut(&v, (1000, 999), &r2()));
        assert!(!keeps_cut(&v, (1000, 1001), &r2()));
        assert!(keeps_cut(&v, (1000, 1500), &r1()));
        // Image 19: the tall cut picture is judged on, 11x1 to R2 is refused, 1xxx to R1 wins.
        let tall = (1000, 1500);
        let routes = [("1101", r2()), ("1000", r1())];
        assert_eq!(cascade_of("0000", "0000", tall, &routes, r1()).0, Some("1000".into()));
        // Every verdict goes to R2: no cut on a tall picture (the uncut one is not R3).
        let all_r2 = [("1101", r2()), ("1000", r2()), ("1010", r2())];
        assert_eq!(cascade_of("0000", "0000", tall, &all_r2, r1()).0, None);
        assert_eq!(cascade_of("0000", "0000", SQUARE, &all_r2, r1()).0, Some("1101".into()));
    }

    /// R3 to R3: no verdict keeps the cut and the uncut picture goes to R3, so the cut is kept under
    /// the first verdict of the cascade (`11x1`) and the cut picture is forced to R3, whatever that
    /// verdict routes to. The uncut route is asked only then.
    #[test]
    fn r3_to_r3_keeps_the_cut_as_11x1_and_forces_r3() {
        let all = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let got = cascade_of("0000", "0000", SQUARE, &[], Route::Fallback);
        assert_eq!(got, (Some("1101+r3".into()), all(&["1101", "1000", "1010"])));
        // `x` as judged: judged 0010 makes the first verdict 1111.
        assert_eq!(cascade_of("0000", "0010", SQUARE, &[], Route::Fallback).0, Some("1111+r3".into()));
        // The uncut picture goes to R1 or R2: no cut.
        assert_eq!(cascade_of("0000", "0000", SQUARE, &[], r1()).0, None);
        assert_eq!(cascade_of("0000", "0000", SQUARE, &[], r2()).0, None);
        // A verdict that keeps the cut wins before R3 to R3 is looked at, and is not forced.
        let won = cascade_of("0000", "0000", SQUARE, &[("1000", r1())], Route::Fallback);
        assert_eq!(won.0, Some("1000".into()));
        // 11x1 goes to R1 with Left and Right touched before: refused, but the cut is kept and forced to R3.
        let refused = [("1101", r1()), ("1000", r1()), ("1010", r1())];
        assert_eq!(cascade_of("0101", "0000", SQUARE, &refused, Route::Fallback).0, Some("1101+r3".into()));
        // 11x1 goes to R2 on a tall picture: refused, kept and forced to R3.
        let tall_r2 = [("1101", r2())];
        assert_eq!(cascade_of("0000", "0000", (1000, 1500), &tall_r2, Route::Fallback).0, Some("1101+r3".into()));
    }

    /// The uncut route is not asked when a verdict keeps the cut.
    #[test]
    fn the_uncut_route_is_asked_only_when_needed() {
        let asked = RefCell::new(0);
        let won = cut_verdict(&verdict("0000"), &verdict("0000"), SQUARE, |_| r1(), || {
            *asked.borrow_mut() += 1;
            Route::Fallback
        });
        assert_eq!(won.map(|k| k.to_r3), Some(false));
        assert_eq!(*asked.borrow(), 0);
    }

    #[test]
    fn the_square_frame_keeps_every_row_below_the_cut() {
        // 1000x2000 with 1500 rows kept: 1000x1500, no side crop.
        assert_eq!(square_frame(1000, 2000, 500), Rect { x: 0, y: 500, w: 1000, h: 1500 });
        // 1000x1500 cut at y=600: 900 rows kept, 50 px off the left and 50 off the right: 900x900.
        assert_eq!(square_frame(1000, 1500, 600), Rect { x: 50, y: 600, w: 900, h: 900 });
        // Exactly as tall as wide: no side crop.
        assert_eq!(square_frame(1000, 1600, 600), Rect { x: 0, y: 600, w: 1000, h: 1000 });
    }

    #[test]
    fn the_cascade_tries_11x1_then_1xxx_then_1x1x() {
        let all = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // Judged 0000: 11x1 is 1101, 1xxx is 1000, 1x1x is 1010.
        assert_eq!(cascade("0000", "0000", &[("1010", r1())]), (Some("1010".into()), all(&["1101", "1000", "1010"])));
        // The first that routes to R1 or R2 wins; the rest are not tried.
        let first_wins = cascade("0000", "0000", &[("1000", r2()), ("1010", r1())]);
        assert_eq!(first_wins, (Some("1000".into()), all(&["1101", "1000"])));
        assert_eq!(cascade("0000", "0000", &[("1101", r1())]), (Some("1101".into()), all(&["1101"])));
        // `x` is as judged: judged 0010 makes 11x1 into 1111, 1xxx into 1010.
        assert_eq!(cascade("0000", "0010", &[]), (None, all(&["1111", "1010", "1010"])));
        // Nothing routes to R1 or R2: no cut.
        assert_eq!(cascade("0000", "0000", &[]).0, None);
    }

    #[test]
    fn with_left_and_right_touched_only_r2_keeps_the_cut() {
        // 0101 before the cut: 11x1 (1101) goes to R1 and counts like R3; 1xxx (1000) goes to R2 and wins.
        assert_eq!(cascade("0101", "0000", &[("1101", r1()), ("1000", r2())]).0, Some("1000".into()));
        // R1 for all three: no cut.
        assert_eq!(cascade("0101", "0000", &[("1101", r1()), ("1000", r1()), ("1010", r1())]).0, None);
        // Only Left touched before the cut: the same R1 wins at once.
        assert_eq!(cascade("0001", "0000", &[("1101", r1()), ("1000", r2())]).0, Some("1101".into()));
    }

    #[test]
    fn faces_are_cut_only_at_one_height() {
        let h = 1000;
        // The tolerance is 0: the same height means the same row.
        assert_eq!(config::HEADCUT_SAME_HEIGHT_TOLERANCE, 0.0);
        // Zero faces: no cut.
        assert_eq!(face_cut(&[], h), None);
        // One face: its own line.
        assert_eq!(face_cut(&[Some(420)], h), Some(420));
        // Two or more on the same row: cut there.
        assert_eq!(face_cut(&[Some(400), Some(400)], h), Some(400));
        assert_eq!(face_cut(&[Some(400), Some(400), Some(400)], h), Some(400));
        // One row apart: no cut.
        assert_eq!(face_cut(&[Some(400), Some(401)], h), None);
        // Nine at different heights (44): no cut.
        let nine: Vec<Option<u32>> = (0..9).map(|i| Some(100 + i * 10)).collect();
        assert_eq!(face_cut(&nine, h), None);
    }

    /// A face with its box from `top` to `bottom` (model-input rows), nose at 100 and mouth at 120:
    /// its philtrum line is 110.
    fn face(top: f32, bottom: f32) -> Face {
        let mut landmarks = [[0.0; 2]; 5];
        landmarks[KP_NOSE][1] = 100.0;
        landmarks[KP_MOUTH_RIGHT][1] = 120.0;
        landmarks[KP_MOUTH_LEFT][1] = 120.0;
        Face { score: 0.9, bbox: [0.0, top, 50.0, bottom], landmarks }
    }

    /// A face whose line fails its check has no line: alone it gives no cut (as before), and next to
    /// a face with a line it stops the cut too.
    #[test]
    fn two_faces_with_one_failing_its_check_get_no_cut() {
        // A section as tall as the model input, so model rows are section rows.
        let good = philtrum_row(&face(50.0, 150.0), INPUT_SIZE);
        // Its line, 110, lies below its box: the check fails.
        let bad = philtrum_row(&face(50.0, 100.0), INPUT_SIZE);
        assert_eq!((good, bad), (Some(110), None));
        assert_eq!(face_cut(&[good], 1000), Some(110));
        assert_eq!(face_cut(&[bad], 1000), None);
        assert_eq!(face_cut(&[good, bad], 1000), None);
    }

    /// On the box inside bars, the rows the cut keeps must reach 75% of the mask box's width.
    #[test]
    fn inside_bars_the_cut_needs_room_below_it() {
        // 46: content 1024x649 at y=187, cut at y=487 (300 in the box), mask 786 wide: 349 rows
        // kept, 590 needed.
        assert!(!bars_room(649, 487 - 187, 786));
        // A deeper picture: 907 rows, cut at 409, so 498 kept; mask 571 wide, 428 needed.
        assert!(bars_room(907, 409, 571));
        // Exactly 75% of the mask width is enough.
        assert!(bars_room(600, 0, 800));
        assert!(!bars_room(599, 0, 800));
    }

    /// A 400x700 picture whose mask is a person: head 100 px wide, a neck dip, shoulders to 250 px.
    fn person_picture() -> (RgbImage, Mask) {
        let widths = (0..600u32).map(|k| match k {
            0..=39 => 20 + 2 * k,
            40..=79 => 100,
            80..=109 => 100 - 2 * (k - 80),
            110..=124 => 40 + 2 * (k - 110),
            125..=139 => 70 + 12 * (k - 125),
            _ => 250,
        });
        let mut data = vec![0u8; 400 * 700];
        for (k, w) in widths.enumerate() {
            let y = 40 + k;
            for x in (400 - w as usize) / 2..(400 - w as usize) / 2 + w as usize {
                data[y * 400 + x] = 255;
            }
        }
        (RgbImage::from_pixel(400, 700, image::Rgb([200, 150, 120])), Mask { width: 400, height: 700, data })
    }

    #[test]
    fn the_heuristic_is_asked_only_when_the_top_edge_is_free() {
        let (picture, mask) = person_picture();
        let mut trace = trace::Session::inert();
        assert_eq!(heuristic_line(&picture, &mask, true, &mut trace), Some(130));
        assert_eq!(heuristic_line(&picture, &mask, false, &mut trace), None);
    }

    #[test]
    fn the_heuristic_line_must_still_pass_the_bars_room_rule() {
        let (picture, mask) = person_picture();
        let cut_y = heuristic_line(&picture, &mask, true, &mut trace::Session::inert()).unwrap();
        // Same rule as a face's cut: 570 rows kept of a mask 250 wide is room enough; 100 rows is not.
        assert!(bars_room(picture.height(), cut_y, 250));
        assert!(!bars_room(230, cut_y, 250));
    }

    #[test]
    fn the_section_sits_at_the_top_of_the_mask_box() {
        let r = |x, y, w, h| Rect { x, y, w, h };
        // Box 400x600: side = max(600 / 3, 400 + 40 margin) = 440, centred on the box, at its top.
        assert_eq!(section((1000, 800), r(300, 100, 400, 600)), Some(r(280, 100, 440, 440)));
        // Near the right and bottom edges it is clamped to the picture: side 165, 157 wide, 100 tall.
        assert_eq!(section((1000, 800), r(850, 700, 150, 100)), Some(r(843, 700, 157, 100)));
        assert_eq!(section((1000, 800), r(0, 0, 0, 0)), None);
    }

    #[test]
    fn nms_keeps_the_higher_score_and_drops_the_overlap() {
        let a = Face { score: 0.9, bbox: [0.0, 0.0, 10.0, 10.0], landmarks: [[0.0; 2]; 5] };
        let b = Face { score: 0.7, bbox: [1.0, 1.0, 11.0, 11.0], landmarks: [[0.0; 2]; 5] };
        let c = Face { score: 0.8, bbox: [50.0, 50.0, 60.0, 60.0], landmarks: [[0.0; 2]; 5] };
        let kept = nms(vec![a, b, c], 0.3);
        assert_eq!(kept.len(), 2);
        assert_eq!(kept[0].score, 0.9);
        assert_eq!(kept[1].score, 0.8);
    }
}

//! R2 — crop a square out of the frame where the classifier placed it (`shot_classifier::crop_plan`,
//! ticket #28): from the mask, or on the salient region, real pixels first. Where the square reaches past the image on
//! the short axis, the background band between the salient region and that border is stretched out
//! to fill it; the salient region itself is copied untouched.
//! Why its three verdicts land here: see docs/architecture/modules/core-processor-routes.md.

use super::super::super::preprocessor::Prepared;
use super::center_and_stretch::compose::stretch_line;
use crate::core::shot_classifier::crop_plan::{R2How, R2Plan};
use crate::core::trace;
use image::{Rgb, RgbImage};

pub fn apply(prep: &Prepared, plan: &R2Plan, trace: &mut trace::Session) -> RgbImage {
    log(plan, trace);
    cut(&prep.original, plan)
}

/// One stage-90 line: what the saliency gave and which case of ticket #28 the square came from.
fn log(plan: &R2Plan, trace: &mut trace::Session) {
    let p = plan.square;
    let how = match plan.how {
        R2How::FromMask => "mask and EIX frame the subject: the largest square, centred".to_owned(),
        R2How::Centred => "nothing salient: the largest square, centred".to_owned(),
        R2How::Real { kept_pct } => format!("the largest real square keeps {kept_pct}% of the MSR: no new canvas"),
        R2How::Extend { lo, hi, capped } => format!(
            "new canvas {lo} px before, {hi} px after the image on the short axis{}",
            if capped { " (stretch cap reached: placed on the most salient pixels)" } else { "" }
        ),
    };
    let (msr, cog) = (plan.msr, plan.cog);
    trace.record(move |r| r.note.push(format!("R2: MSR {msr:?} CoG {cog:?} → square [x:{}, y:{}, side:{}]: {how}", p.x, p.y, p.side)));
}

/// Cut `plan`'s square from `src`, stretching the background bands into any overhang.
fn cut(src: &RgbImage, plan: &R2Plan) -> RgbImage {
    let (w, h) = src.dimensions();
    let sq = plan.square;
    let Some(real) = sq.real_region(w, h) else {
        return RgbImage::new(sq.side, sq.side);
    };
    let over = sq.overhang(w, h);
    let real_img = image::imageops::crop_imm(src, real.x, real.y, real.w, real.h).to_image();
    if over == Default::default() {
        return real_img;
    }
    let mut canvas = RgbImage::new(sq.side, sq.side);
    image::imageops::replace(&mut canvas, &real_img, over.left as i64, over.top as i64);
    let Some(msr) = plan.msr else {
        return canvas;
    };

    // The overhang is on the short axis only; every line across it is filled the same way.
    let horizontal = over.left > 0 || over.right > 0;
    let (msr_lo, msr_hi) = if horizontal { (msr.x, msr.x + msr.w) } else { (msr.y, msr.y + msr.h) };
    let dim = if horizontal { w } else { h };
    let (ext_lo, ext_hi) = if horizontal { (over.left, over.right) } else { (over.top, over.bottom) };
    // Lines across the overhang: the real rows (or columns), in source and canvas coordinates.
    let (line_src0, line_canvas0, lines) =
        if horizontal { (real.y, over.top, real.h) } else { (real.x, over.left, real.w) };
    // Source pixel `pos` along line `i`, and canvas pixel `pos` along the same line.
    let src_at = |i: u32, pos: u32| {
        if horizontal { *src.get_pixel(pos, line_src0 + i) } else { *src.get_pixel(line_src0 + i, pos) }
    };
    let put = |canvas: &mut RgbImage, i: u32, pos: u32, px: Rgb<u8>| {
        if horizontal { canvas.put_pixel(pos, line_canvas0 + i, px) } else { canvas.put_pixel(line_canvas0 + i, pos, px) }
    };

    for i in 0..lines {
        // Before the image: the band [0, msr_lo) stretched to msr_lo + ext_lo, outward from the MSR.
        if ext_lo > 0 && msr_lo > 0 {
            let seg: Vec<Rgb<u8>> = (0..msr_lo).map(|d| src_at(i, msr_lo - 1 - d)).collect();
            let start = msr_lo + ext_lo; // the MSR's first pixel on the canvas
            for (d, px) in stretch_line(&seg, (msr_lo + ext_lo) as usize).into_iter().enumerate() {
                put(&mut canvas, i, start - 1 - d as u32, px);
            }
        }
        // After the image: the band [msr_hi, dim) stretched to (dim - msr_hi) + ext_hi.
        if ext_hi > 0 && msr_hi < dim {
            let seg: Vec<Rgb<u8>> = (msr_hi..dim).map(|pos| src_at(i, pos)).collect();
            let start = msr_hi + ext_lo; // one past the MSR's last pixel on the canvas
            for (d, px) in stretch_line(&seg, (dim - msr_hi + ext_hi) as usize).into_iter().enumerate() {
                put(&mut canvas, i, start + d as u32, px);
            }
        }
    }
    canvas
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::shot_classifier::geometry::Rect;
    use crate::core::shot_classifier::plan::SquarePlan;

    /// A gradient along `x`, so a crop's horizontal offset is readable off the pixels.
    fn ramp(w: u32, h: u32) -> RgbImage {
        let mut img = RgbImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let v = (x * 255 / w.max(2).saturating_sub(1)) as u8;
                img.put_pixel(x, y, Rgb([v, v, v]));
            }
        }
        img
    }

    fn plan(side: u32, x: i64, y: i64, msr: Option<Rect>) -> R2Plan {
        R2Plan { square: SquarePlan { side, x, y }, msr, cog: None, how: R2How::Real { kept_pct: 100 } }
    }

    #[test]
    fn a_square_inside_the_image_is_a_plain_crop() {
        let img = ramp(400, 200);
        let out = cut(&img, &plan(150, 120, 30, None));
        assert_eq!(out.dimensions(), (150, 150));
        assert_eq!(*out.get_pixel(0, 0), *img.get_pixel(120, 30));
        assert_eq!(*out.get_pixel(149, 149), *img.get_pixel(269, 179));
    }

    #[test]
    fn the_overhang_is_filled_by_stretching_the_bands_and_the_msr_is_untouched() {
        // 100x300 image, MSR x 40..60, square 130 with 20 px before and 10 px after on X.
        let img = ramp(100, 300);
        let msr = Rect { x: 40, y: 0, w: 20, h: 300 };
        let out = cut(&img, &plan(130, -20, 50, Some(msr)));
        assert_eq!(out.dimensions(), (130, 130));
        // The MSR lands at canvas x 60..80, unchanged.
        for x in 40..60 {
            assert_eq!(*out.get_pixel(x + 20, 7), *img.get_pixel(x, 57), "msr column {x}");
        }
        // The stretched bands still run from the image's edge colour to the MSR's: the far ends of
        // the canvas carry the image's first and last columns.
        assert_eq!(*out.get_pixel(0, 0), *img.get_pixel(0, 50));
        assert_eq!(*out.get_pixel(129, 0), *img.get_pixel(99, 50));
        // And no hole: the ramp still never falls along a row.
        for x in 1..130 {
            assert!(out.get_pixel(x, 0)[0] >= out.get_pixel(x - 1, 0)[0], "hole or fold at x {x}");
        }
    }
}

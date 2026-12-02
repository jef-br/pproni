//! R2's square (ticket #28). With a mask that frames the subject (EIX left+right, or all four), the
//! mask and EIX decide: the largest square, centred on the frame. With no usable mask, the saliency
//! map places it: always the largest real square, pinned edges never move, and the free long-axis
//! edges slide to centre the square on the salient region (MSR). New canvas only when that square
//! would cut off more than `R2_LOSS_MAX` of the MSR, only on free short-axis edges, and only as much
//! as a stretch of at most `R2_STRETCH_MAX` can fill. Pure geometry once the map is made.

use super::geometry::Rect;
use super::plan::{Pins, SquarePlan};
use super::saliency::Saliency;
use crate::core::config::{R2_LOSS_MAX, R2_STRETCH_MAX};
use image::RgbImage;

/// What R2 cuts, in `prep.original`'s pixels. `square` may start before 0 on the short axis: that
/// overhang is new canvas, filled by stretching the background bands either side of `msr`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct R2Plan {
    pub square: SquarePlan,
    /// The salient region; `None` when no pixel is salient or saliency was not used.
    pub msr: Option<Rect>,
    /// Its weighted centre, rounded.
    pub cog: Option<(i64, i64)>,
    pub how: R2How,
}

/// Which case of ticket #28 the square came from, for the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum R2How {
    /// The mask and EIX frame the subject: the largest square, centred on the frame.
    FromMask,
    /// No usable mask and nothing salient: the largest square, centred on the frame.
    Centred,
    /// The largest real square, keeping `kept_pct` of the MSR along the long axis (at least
    /// `1 - R2_LOSS_MAX`).
    Real { kept_pct: u32 },
    /// New canvas on the short axis, `lo`/`hi` pixels before/after the image, on free edges only.
    /// `capped`: the `R2_STRETCH_MAX` cap stopped it short of holding the whole MSR, so the long axis
    /// was placed to keep the most salient pixels.
    Extend { lo: u32, hi: u32, capped: bool },
}

/// R2's square when the mask and EIX frame the subject: the largest square, centred on the frame.
pub fn from_mask(original: &RgbImage) -> R2Plan {
    let (w, h) = original.dimensions();
    R2Plan { square: centred(w, h), msr: None, cog: None, how: R2How::FromMask }
}

/// R2's square for `original` with no usable mask, from the saliency of `working` (the same
/// picture, smaller). `pins`: the touched edges, which keep their place.
pub fn from_saliency(original: &RgbImage, working: &RgbImage, pins: Pins) -> R2Plan {
    let (w, h) = original.dimensions();
    let sal = Saliency::spectral_residual(working);
    let Some(msr_map) = sal.msr() else {
        return R2Plan { square: centred(w, h), msr: None, cog: None, how: R2How::Centred };
    };
    let (fx, fy) = (w as f32 / sal.w as f32, h as f32 / sal.h as f32);
    let msr = clamp_to(msr_map.scaled(fx, fy), w, h);
    let (cx, cy) = sal.cog(msr_map);
    let cog = (cx * fx, cy * fy);

    // Salient pixels along the long axis, each map line at its centre in original pixels.
    let horizontal = w > h;
    let f = if horizontal { fx } else { fy };
    let profile: Vec<(f32, u32)> = sal
        .salient_per_line(horizontal)
        .into_iter()
        .enumerate()
        .map(|(i, n)| ((i as f32 + 0.5) * f, n))
        .collect();

    let (square, how) = place(w, h, msr, cog, pins, &profile);
    R2Plan { square, msr: Some(msr), cog: Some((cog.0.round() as i64, cog.1.round() as i64)), how }
}

/// One axis of the frame, as `place` reads it. `pin_lo`/`pin_hi`: the edge at 0 / at `dim` is
/// touched and keeps its place.
#[derive(Debug, Clone, Copy)]
struct Axis {
    dim: u32,
    lo: u32,
    hi: u32,
    cog: f32,
    pin_lo: bool,
    pin_hi: bool,
}

/// Size and place the square. `profile` is the salient-pixel count per line of the long axis, at
/// each line's position in original pixels.
fn place(w: u32, h: u32, msr: Rect, cog: (f32, f32), pins: Pins, profile: &[(f32, u32)]) -> (SquarePlan, R2How) {
    let x = Axis { dim: w, lo: msr.x, hi: msr.x + msr.w, cog: cog.0, pin_lo: pins.left, pin_hi: pins.right };
    let y = Axis { dim: h, lo: msr.y, hi: msr.y + msr.h, cog: cog.1, pin_lo: pins.top, pin_hi: pins.bottom };
    // The short axis is the one a square may outgrow; on a square frame neither is.
    let horizontal_long = w > h;
    let (long, short) = if horizontal_long { (x, y) } else { (y, x) };
    let to_plan = |side: u32, long_pos: i64, short_pos: i64| {
        if horizontal_long {
            SquarePlan { side, x: long_pos, y: short_pos }
        } else {
            SquarePlan { side, x: short_pos, y: long_pos }
        }
    };

    // 1. The largest real square, on the CoG along the long axis. Fine when little of the MSR is lost.
    let s_real = short.dim;
    let pos = pinned_or(long, s_real, on_cog(long, s_real));
    let kept = overlap(pos, s_real, long.lo, long.hi) as f32 / (long.hi - long.lo).max(1) as f32;
    if kept >= 1.0 - R2_LOSS_MAX {
        return (to_plan(s_real, pos, 0), R2How::Real { kept_pct: (kept * 100.0).round() as u32 });
    }

    // 2. Add canvas on the short axis, on free edges only. With both free, split by where the CoG
    // sits: the side it is near gets less. Each side at most `R2_STRETCH_MAX` of its background band.
    let extend = (long.hi - long.lo).saturating_sub(s_real);
    let p = (short.cog / s_real as f32).clamp(0.0, 1.0);
    let (want_lo, want_hi) = match (short.pin_lo, short.pin_hi) {
        (true, true) => (0, 0),
        (true, false) => (0, extend),
        (false, true) => (extend, 0),
        (false, false) => {
            let lo = (p * extend as f32).round() as u32;
            (lo, extend - lo)
        }
    };
    let cap = |band: u32| (band as f32 * R2_STRETCH_MAX).floor() as u32;
    let lo = want_lo.min(cap(short.lo));
    let hi = want_hi.min(cap(s_real.saturating_sub(short.hi)));
    let side = s_real + lo + hi;
    let capped = lo + hi < extend;

    // 3. The long axis: on the CoG keeping the MSR whole, or, when capped, where the most salient
    // pixels fit. A pinned edge overrides both.
    let free_pos = if capped { most_salient(long, side, profile) } else { on_cog(long, side) };
    (to_plan(side, pinned_or(long, side, free_pos), -(lo as i64)), R2How::Extend { lo, hi, capped })
}

/// A pinned edge keeps its place: the square starts at 0 (or ends at `dim`); otherwise `free_pos`.
fn pinned_or(axis: Axis, side: u32, free_pos: i64) -> i64 {
    match (axis.pin_lo, axis.pin_hi) {
        (true, _) => 0,
        (false, true) => axis.dim.saturating_sub(side) as i64,
        (false, false) => free_pos,
    }
}

/// Where a `side` square starts on `axis`: centred on the CoG, then slid only as far as needed to
/// hold the whole MSR (when it fits), and kept inside the frame.
fn on_cog(axis: Axis, side: u32) -> i64 {
    let pos = centre_clamped(axis.cog, side, axis.dim);
    if side < axis.hi - axis.lo {
        return pos;
    }
    let (min, max) = ((axis.hi as i64 - side as i64).max(0), (axis.lo as i64).min(axis.dim as i64 - side as i64));
    pos.clamp(min, max.max(min))
}

/// A `side` square centred on `centre`, kept inside `[0, dim)`.
fn centre_clamped(centre: f32, side: u32, dim: u32) -> i64 {
    let pos = (centre - side as f32 / 2.0).round() as i64;
    pos.clamp(0, dim.saturating_sub(side) as i64)
}

/// Where a `side` square keeps the most salient pixels of `profile`; ties go to the start nearest
/// the CoG-centred one.
fn most_salient(axis: Axis, side: u32, profile: &[(f32, u32)]) -> i64 {
    let preferred = centre_clamped(axis.cog, side, axis.dim);
    let last = axis.dim.saturating_sub(side) as i64;
    let kept = |pos: i64| -> u32 {
        profile.iter().filter(|(c, _)| *c >= pos as f32 && *c < (pos + side as i64) as f32).map(|(_, n)| n).sum()
    };
    (0..=last)
        .map(|pos| (kept(pos), -(pos - preferred).abs(), pos))
        .max()
        .map_or(0, |(_, _, pos)| pos)
}

/// How long `[pos, pos + side)` and `[lo, hi)` share.
fn overlap(pos: i64, side: u32, lo: u32, hi: u32) -> u32 {
    let a = pos.max(lo as i64);
    let b = (pos + side as i64).min(hi as i64);
    (b - a).max(0) as u32
}

/// The largest square, centred on the frame.
fn centred(w: u32, h: u32) -> SquarePlan {
    let side = w.min(h);
    SquarePlan { side, x: ((w - side) / 2) as i64, y: ((h - side) / 2) as i64 }
}

fn clamp_to(r: Rect, w: u32, h: u32) -> Rect {
    let x = r.x.min(w.saturating_sub(1));
    let y = r.y.min(h.saturating_sub(1));
    Rect { x, y, w: r.w.min(w - x), h: r.h.min(h - y) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat_profile() -> Vec<(f32, u32)> {
        Vec::new()
    }

    #[test]
    fn the_square_is_the_whole_short_side_centred_on_the_cog() {
        // 800x1200, a small MSR low in the frame: the 800 square, slid down to centre on the CoG.
        let msr = Rect { x: 300, y: 700, w: 200, h: 200 };
        let (plan, how) = place(800, 1200, msr, (400.0, 790.0), Pins::NONE, &flat_profile());
        assert_eq!(how, R2How::Real { kept_pct: 100 });
        assert_eq!((plan.side, plan.x, plan.y), (800, 0, 390));
    }

    #[test]
    fn a_pinned_edge_never_moves() {
        // Same MSR, but the top is touched: the square stays at y 0 whatever the CoG says.
        let msr = Rect { x: 300, y: 300, w: 200, h: 200 };
        let pins = Pins { top: true, ..Pins::NONE };
        let (plan, _) = place(800, 1200, msr, (400.0, 400.0), pins, &flat_profile());
        assert_eq!((plan.side, plan.y), (800, 0));
        let pins = Pins { bottom: true, ..Pins::NONE };
        let (plan, _) = place(800, 1200, msr, (400.0, 400.0), pins, &flat_profile());
        assert_eq!(plan.y, 400);
    }

    #[test]
    fn a_small_loss_stays_on_real_pixels() {
        // MSR 2200 tall, a 2000 square on its CoG keeps 2000/2200 = 91%, above 80%.
        let msr = Rect { x: 500, y: 400, w: 800, h: 2200 };
        let (plan, how) = place(2000, 3000, msr, (900.0, 1500.0), Pins::NONE, &flat_profile());
        assert_eq!(how, R2How::Real { kept_pct: 91 });
        assert_eq!((plan.side, plan.x, plan.y), (2000, 0, 500));
    }

    #[test]
    fn a_big_loss_extends_by_the_cog_bias() {
        // MSR 400x2600: a 2000 square keeps 77%, under 80%, so 600 px of canvas, split by the CoG's
        // place on X (p = 0.4): 240 left, 360 right. Caps: left band 600 -> 252, right 1000 -> 420.
        let msr = Rect { x: 600, y: 200, w: 400, h: 2600 };
        let (plan, how) = place(2000, 3000, msr, (800.0, 1500.0), Pins::NONE, &flat_profile());
        assert_eq!(how, R2How::Extend { lo: 240, hi: 360, capped: false });
        assert_eq!((plan.side, plan.x), (2600, -240));
        assert_eq!(plan.y, 200, "the whole MSR is kept");
    }

    #[test]
    fn a_pinned_short_edge_gets_no_canvas() {
        // As above, the left edge touched: all 600 px go right, capped at 420.
        let msr = Rect { x: 600, y: 200, w: 400, h: 2600 };
        let pins = Pins { left: true, ..Pins::NONE };
        let (plan, how) = place(2000, 3000, msr, (800.0, 1500.0), pins, &flat_profile());
        assert_eq!(how, R2How::Extend { lo: 0, hi: 420, capped: true });
        assert_eq!((plan.side, plan.x), (2420, 0));
    }

    #[test]
    fn the_stretch_cap_is_never_exceeded_and_the_long_axis_follows_the_salient_pixels() {
        // MSR hugs the left edge (no left band) and leaves 200 px right: hi is capped at 84.
        let msr = Rect { x: 0, y: 0, w: 1800, h: 3000 };
        // Salient pixels only near the bottom.
        let profile: Vec<(f32, u32)> = (0..64).map(|i| ((i as f32 + 0.5) * 3000.0 / 64.0, if i > 50 { 10 } else { 0 })).collect();
        let (plan, how) = place(2000, 3000, msr, (1700.0, 1500.0), Pins::NONE, &profile);
        let R2How::Extend { lo, hi, capped } = how else { panic!("{how:?}") };
        assert!(capped);
        assert_eq!(lo, 0, "no band on the left");
        assert_eq!(hi, (200.0 * R2_STRETCH_MAX).floor() as u32);
        assert_eq!(plan.side, 2000 + hi);
        // The salient lines run to 2976.6; the first start that holds them all is 893.
        assert_eq!(plan.y, 893, "slid down to the salient pixels, no further than needed");
    }
}

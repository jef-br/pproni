//! Saliency for R2 (ticket #28): spectral residual (Hou & Zhang, 2007) on a small luma copy. The
//! log amplitude spectrum minus its local average is what is unexpected in the picture; transformed
//! back with the original phase, it lights up the eye-catching parts. [`Saliency::msr`] is the box
//! round the salient pixels, [`Saliency::cog`] their weighted centre. See ticket #28.

use crate::core::config::{R2_SALIENCY_BLUR_SIGMA, R2_SALIENCY_SIDE, R2_SALIENCY_THRESHOLD_X_MEAN};
use crate::core::processor::routes::center_and_stretch::flatness::gaussian;
use crate::core::shot_classifier::geometry::Rect;
use image::{imageops, imageops::FilterType, RgbImage};
use std::f32::consts::PI;

/// A saliency map, row-major, `w` x `h`, values in `[0, 1]`.
#[derive(Debug, Clone)]
pub struct Saliency {
    pub w: usize,
    pub h: usize,
    pub values: Vec<f32>,
    /// `values` above `R2_SALIENCY_THRESHOLD_X_MEAN` times their mean.
    pub salient: Vec<bool>,
}

impl Saliency {
    /// The map of `img`, at `R2_SALIENCY_SIDE` on its longest side.
    pub fn spectral_residual(img: &RgbImage) -> Saliency {
        let (iw, ih) = img.dimensions();
        let long = iw.max(ih).max(1) as f32;
        let side = R2_SALIENCY_SIDE as f32;
        let w = ((iw as f32 * side / long).round() as u32).max(1);
        let h = ((ih as f32 * side / long).round() as u32).max(1);
        let small = imageops::resize(img, w, h, FilterType::Triangle);
        let luma: Vec<f32> =
            small.pixels().map(|p| 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32).collect();
        Saliency::from_luma(&luma, w as usize, h as usize)
    }

    /// The map of a luma grid. Split out so tests need no picture.
    pub fn from_luma(luma: &[f32], w: usize, h: usize) -> Saliency {
        // The mean brightness taken out first: it is no part of what stands out, and its huge
        // zero-frequency term would otherwise swamp the residual.
        let mean = luma.iter().sum::<f32>() / (w * h).max(1) as f32;
        // The transform sees the picture as repeating, so its borders would read as hard edges
        // and light up. Mirrored four ways (2w x 2h), every border meets itself and reads smooth.
        let (mw, mh) = (2 * w, 2 * h);
        let mut re = vec![0f32; mw * mh];
        for y in 0..mh {
            let sy = if y < h { y } else { mh - 1 - y };
            for x in 0..mw {
                let sx = if x < w { x } else { mw - 1 - x };
                re[y * mw + x] = luma[sy * w + sx] - mean;
            }
        }
        let mut im = vec![0f32; mw * mh];
        dft2(&mut re, &mut im, mw, mh, false);

        // Log amplitude, its 3x3 local average, and the phase. `ln(1 + a)`, so a frequency with no
        // energy reads 0, not a deep spike that rings through the whole map.
        let amp: Vec<f32> = re.iter().zip(&im).map(|(r, i)| r.hypot(*i).ln_1p()).collect();
        let avg = box3(&amp, mw, mh);
        for k in 0..mw * mh {
            let phase = im[k].atan2(re[k]);
            let mag = (amp[k] - avg[k]).exp();
            re[k] = mag * phase.cos();
            im[k] = mag * phase.sin();
        }
        dft2(&mut re, &mut im, mw, mh, true);

        // Back to the picture's own quarter.
        let raw: Vec<f32> = (0..w * h)
            .map(|k| {
                let m = (k / w) * mw + k % w;
                re[m] * re[m] + im[m] * im[m]
            })
            .collect();
        let mut values = gaussian(&raw, w, h, R2_SALIENCY_BLUR_SIGMA);
        let max = values.iter().cloned().fold(0f32, f32::max);
        if max > 0.0 && max.is_finite() {
            values.iter_mut().for_each(|v| *v /= max);
        } else {
            values.iter_mut().for_each(|v| *v = 0.0);
        }
        let mean = values.iter().sum::<f32>() / (w * h).max(1) as f32;
        let threshold = mean * R2_SALIENCY_THRESHOLD_X_MEAN;
        let salient = values.iter().map(|&v| v > 0.0 && v > threshold).collect();
        Saliency { w, h, values, salient }
    }

    /// The Most Salient Region: the box round every salient pixel, in map pixels. `None` when no
    /// pixel is salient.
    pub fn msr(&self) -> Option<Rect> {
        let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
        for y in 0..self.h {
            for x in 0..self.w {
                if self.salient[y * self.w + x] {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
            }
        }
        (x0 != usize::MAX).then(|| Rect::from_bounds(x0 as u32, y0 as u32, x1 as u32, y1 as u32))
    }

    /// The saliency-weighted centre of `msr`, in map pixels (a pixel's centre is at `+0.5`).
    pub fn cog(&self, msr: Rect) -> (f32, f32) {
        let (mut sx, mut sy, mut total) = (0f32, 0f32, 0f32);
        for y in msr.y as usize..(msr.y + msr.h) as usize {
            for x in msr.x as usize..(msr.x + msr.w) as usize {
                let v = self.values[y * self.w + x];
                sx += v * (x as f32 + 0.5);
                sy += v * (y as f32 + 0.5);
                total += v;
            }
        }
        if total > 0.0 {
            (sx / total, sy / total)
        } else {
            (msr.x as f32 + msr.w as f32 / 2.0, msr.y as f32 + msr.h as f32 / 2.0)
        }
    }

    /// How many salient pixels lie on each map column (`horizontal`) or row.
    pub fn salient_per_line(&self, horizontal: bool) -> Vec<u32> {
        let n = if horizontal { self.w } else { self.h };
        let mut out = vec![0u32; n];
        for y in 0..self.h {
            for x in 0..self.w {
                if self.salient[y * self.w + x] {
                    out[if horizontal { x } else { y }] += 1;
                }
            }
        }
        out
    }
}

/// 3x3 box average, the edge pixel repeated past the border.
fn box3(src: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut out = vec![0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0;
            for dy in -1i64..=1 {
                for dx in -1i64..=1 {
                    let xx = (x as i64 + dx).clamp(0, w as i64 - 1) as usize;
                    let yy = (y as i64 + dy).clamp(0, h as i64 - 1) as usize;
                    acc += src[yy * w + xx];
                }
            }
            out[y * w + x] = acc / 9.0;
        }
    }
    out
}

/// In-place 2-D discrete Fourier transform, rows then columns. Plain DFT: the map is at most
/// `R2_SALIENCY_SIDE` a side, so no FFT is needed. `inverse` divides by `w * h`.
fn dft2(re: &mut [f32], im: &mut [f32], w: usize, h: usize, inverse: bool) {
    let mut line_re = Vec::new();
    let mut line_im = Vec::new();
    for y in 0..h {
        line_re.clear();
        line_im.clear();
        line_re.extend_from_slice(&re[y * w..(y + 1) * w]);
        line_im.extend_from_slice(&im[y * w..(y + 1) * w]);
        let (r, i) = dft1(&line_re, &line_im, inverse);
        re[y * w..(y + 1) * w].copy_from_slice(&r);
        im[y * w..(y + 1) * w].copy_from_slice(&i);
    }
    for x in 0..w {
        line_re.clear();
        line_im.clear();
        line_re.extend((0..h).map(|y| re[y * w + x]));
        line_im.extend((0..h).map(|y| im[y * w + x]));
        let (r, i) = dft1(&line_re, &line_im, inverse);
        for y in 0..h {
            re[y * w + x] = r[y];
            im[y * w + x] = i[y];
        }
    }
}

fn dft1(re: &[f32], im: &[f32], inverse: bool) -> (Vec<f32>, Vec<f32>) {
    let n = re.len();
    let sign = if inverse { 1.0 } else { -1.0 };
    let scale = if inverse { 1.0 / n as f32 } else { 1.0 };
    let (cos, sin): (Vec<f32>, Vec<f32>) =
        (0..n).map(|k| 2.0 * PI * k as f32 / n as f32).map(|a| (a.cos(), sign * a.sin())).unzip();
    let mut out_re = vec![0f32; n];
    let mut out_im = vec![0f32; n];
    for k in 0..n {
        let (mut sr, mut si) = (0f32, 0f32);
        for t in 0..n {
            let j = (k * t) % n;
            sr += re[t] * cos[j] - im[t] * sin[j];
            si += re[t] * sin[j] + im[t] * cos[j];
        }
        out_re[k] = sr * scale;
        out_im[k] = si * scale;
    }
    (out_re, out_im)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dft_round_trips() {
        let (w, h) = (7, 5);
        let src: Vec<f32> = (0..w * h).map(|k| ((k * 37) % 11) as f32).collect();
        let (mut re, mut im) = (src.clone(), vec![0f32; w * h]);
        dft2(&mut re, &mut im, w, h, false);
        dft2(&mut re, &mut im, w, h, true);
        for k in 0..w * h {
            assert!((re[k] - src[k]).abs() < 1e-3 && im[k].abs() < 1e-3, "pixel {k}");
        }
    }

    #[test]
    fn a_lone_blob_is_the_salient_region() {
        // A grey 64x40 field with one bright 6x6 square off to the right: the MSR covers it and the
        // CoG sits on it.
        let (w, h) = (64, 40);
        let mut luma = vec![100f32; w * h];
        for y in 10..16 {
            for x in 44..50 {
                luma[y * w + x] = 250.0;
            }
        }
        let s = Saliency::from_luma(&luma, w, h);
        let msr = s.msr().expect("the blob is salient");
        assert!(msr.x <= 44 && msr.x + msr.w >= 50, "{msr:?}");
        assert!(msr.y <= 10 && msr.y + msr.h >= 16, "{msr:?}");
        let (cx, cy) = s.cog(msr);
        assert!((cx - 47.0).abs() < 4.0 && (cy - 13.0).abs() < 4.0, "cog ({cx}, {cy})");
    }
}

//! Headcut for a picture in which YuNet found no face. Reads the BiRefNet mask's width row by
//! row, looks for head → neck → shoulders and returns the first row the cut keeps, or the check
//! that refused the picture. No model. The caller has already checked: headcuts on, zero faces,
//! top edge free (EIX `0xxx`). Rows are working-resolution rows of the picture after framing,
//! counted from the top. The decisions behind each step: see
//! docs/work-state/2026-12-03-headcut-epic-plan.md.

use crate::core::config;
use crate::core::shot_classifier::Mask;
use image::RgbImage;

/// Why [`find_cut`] placed no cut: one variant per check, in the order the checks run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NoCut {
    /// Check 1: no head → neck → shoulders, nor long hair over shoulders (an empty mask too).
    NoPattern,
    /// Check 2: the mask box's height / width is outside the human range.
    Proportions,
    /// Check 3: no foreground pixel from crown to chin has red as its strongest channel.
    RedVeto,
    /// Long hair over shoulders passed every check; no cut until calibration shows that path works.
    LongHair,
}

/// The first row the cut keeps, or why there is no cut. `image` and `mask` are the same size: the
/// picture after framing, at working resolution. Checks in order, the first failure answers:
/// head → neck → shoulders (or long hair over shoulders), mask proportions, red veto.
pub fn find_cut(image: &RgbImage, mask: &Mask) -> Result<u32, NoCut> {
    let profile = Profile::of(mask).ok_or(NoCut::NoPattern)?;
    let head = find_head(image, mask, &profile).ok_or(NoCut::NoPattern)?;
    if !human_proportions(&profile) {
        return Err(NoCut::Proportions);
    }
    if !red_in_head(image, mask, &head) {
        return Err(NoCut::RedVeto);
    }
    // TODO(#38) switch-over point: long hair gets no cut until calibration shows the path works;
    // then remove this check.
    if head.from_hair {
        return Err(NoCut::LongHair);
    }
    Ok(head.crown + (config::HEURISTIC_PHILTRUM_SHARE * head.height).round() as u32)
}

/// A head found in the profile: its crown row and its height (crown to chin), in rows.
struct Head {
    crown: u32,
    height: f32,
    /// Found through long hair over the shoulders, not through a neck dip.
    from_hair: bool,
}

/// The mask's tight box and its width profile: `widths[k]` is box row k (k = 0 is the crown),
/// left-most to right-most foreground pixel (0 for an empty row), smoothed.
struct Profile {
    top: u32,
    height: u32,
    width: u32,
    widths: Vec<f32>,
}

impl Profile {
    /// `None` for an empty mask.
    fn of(mask: &Mask) -> Option<Profile> {
        let spans: Vec<Option<(u32, u32)>> = (0..mask.height)
            .map(|y| {
                let left = (0..mask.width).find(|&x| mask.get(x, y))?;
                let right = (0..mask.width).rev().find(|&x| mask.get(x, y))?;
                Some((left, right))
            })
            .collect();
        let top = spans.iter().position(Option::is_some)?;
        let bottom = spans.iter().rposition(Option::is_some)?;
        let left = spans.iter().flatten().map(|s| s.0).min()?;
        let right = spans.iter().flatten().map(|s| s.1).max()?;
        let raw: Vec<f32> = spans[top..=bottom]
            .iter()
            .map(|s| s.map_or(0.0, |(l, r)| (r - l + 1) as f32))
            .collect();
        Some(Profile {
            top: top as u32,
            height: (bottom - top + 1) as u32,
            width: right - left + 1,
            widths: smoothed(&raw, config::HEURISTIC_SMOOTH_ROWS),
        })
    }
}

/// Check 1: head → neck → shoulders, else long hair over shoulders in the first band.
fn find_head(image: &RgbImage, mask: &Mask, p: &Profile) -> Option<Head> {
    let w = &p.widths;
    let band = ((config::HEURISTIC_FIRST_BAND_SHARE * p.height as f32) as usize + 1).min(w.len());
    let (height, from_hair) = match neck_scan(w, band) {
        Neck::Found(neck) => (head_height_from_neck(neck), false),
        Neck::DipOnly => return None,
        Neck::NoDip => {
            let shoulders = hair_shoulders(w, band)?;
            if !hair_confirmed(image, mask, p.top, p.top + shoulders as u32) {
                return None;
            }
            (shoulders as f32 / config::HEURISTIC_HEADS_TO_SHOULDERS, true)
        }
    };
    Some(Head { crown: p.top, height, from_hair })
}

/// What [`neck_scan`] found.
#[derive(Debug, PartialEq)]
enum Neck {
    /// Shoulders below a neck dip: the neck's narrowest row, counted from the crown.
    Found(usize),
    /// A neck dip, but no shoulders in the band.
    DipOnly,
    /// No neck dip in the first band.
    NoDip,
}

/// Wide → narrower → widest in the smoothed widths `w` (index 0 = crown). The head width is the
/// widest row until the width dips to `NECK_MAX_SHARE` of it; the neck is the narrowest row after
/// that; the shoulders are the first row at `SHOULDER_RATIO` × head width. Searches rows
/// `0..band`; once a dip shows the head, the band reaches `BAND_HEADS` head heights.
fn neck_scan(w: &[f32], band: usize) -> Neck {
    let (mut end, mut k) = (band, 0);
    let (mut head_w, mut neck_w, mut neck) = (0.0f32, f32::INFINITY, 0);
    let mut dip = false;
    while k < end {
        let x = w[k];
        if dip && x >= config::HEURISTIC_SHOULDER_RATIO * head_w {
            return Neck::Found(neck);
        }
        if !dip && x > head_w {
            (head_w, neck_w) = (x, f32::INFINITY);
        } else if x < neck_w {
            (neck_w, neck) = (x, k);
            dip |= x <= config::HEURISTIC_NECK_MAX_SHARE * head_w;
            if dip {
                let reach = (config::HEURISTIC_BAND_HEADS * head_height_from_neck(k)) as usize + 1;
                end = end.max(reach).min(w.len());
            }
        }
        k += 1;
    }
    if dip {
        Neck::DipOnly
    } else {
        Neck::NoDip
    }
}

/// Head height (crown to chin) when the neck's narrowest row is `neck` rows below the crown:
/// chin = neck + `CHIN_BELOW_NECK_SHARE` × head height, solved for the head height.
fn head_height_from_neck(neck: usize) -> f32 {
    neck as f32 / (1.0 - config::HEURISTIC_CHIN_BELOW_NECK_SHARE)
}

/// Long hair hides the neck. The shoulders are the first row at `SHOULDER_RATIO` × the head width,
/// the head running from the crown down to that row / `HEADS_TO_SHOULDERS`. Rows `1..band`.
fn hair_shoulders(w: &[f32], band: usize) -> Option<usize> {
    let mut widest: Vec<f32> = Vec::with_capacity(band); // widest[k]: the widest of rows 0..=k
    for &x in &w[..band] {
        widest.push(widest.last().map_or(x, |&m| m.max(x)));
    }
    (1..band).find(|&row| {
        let chin = (row as f32 / config::HEURISTIC_HEADS_TO_SHOULDERS) as usize;
        w[row] >= config::HEURISTIC_SHOULDER_RATIO * widest[chin]
    })
}

/// Long hair: vertical strands give mostly horizontal gradients. True when, in rows `top..bottom`,
/// at least `HAIR_MIN_X_SHARE` of the brightness steps between neighbouring foreground pixels run
/// along x. Steps across the mask's edge are left out: the edge is the outline, not hair.
fn hair_confirmed(image: &RgbImage, mask: &Mask, top: u32, bottom: u32) -> bool {
    let brightness = |x, y| image.get_pixel(x, y).0.iter().map(|&c| u32::from(c)).sum::<u32>();
    let (mut along_x, mut along_y) = (0u64, 0u64);
    for y in top..bottom {
        for x in (0..mask.width).filter(|&x| mask.get(x, y)) {
            let here = brightness(x, y);
            if mask.get(x + 1, y) {
                along_x += u64::from(here.abs_diff(brightness(x + 1, y)));
            }
            if y + 1 < bottom && mask.get(x, y + 1) {
                along_y += u64::from(here.abs_diff(brightness(x, y + 1)));
            }
        }
    }
    let total = along_x + along_y;
    total > 0 && along_x as f32 >= config::HEURISTIC_HAIR_MIN_X_SHARE * total as f32
}

/// Check 2: the mask box's height / width is in the human range (rules out wide, flat objects).
fn human_proportions(p: &Profile) -> bool {
    let ratio = p.height as f32 / p.width as f32;
    (config::HEURISTIC_HUMAN_ASPECT_MIN..=config::HEURISTIC_HUMAN_ASPECT_MAX).contains(&ratio)
}

/// Check 3, the red veto: skin always has red as its strongest channel, so the head (crown to
/// chin) needs at least one foreground pixel where red beats both green and blue.
fn red_in_head(image: &RgbImage, mask: &Mask, head: &Head) -> bool {
    let chin = head.crown + head.height.round() as u32;
    (head.crown..=chin).any(|y| {
        (0..mask.width).any(|x| {
            mask.get(x, y) && {
                let [r, g, b] = image.get_pixel(x, y).0;
                r > g && r > b
            }
        })
    })
}

/// Centred moving average over `rows` rows (odd), shortened at both ends.
fn smoothed(w: &[f32], rows: usize) -> Vec<f32> {
    let half = rows / 2;
    (0..w.len())
        .map(|k| {
            let (lo, hi) = (k.saturating_sub(half), (k + half).min(w.len() - 1));
            w[lo..=hi].iter().sum::<f32>() / (hi - lo + 1) as f32
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    /// Red is the strongest channel.
    const SKIN: Rgb<u8> = Rgb([200, 150, 120]);
    /// Blue is the strongest channel.
    const BLUE_GREY: Rgb<u8> = Rgb([90, 100, 140]);

    /// A `w` x `h` mask whose row `top + k` is `widths[k]` pixels wide, centred.
    fn silhouette(w: u32, h: u32, top: u32, widths: &[u32]) -> Mask {
        let mut data = vec![0u8; (w * h) as usize];
        for (k, &row_w) in widths.iter().enumerate() {
            let y = top + k as u32;
            let left = (w - row_w) / 2;
            for x in left..left + row_w {
                data[(y * w + x) as usize] = 255;
            }
        }
        Mask { width: w, height: h, data }
    }

    /// `rows` rows of a person: head 100 px wide, a V-shaped neck narrowest (40 px) 110 rows below
    /// the crown, shoulders reaching 250 px.
    fn person(rows: u32) -> Vec<u32> {
        (0..rows)
            .map(|k| match k {
                0..=39 => 20 + 2 * k,             // crown, rounding out
                40..=79 => 100,                   // head
                80..=109 => 100 - 2 * (k - 80),   // jaw into the neck
                110..=124 => 40 + 2 * (k - 110),  // narrowest at 110
                125..=139 => 70 + 12 * (k - 125), // shoulder slope
                _ => 250,
            })
            .collect()
    }

    /// Where `person` with its crown at `crown` is cut: its chin from the narrowest neck row.
    fn person_cut(crown: u32) -> u32 {
        let head_h = 110.0 / (1.0 - config::HEURISTIC_CHIN_BELOW_NECK_SHARE);
        crown + (config::HEURISTIC_PHILTRUM_SHARE * head_h).round() as u32
    }

    /// `rows` rows of long hair over shoulders: no neck dip, the shoulders rise from row 180.
    fn long_hair(rows: u32) -> Vec<u32> {
        (0..rows)
            .map(|k| match k {
                0..=39 => 20 + 2 * k,             // crown, rounding out
                40..=179 => 100 + (k - 40) / 4,   // hair past the neck, slowly wider
                180..=199 => 135 + 8 * (k - 180), // shoulders under the hair
                _ => 295,
            })
            .collect()
    }

    /// Vertical strands 3 px wide in two browns; red is the strongest channel in both.
    fn strands(w: u32, h: u32) -> RgbImage {
        RgbImage::from_fn(w, h, |x, _| {
            if (x / 3) % 2 == 0 {
                Rgb([110, 75, 45])
            } else {
                Rgb([170, 125, 80])
            }
        })
    }

    #[test]
    fn neck_is_the_narrowest_row_below_the_head() {
        let p = Profile::of(&silhouette(400, 700, 40, &person(600))).unwrap();
        assert_eq!(p.top, 40);
        assert_eq!(neck_scan(&p.widths, p.widths.len()), Neck::Found(110));
    }

    #[test]
    fn head_neck_shoulders_are_cut_at_the_philtrum_row() {
        let mask = silhouette(400, 700, 40, &person(600));
        let image = RgbImage::from_pixel(400, 700, SKIN);
        assert_eq!(find_cut(&image, &mask), Ok(person_cut(40))); // 130 with the starting values
    }

    #[test]
    fn band_reaches_two_head_heights_once_the_head_is_found() {
        // Head-and-shoulders crop, 250 rows: the first band ends 100 rows below the crown, above
        // the shoulders (132); only the stretched band finds them.
        let mask = silhouette(400, 400, 40, &person(250));
        let image = RgbImage::from_pixel(400, 400, SKIN);
        assert_eq!(find_cut(&image, &mask), Ok(person_cut(40)));
    }

    #[test]
    fn long_hair_over_shoulders_waits_for_calibration() {
        let mask = silhouette(400, 700, 40, &long_hair(600));
        assert_eq!(find_cut(&strands(400, 700), &mask), Err(NoCut::LongHair));
    }

    #[test]
    fn long_hair_silhouette_without_strands_has_no_pattern() {
        let mask = silhouette(400, 700, 40, &long_hair(600));
        let image = RgbImage::from_pixel(400, 700, SKIN);
        assert_eq!(find_cut(&image, &mask), Err(NoCut::NoPattern));
    }

    #[test]
    fn rectangle_has_no_pattern_even_with_strands() {
        let mask = silhouette(400, 700, 40, &[200; 500]);
        assert_eq!(find_cut(&strands(400, 700), &mask), Err(NoCut::NoPattern));
    }

    #[test]
    fn wide_flat_object_fails_the_proportions() {
        // A knob, a neck and a wide flat body: the pattern is there, the shape is not human.
        let widths: Vec<u32> = (0..120)
            .map(|k| match k {
                0..=19 => 30 + 2 * k,
                20..=39 => 70,
                40..=54 => 70 - 2 * (k - 40),
                55..=59 => 40 + 2 * (k - 55),
                60..=64 => 50 + 150 * (k - 60),
                _ => 800,
            })
            .collect();
        let mask = silhouette(1000, 300, 100, &widths);
        let image = RgbImage::from_pixel(1000, 300, SKIN);
        assert_eq!(find_cut(&image, &mask), Err(NoCut::Proportions));
    }

    #[test]
    fn head_without_red_is_vetoed() {
        let mask = silhouette(400, 700, 40, &person(600));
        // No red down to row 200 (the head ends near row 162); red below does not count.
        let image = RgbImage::from_fn(400, 700, |_, y| if y < 200 { BLUE_GREY } else { SKIN });
        assert_eq!(find_cut(&image, &mask), Err(NoCut::RedVeto));
    }

    #[test]
    fn navel_to_knee_crop_has_no_pattern() {
        // Image 33's shape: no head, top to bottom of a square picture, sides tapering.
        let widths: Vec<u32> = (0..1024).map(|k| 910 - k / 4).collect();
        let mask = silhouette(1024, 1024, 0, &widths);
        let image = RgbImage::from_pixel(1024, 1024, SKIN);
        assert_eq!(find_cut(&image, &mask), Err(NoCut::NoPattern));
    }

    #[test]
    fn empty_mask_has_no_pattern() {
        let mask = Mask { width: 50, height: 50, data: vec![0; 2500] };
        let image = RgbImage::from_pixel(50, 50, SKIN);
        assert_eq!(find_cut(&image, &mask), Err(NoCut::NoPattern));
    }
}

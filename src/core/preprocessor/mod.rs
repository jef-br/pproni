//! Preprocessor: load, then homogenize.
//!
//! **load** — decode, apply EXIF orientation, read the embedded ICC profile.
//!
//! **preprocess (homogenize)** — flatten any alpha onto white, colour-manage into sRGB, and produce
//! the working-resolution copy, plus `model_input`, the optimised copy only the model sees.
//! Downstream sees opaque sRGB pixels only: no alpha channel, no unknown colour space. Why two
//! resolutions, and the optimiser: see docs/architecture/01-why-two-resolutions.md.

pub mod heuristic;
pub mod maria_antonieta;
pub mod optimizer;

use super::config::WORKING_SIZE;
use super::options::Options;
use super::shot_classifier::geometry::Rect;
use super::trace;
use fast_image_resize as fir;
use image::{DynamicImage, ImageReader, RgbImage};
use std::path::Path;
use tintbox::format::decode::TYPE_RGB_8;
use tintbox::profile::{virtuals::build_srgb_profile, ColorSpace, Profile, RenderingIntent};
use tintbox::sig::Signature;
use tintbox::transform::Transform;

/// A decoded, correctly-oriented image plus whatever colour profile it declared.
pub struct Decoded {
    pub image: DynamicImage,
    pub icc_profile: Option<Vec<u8>>,
}

/// The two trims' tight boxes (`working` coordinates). See [`optimizer::optimize_both`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trims {
    /// Trim 1: the tight box around everything that is not backdrop.
    pub first: Rect,
    /// Trim 2: trim 1's box trimmed again, when that moved it by more than the tolerance.
    pub second: Option<Rect>,
}

impl Trims {
    /// No trims: for pictures built by hand in tests.
    pub const NONE: Trims = Trims { first: Rect { x: 0, y: 0, w: 0, h: 0 }, second: None };
}

/// How R1 frames the picture once `core::framing` has read the trims against the mask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Framing {
    /// R1 plans the square from the subject, as always.
    Free,
    /// The picture is padded on one axis (white bars): the square is cut from the content box (`working`
    /// coordinates) with equal padding either side of it, and nothing is aligned on the subject.
    CentreContent(Rect),
}

/// The homogenized image, at the two resolutions the pipeline works in.
pub struct Prepared {
    /// Full resolution, sRGB, EXIF-applied, alpha flattened onto white.
    pub original: RgbImage,
    /// The same image with its longest side reduced to `config::WORKING_SIZE` (never upscaled).
    /// True colour — the optimiser never touches it.
    pub working: RgbImage,
    /// The image BiRefNet sees: `working` after the optimiser (colour balance, then cropped to the
    /// product and its margin).
    pub model_input: RgbImage,
    /// Where `model_input` was cut from, in `working` coordinates.
    pub crop: Rect,
    /// The two trims' tight boxes, in `working` coordinates. `core::framing` reads them against the
    /// segmask once the model has run (once: on `model_input`).
    pub trims: Trims,
    /// What `core::framing` decided about the padding or frame round the picture. Set after the
    /// model has run; `Framing::Free` until then, and for most images after it.
    pub framing: Framing,
    /// The part of `original` left after flat letterbox/pillarbox bars are trimmed (`original`
    /// coordinates), or `None` when no bars were found. Only R1 reads it; the model never does.
    pub letterbox: Option<Rect>,
}

/// Load and homogenize in one call — what the pipeline uses.
pub fn prepare(path: &Path, options: &Options, trace: &mut trace::Session) -> Result<Prepared, String> {
    preprocess(load(path)?, options, trace)
}

/// Decode `path`, apply its EXIF orientation, and keep its ICC profile for the sRGB conversion.
pub fn load(path: &Path) -> Result<Decoded, String> {
    let reader = ImageReader::open(path)
        .map_err(|e| format!("open: {e}"))?
        .with_guessed_format()
        .map_err(|e| format!("format: {e}"))?;

    let mut decoder = reader.into_decoder().map_err(|e| format!("decode: {e}"))?;
    let orientation = image::ImageDecoder::orientation(&mut decoder)
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let icc_profile = image::ImageDecoder::icc_profile(&mut decoder).unwrap_or(None);

    let mut image = DynamicImage::from_decoder(decoder).map_err(|e| format!("decode: {e}"))?;
    image.apply_orientation(orientation);

    Ok(Decoded { image, icc_profile })
}

/// Flatten alpha onto white, colour-manage into sRGB, and derive the working-resolution copy and the
/// optimised crop the model sees.
///
/// `Err` when the optimiser finds nothing but backdrop: the image is not processed.
pub fn preprocess(decoded: Decoded, options: &Options, trace: &mut trace::Session) -> Result<Prepared, String> {
    let original = srgb_original(&decoded, trace);

    // Bars round a textured scene are found on full resolution, before the mask exists; `original` stays
    // whole. See docs/architecture/modules/core-preprocessor-optimizer.md.
    let report = optimizer::detect_letterbox(&original);
    let letterbox = report.keep;
    if trace.active() {
        // Stage 02. With no bars found the texture is never measured, so show the proxy on the
        // whole frame (trace only) to let it be judged on any image.
        let (proxy, texture, region) = match report.texture {
            Some(t) => (report.proxy, t, report.bars),
            None => {
                let (p, t) = optimizer::background_texture(&original);
                (p, t, None)
            }
        };
        let area = region.map_or(original.width() as u64 * original.height() as u64, |r| r.w as u64 * r.h as u64);
        trace.record(|r| {
            r.kinds = Some(report.kinds);
            r.bars = report.bars;
            r.keep = report.keep;
            r.proxy = proxy;
            r.proxy_share = proxy.map(|p| 100.0 * (p.w as u64 * p.h as u64) as f64 / area.max(1) as f64);
            r.texture = Some(texture);
        });
        trace.image(trace::stage::LETTERBOX, || trace::letterbox_view(&original, report.kinds, report.bars, proxy));
    }

    let working = downscale_to_working(&original);
    trace.record(|r| r.working_res = Some(working.dimensions()));

    // Only the model sees the balanced crop. `working` and `original` stay true colour: the exporter
    // composes from `original` and samples BGC/FGC from `working`.
    let both = optimizer::optimize_both(&working, trace)?;
    let (model_input, crop) = (both.model_input, both.crop);
    let trims = Trims { first: both.first, second: both.second };

    let _ = options; // Preserved for callers; headcutting is driven post-classify in `core::process_file`.
    Ok(Prepared { original, working, model_input, crop, trims, framing: Framing::Free, letterbox })
}

/// `Prepared::original` of `path` built again, pixel for pixel as [`preprocess`] built it: the same
/// load, flatten and colour steps, nothing traced. For `core::cut`, which gets the picture back after
/// `core::detect` dropped it to hold memory down.
pub fn rebuild_original(path: &Path) -> Result<RgbImage, String> {
    Ok(srgb_original(&load(path)?, &mut trace::Session::inert()))
}

/// The full-size picture: `decoded` flattened onto white, then colour-managed into sRGB. The one
/// place that builds `Prepared::original`; [`rebuild_original`] calls it with an inert trace.
fn srgb_original(decoded: &Decoded, trace: &mut trace::Session) -> RgbImage {
    let mut original = flatten_onto_white(&decoded.image);
    trace.image(trace::stage::ORIGINAL, || original.clone());
    trace.record(|r| r.full_res = Some(original.dimensions()));

    // Into sRGB before any pixel math. See docs/architecture/modules/core-preprocessor.md.
    if let Some(icc) = decoded.icc_profile.as_deref() {
        if is_srgb_profile(icc) {
            trace.record(|r| r.profile = Some("sRGB".to_owned()));
        } else {
            let (converted, done) = convert_to_srgb(original, icc);
            original = converted;
            let name = profile_name(icc).unwrap_or_else(|| "?".to_owned());
            trace.record(|r| r.profile = Some(if done { format!("{name} → sRGB") } else { format!("{name}, not converted") }));
        }
    } else {
        trace.record(|r| r.profile = Some("none, taken as sRGB".to_owned()));
    }
    original
}

// Composite onto white so transparent pixels become white pixels. The alpha channel is not carried
// forward — nothing downstream reads it.
fn flatten_onto_white(img: &DynamicImage) -> RgbImage {
    if !img.color().has_alpha() {
        return img.to_rgb8();
    }
    let rgba = img.to_rgba8();
    let mut rgb = RgbImage::new(rgba.width(), rgba.height());
    for (dst, src) in rgb.pixels_mut().zip(rgba.pixels()) {
        let a = src[3] as f32 / 255.0;
        for c in 0..3 {
            dst[c] = (src[c] as f32 * a + 255.0 * (1.0 - a)).round() as u8;
        }
    }
    rgb
}

// Reduce the longest side to WORKING_SIZE. An image already at or below that size is copied as-is —
// upscaling would invent detail the segmentation model would then read as real.
fn downscale_to_working(original: &RgbImage) -> RgbImage {
    let (w, h) = (original.width(), original.height());
    let longest = w.max(h);
    if longest <= WORKING_SIZE {
        return original.clone();
    }
    let scale = WORKING_SIZE as f64 / longest as f64;
    let target_w = ((w as f64 * scale).round() as u32).max(1);
    let target_h = ((h as f64 * scale).round() as u32).max(1);
    // Triangle filter (called "Bilinear" by this crate). The inputs cannot be refused: the buffer is an
    // `RgbImage`'s own, the pixel type matches it, and both sizes are at least 1.
    let source = fir::images::ImageRef::new(w, h, original.as_raw(), fir::PixelType::U8x3)
        .expect("an RgbImage's buffer matches its size");
    let mut target = fir::images::Image::new(target_w, target_h, fir::PixelType::U8x3);
    let options = fir::ResizeOptions::new().resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Bilinear));
    fir::Resizer::new()
        .resize(&source, &mut target, &options)
        .expect("same pixel type, sizes of at least 1");
    RgbImage::from_raw(target_w, target_h, target.into_vec()).expect("the target buffer holds target_w x target_h pixels")
}

// Whether `icc` is an RGB profile whose `desc` tag names it sRGB (ASCII or UTF-16 big-endian); such
// an image skips the conversion. See docs/architecture/modules/core-preprocessor.md.
fn is_srgb_profile(icc: &[u8]) -> bool {
    let Ok(profile) = Profile::open(icc) else {
        return false;
    };
    if profile.header().color_space != ColorSpace::Rgb {
        return false;
    }
    let Ok(desc) = profile.read_tag_raw(Signature::from_bytes(*b"desc")) else {
        return false;
    };
    let ascii = desc.windows(4).any(|w| w.eq_ignore_ascii_case(b"srgb"));
    let utf16 = desc
        .windows(8)
        .any(|w| w[0] == 0 && w[2] == 0 && w[4] == 0 && w[6] == 0 && [w[1], w[3], w[5], w[7]].eq_ignore_ascii_case(b"srgb"));
    ascii || utf16
}

// Colour-manage `rgb` from its embedded ICC profile into sRGB via tintbox. Any failure leaves `rgb`
// untouched, as with no profile. See docs/architecture/modules/core-preprocessor.md.
fn convert_to_srgb(rgb: RgbImage, icc: &[u8]) -> (RgbImage, bool) {
    let (w, h) = (rgb.width(), rgb.height());
    let Ok(source) = Profile::open(icc) else {
        return (rgb, false);
    };
    if source.header().color_space != ColorSpace::Rgb {
        return (rgb, false);
    }
    let Ok(target) = Profile::from_writable(&build_srgb_profile()) else {
        return (rgb, false);
    };
    let Ok(xform) = Transform::new_simple_with_formats(
        &source,
        &target,
        RenderingIntent::RelativeColorimetric,
        true, // black-point compensation
        TYPE_RGB_8,
        TYPE_RGB_8,
    ) else {
        return (rgb, false);
    };

    let n_pixels = w as usize * h as usize;
    let src = rgb.into_raw();
    let mut out = vec![0u8; src.len()];
    xform.do_transform(&src, &mut out, n_pixels);
    (RgbImage::from_raw(w, h, out).expect("transform preserves buffer size"), true)
}

// The name a profile gives itself (its `desc` tag: the v2 text type or the v4 multi-language type),
// for the debug log only. `None` when it has none or cannot be read.
fn profile_name(icc: &[u8]) -> Option<String> {
    let profile = Profile::open(icc).ok()?;
    let desc = profile.read_tag_raw(Signature::from_bytes(*b"desc")).ok()?;
    let be32 = |at: usize| desc.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let text = match desc.get(0..4)? {
        // v2: 4 type, 4 reserved, 4 length (with the closing NUL), then ASCII.
        b"desc" => String::from_utf8_lossy(desc.get(12..12 + be32(8)?)?).into_owned(),
        // v4: 4 type, 4 reserved, 4 record count, 4 record size, then records of
        // 2 language, 2 country, 4 byte length, 4 offset (from the tag start); the text is UTF-16BE.
        b"mluc" => {
            let (len, off) = (be32(20)?, be32(24)?);
            let units: Vec<u16> = desc.get(off..off + len)?.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
            String::from_utf16_lossy(&units)
        }
        _ => return None,
    };
    let text = text.trim_matches([' ', ' ']).to_owned();
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, Rgb};

    /// The optimiser feeds the model only: `working` keeps the image's true colours, so BGC/FGC
    /// sampled from it describe the original. The model sees the balanced crop around the product.
    #[test]
    fn working_stays_true_colour_and_only_model_input_is_optimised() {
        let mut img = RgbImage::from_pixel(100, 100, Rgb([200, 200, 200]));
        for y in 35..65 {
            for x in 35..65 {
                img.put_pixel(x, y, Rgb([60, 60, 60]));
            }
        }

        let prep = preprocess(Decoded { image: DynamicImage::ImageRgb8(img.clone()), icc_profile: None }, &Options::default(), &mut trace::Session::inert()).unwrap();

        assert_eq!(prep.working, img, "working must be the untouched (here: not even resized) image");
        // A 30x30 product: the margin is the 10 px floor on every side.
        assert_eq!(prep.crop, Rect { x: 25, y: 25, w: 50, h: 50 });
        assert_eq!(prep.model_input.dimensions(), (50, 50));
        assert_ne!(
            prep.model_input.get_pixel(0, 0),
            prep.working.get_pixel(25, 25),
            "model_input must be the colour-balanced copy"
        );
    }

    /// A profile that names itself sRGB is skipped; one with another name is not; bytes that are not a
    /// profile are not.
    #[test]
    fn a_profile_is_srgb_by_its_name() {
        let srgb = crate::core::exporter::icc::srgb_profile();
        assert!(is_srgb_profile(&srgb));

        let at = srgb.windows(4).position(|w| w == b"sRGB").expect("the profile names itself");
        let mut renamed = srgb.clone();
        renamed[at..at + 4].copy_from_slice(b"Adob");
        assert!(!is_srgb_profile(&renamed));

        assert!(!is_srgb_profile(b"not a profile"));
    }

    /// The log names a profile by its own description; one that has none gives no name.
    #[test]
    fn a_profile_names_itself_for_the_log() {
        let srgb = crate::core::exporter::icc::srgb_profile();
        let name = profile_name(&srgb).expect("the built-in profile has a description");
        assert!(name.to_ascii_lowercase().contains("srgb"), "{name}");
        assert_eq!(profile_name(b"not a profile"), None);
    }

    /// A frame with nothing but backdrop is refused, so the batch leaves the file where it is.
    #[test]
    fn a_blank_image_is_an_error() {
        let img = RgbImage::from_pixel(64, 64, Rgb([240, 240, 240]));
        assert!(preprocess(Decoded { image: DynamicImage::ImageRgb8(img), icc_profile: None }, &Options::default(), &mut trace::Session::inert()).is_err());
    }
}

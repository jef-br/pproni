//! Exporter: enforce the output size envelope, save to `PPRONI-OUTPUT`, then move the original out of
//! `PPRONI-INPUT` into `PPRONI-BACKUP` (only after a successful save; never deleted).
//! See docs/architecture/modules/core-exporter.md.
//!
//! Debug tags (off by default): a `PPRONI_DEBUG_TAGS` file next to the exe tags each output's name
//! and writes `<stem>_segmask.jpg` beside it. See docs/architecture/02-debug-tags.md.

pub mod colors;
pub mod icc;
pub mod resize;
pub mod save;

use super::config;
use super::trace;
use super::shot_classifier::shotcode::{eix_bits, NO_VERDICT_EIX};
use super::shot_classifier::{Mask, ShotClassification};
use colors::ShotColors;
use image::{GrayImage, RgbImage};
use std::path::Path;

/// Everything the debug tags need from the classifier, threaded through from `core::process_file`.
/// `None` at the call site means "no verdict".
pub struct ShotInputs<'a> {
    /// The true-colour working-resolution image the mask lines up with — BGC/FGC are sampled from it.
    pub working: &'a RgbImage,
    /// The working-resolution segmentation mask.
    pub mask: &'a Mask,
    /// The edge verdict.
    pub class: &'a ShotClassification,
    /// BGC/FGC from the one `colors::sample` call in `core::process_file`, shared by the trace log
    /// and the filename tag.
    pub colors: &'a ShotColors,
}

/// `mark`: the headcut mark's value (share kept below the cut), or `None` when there is no cut.
/// Only the image itself carries it, never the debug segmask.
pub fn export(
    img: &RgbImage,
    dest: &Path,
    source: &Path,
    backup: &Path,
    shot: Option<ShotInputs<'_>>,
    mark: Option<f32>,
    trace: &mut trace::Session,
)-> Result<(), String> {
    let sized = resize::to_envelope(img);
    trace.record(|r| r.output_size = Some(sized.dimensions()));

    if tags_enabled() {
        write_tagged(&sized, dest, shot, mark)?;
    } else {
        save::save_jpeg_marked(&sized, dest, config::JPEG_QUALITY, mark)?;
    }

    move_to_backup(source, backup)
}

/// Move the original to its `PPRONI-BACKUP` slot, creating the subfolder. Falls back to
/// copy-then-remove when `rename` fails (typically another volume).
fn move_to_backup(source: &Path, backup: &Path) -> Result<(), String> {
    if let Some(parent) = backup.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("backup folder: {e}"))?;
    }
    if std::fs::rename(source, backup).is_ok() {
        return Ok(());
    }
    std::fs::copy(source, backup).map_err(|e| format!("back up original: {e}"))?;
    std::fs::remove_file(source).map_err(|e| format!("remove original after backup: {e}"))
}

/// On when the `PPRONI_DEBUG_TAGS` marker sits next to the exe; the same marker drives [`trace`].
fn tags_enabled() -> bool {
    trace::debug_enabled()
}

/// The filename tag string, `--EIX=<trbl>[--BGC=<hex>][--FGC=<hex>]`, from the classifier's verdict
/// and the sampled colours. See docs/architecture/02-debug-tags.md.
pub fn shot_tags(shot: &ShotInputs<'_>) -> String {
    tags(&eix_bits(&shot.class.touches_edges), shot.colors)
}

/// Join an EIX string and the sampled colours into the tag string. A colour that was not found is
/// left out.
pub fn tags(eix: &str, colors: &ShotColors) -> String {
    let mut s = format!("--EIX={eix}");
    if let Some(c) = &colors.bgc {
        s.push_str("--BGC=");
        s.push_str(c);
    }
    if let Some(c) = &colors.fgc {
        s.push_str("--FGC=");
        s.push_str(c);
    }
    s
}

/// Save `<stem>--EIX=...[...].<ext>` and, when there is a verdict, `<stem>_segmask.jpg` beside it.
/// With no verdict there is no mask: the name carries `EIX=____` and no segmask is written.
fn write_tagged(
    img: &RgbImage,
    dest: &Path,
    shot: Option<ShotInputs<'_>>,
    mark: Option<f32>,
) -> Result<(), String> {
    let dir = dest.parent().unwrap_or_else(|| Path::new("."));
    let stem = dest.file_stem().and_then(|s| s.to_str()).unwrap_or("image");
    let ext = dest.extension().and_then(|s| s.to_str()).unwrap_or("jpg");

    let (tags, mask) = match &shot {
        Some(s) => (shot_tags(s), Some(s.mask)),
        None => (format!("--EIX={NO_VERDICT_EIX}"), None),
    };

    let image_path = dir.join(format!("{stem}{tags}.{ext}"));
    save::save_jpeg_marked(img, &image_path, config::JPEG_QUALITY, mark)?;

    if let Some(mask) = mask {
        save_segmask(mask, img.width(), img.height(), &dir.join(format!("{stem}_segmask.jpg")))?;
    }

    Ok(())
}

/// Write the working-resolution mask nearest-stretched to `out_w`×`out_h`, as grey RGB (0 =
/// background) through the outputs' sRGB JPEG path. It is squashed to the output's shape and has
/// not been through the route's crop or padding, so it does not line up with the output pixel for
/// pixel; trace stage 15 keeps the picture's own proportions. Nearest keeps the boundary truthful;
/// JPEG softens it a touch. See docs/architecture/02-debug-tags.md.
fn save_segmask(mask: &Mask, out_w: u32, out_h: u32, path: &Path) -> Result<(), String> {
    let mut gray = GrayImage::new(mask.width, mask.height);
    for (px, &v) in gray.pixels_mut().zip(mask.data.iter()) {
        px.0[0] = v;
    }
    let scaled =
        image::imageops::resize(&gray, out_w, out_h, image::imageops::FilterType::Nearest);

    let mut rgb = RgbImage::new(out_w, out_h);
    for (dst, src) in rgb.pixels_mut().zip(scaled.pixels()) {
        let v = src.0[0];
        dst.0 = [v, v, v];
    }
    save::save_jpeg_srgb(&rgb, path, config::JPEG_QUALITY)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_are_dash_joined_and_omit_missing_colours() {
        let none = colors::ShotColors { bgc: None, fgc: None };
        assert_eq!(tags("0110", &none), "--EIX=0110");

        let bgc = colors::ShotColors { bgc: Some("ffffff".into()), fgc: None };
        assert_eq!(tags("0110", &bgc), "--EIX=0110--BGC=ffffff");

        let both = colors::ShotColors { bgc: Some("ffffff".into()), fgc: Some("102030".into()) };
        assert_eq!(tags("0110", &both), "--EIX=0110--BGC=ffffff--FGC=102030");
    }

    /// The debug segmask is written as an sRGB JPEG at the *output* size (not the working
    /// resolution), with the mask nearest-upscaled so the subject/background boundary stays crisp.
    #[test]
    fn segmask_is_output_sized_srgb_jpeg_nearest() {
        // 2x2 mask: top row background (0), bottom row foreground (255).
        let mask = Mask { width: 2, height: 2, data: vec![0, 0, 255, 255] };
        let (out_w, out_h) = (8u32, 6u32);

        let path = std::env::temp_dir().join("pproni_test_segmask.jpg");
        let _ = std::fs::remove_file(&path);
        save_segmask(&mask, out_w, out_h, &path).expect("write segmask");

        // Decodes as a valid image at the output size — not the 2x2 working size.
        let img = image::open(&path).expect("decode segmask").to_rgb8();
        assert_eq!(img.dimensions(), (out_w, out_h), "segmask must match output size");

        // Grayscale expanded to RGB: channels equal (JPEG 4:4:4 keeps this exact here).
        for px in img.pixels() {
            assert_eq!(px.0[0], px.0[1]);
            assert_eq!(px.0[1], px.0[2]);
        }

        // Nearest-neighbour block replication: the top half stays dark, the bottom half bright.
        let top = img.get_pixel(out_w / 2, 0).0[0] as i32;
        let bot = img.get_pixel(out_w / 2, out_h - 1).0[0] as i32;
        assert!(top < 40, "top (background) should be near black, got {top}");
        assert!(bot > 215, "bottom (foreground) should be near white, got {bot}");

        let _ = std::fs::remove_file(&path);
    }
}

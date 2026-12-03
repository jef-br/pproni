//! JPEG output: quality 95, no chroma subsampling (4:4:4), embedded sRGB ICC profile in APP2.
//! A headcut export also carries the mark, a COM segment `ma:<v>` right after SOI; `read_mark`
//! reads it back. See docs/work-state/2026-12-03-headcut-epic-plan.md.

use super::icc;
use crate::core::config;
use image::RgbImage;
use jpeg_encoder::{ColorType, Density, Encoder, SamplingFactor};
use std::path::Path;

/// Text a mark segment starts with; the value follows.
const MARK_PREFIX: &str = "ma:";
/// JPEG markers the mark code needs: SOI, COM, SOS.
const SOI: u8 = 0xD8;
const COM: u8 = 0xFE;
const SOS: u8 = 0xDA;

pub fn save_jpeg_srgb(img: &RgbImage, path: &Path, quality: u8) -> Result<(), String> {
    save_jpeg_marked(img, path, quality, None)
}

/// [`save_jpeg_srgb`] plus the mark: with `Some(v)` the file carries `ma:<v>`, `v` being the share
/// of the picture after framing kept below the headcut (0..1). Only the real export passes `Some`.
pub fn save_jpeg_marked(img: &RgbImage, path: &Path, quality: u8, mark: Option<f32>) -> Result<(), String> {
    let mut buf: Vec<u8> = Vec::new();
    {
        let mut encoder = Encoder::new(&mut buf, quality);
        encoder.set_sampling_factor(SamplingFactor::F_1_1); // 4:4:4, no chroma subsampling
        encoder.set_density(Density::Inch { x: 72, y: 72 });
        encoder
            .add_app_segment(2, &icc_app2_payload())
            .map_err(|e| format!("icc: {e:?}"))?;
        encoder
            .encode(img.as_raw(), img.width() as u16, img.height() as u16, ColorType::Rgb)
            .map_err(|e| format!("encode: {e:?}"))?;
    }
    if let Some(v) = mark {
        // `jpeg-encoder` has no comment function: the segment goes in after the two SOI bytes.
        buf.splice(2..2, mark_segment(v));
    }
    std::fs::write(path, &buf).map_err(|e| format!("write: {e}"))
}

// APP2 ICC payload: "ICC_PROFILE\0" + sequence(1) + count(1) + profile bytes.
fn icc_app2_payload() -> Vec<u8> {
    let profile = icc::srgb_profile();
    let mut p = Vec::with_capacity(14 + profile.len());
    p.extend_from_slice(b"ICC_PROFILE\0");
    p.push(1); // sequence number
    p.push(1); // total segments
    p.extend_from_slice(&profile);
    p
}

/// The COM segment for `v`: FF FE, the length (big-endian, counts its own two bytes), `ma:<v>`.
fn mark_segment(v: f32) -> Vec<u8> {
    let text = format!("{MARK_PREFIX}{v:.*}", config::MARK_DECIMALS);
    let mut seg = vec![0xFF, COM];
    seg.extend_from_slice(&(text.len() as u16 + 2).to_be_bytes());
    seg.extend_from_slice(text.as_bytes());
    seg
}

/// The mark in a JPEG's bytes: the value of the first COM segment, read in order from SOI up to SOS,
/// whose text starts with `ma:`. `None` when there is no such segment, the file is not a JPEG, or
/// the value after `ma:` is not a number.
pub fn read_mark(bytes: &[u8]) -> Option<f32> {
    if bytes.get(..2)? != [0xFF, SOI] {
        return None;
    }
    let mut i = 2;
    while i + 4 <= bytes.len() {
        if bytes[i] != 0xFF {
            return None;
        }
        let marker = bytes[i + 1];
        match marker {
            0xFF => i += 1, // fill byte
            SOS => return None,
            0x01 | 0xD0..=0xD9 => i += 2, // standalone markers carry no length
            _ => {
                let len = u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]) as usize;
                if len < 2 {
                    return None;
                }
                if marker == COM {
                    let text = bytes.get(i + 4..i + 2 + len)?;
                    if let Some(v) = text.strip_prefix(MARK_PREFIX.as_bytes()) {
                        return std::str::from_utf8(v).ok()?.parse().ok();
                    }
                }
                i += 2 + len;
            }
        }
    }
    None
}

/// [`read_mark`] on the file at `path`; `None` too when the file cannot be read.
pub fn read_mark_file(path: &Path) -> Option<f32> {
    read_mark(&std::fs::read(path).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    fn picture() -> RgbImage {
        RgbImage::from_fn(24, 16, |x, y| Rgb([(x * 10) as u8, (y * 15) as u8, ((x + y) * 5) as u8]))
    }

    fn save(name: &str, mark: Option<f32>) -> (std::path::PathBuf, Vec<u8>) {
        let path = std::env::temp_dir().join(format!("pproni_test_mark_{name}.jpg"));
        save_jpeg_marked(&picture(), &path, 95, mark).expect("save");
        let bytes = std::fs::read(&path).expect("read back");
        (path, bytes)
    }

    #[test]
    fn a_written_mark_is_read_back() {
        let (path, bytes) = save("round_trip", Some(0.8));
        assert_eq!(read_mark(&bytes), Some(0.8));
        assert_eq!(read_mark_file(&path), Some(0.8));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn the_segment_sits_right_after_soi_and_counts_its_own_length() {
        let (path, bytes) = save("position", Some(0.8));
        let text = b"ma:0.8000";
        assert_eq!(&bytes[..4], [0xFF, 0xD8, 0xFF, 0xFE]);
        assert_eq!(u16::from_be_bytes([bytes[4], bytes[5]]) as usize, text.len() + 2);
        assert_eq!(&bytes[6..6 + text.len()], text);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn the_marked_jpeg_decodes_to_the_same_pixels_as_the_unmarked_one() {
        let (plain_path, _) = save("pixels_plain", None);
        let (marked_path, _) = save("pixels_marked", Some(0.8));
        let plain = image::open(&plain_path).expect("decode plain").to_rgb8();
        let marked = image::open(&marked_path).expect("decode marked").to_rgb8();
        assert_eq!(plain.as_raw(), marked.as_raw());
        let _ = std::fs::remove_file(&plain_path);
        let _ = std::fs::remove_file(&marked_path);
    }

    #[test]
    fn no_mark_means_no_segment_and_no_value() {
        let (path, bytes) = save("none", None);
        assert!(!bytes.windows(3).any(|w| w == MARK_PREFIX.as_bytes()));
        assert_ne!(bytes[2..4], [0xFF, COM]);
        assert_eq!(read_mark(&bytes), None);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_comment_that_is_not_a_mark_is_skipped() {
        let (path, bytes) = save("other_comment", Some(0.25));
        let mut other = vec![0xFF, COM, 0x00, 0x08];
        other.extend_from_slice(b"hello!");
        let mut with_other = bytes[..2].to_vec();
        with_other.extend(other);
        with_other.extend_from_slice(&bytes[2..]);
        assert_eq!(read_mark(&with_other), Some(0.25));
        assert_eq!(read_mark(b"not a jpeg"), None);
        let _ = std::fs::remove_file(&path);
    }
}

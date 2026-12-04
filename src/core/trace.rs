//! Debug trace: save every intermediate image of a run, so a bad result can be followed back to the
//! stage that caused it. Inert unless the `PPRONI_DEBUG_TAGS` marker sits next to the exe (one
//! cached check per process). See docs/architecture/02-debug-tags.md.
//!
//! Every stage image and every row of `log.txt` is written for every image, whether or not the
//! stage was reached: a stage never reached gets a grey placeholder picture and `_` in its slots.
//! To add a stage: take the next free number in [`stage`], add its row to [`Record`] and
//! [`render`], and call [`Session::image`] where the picture exists, with a closure that builds it; it
//! runs only while tracing. The files written: see docs/architecture/modules/core-trace.md.

use super::config;
use super::preprocessor::optimizer::EdgeKind;
use super::shot_classifier::geometry::Rect;
use super::shot_classifier::{Edge, Mask};
use image::{Rgb, RgbImage};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Stage numbers. A group takes a block of ten so a stage can be added without renumbering.
/// What each picture shows, colour by colour: see docs/architecture/modules/core-trace.md.
pub mod stage {
    pub const ORIGINAL: u8 = 1;
    pub const LETTERBOX: u8 = 2;
    pub const TRIM: u8 = 3;
    pub const PRIMARY: u8 = 10;
    pub const R1_PLAN: u8 = 90;
}

/// The stages every image gets a picture for. The model's three are offsets from [`stage::PRIMARY`].
const ALL_STAGES: [u8; 7] = [
    stage::ORIGINAL,
    stage::LETTERBOX,
    stage::TRIM,
    stage::PRIMARY + 1,
    stage::PRIMARY + 2,
    stage::PRIMARY + 5,
    stage::R1_PLAN,
];

/// The share of the frame a mask covers, as a percentage.
pub fn coverage_pct(mask: &Mask) -> f64 {
    let fg = mask.data.iter().filter(|&&v| v > 0).count();
    100.0 * fg as f64 / (mask.data.len().max(1)) as f64
}

/// Everything `log.txt` says about one image, one field per slot. A field nobody set prints as `_`.
/// Edge arrays are in `[T, R, B, L]` order. Written through [`Session::record`]; shown by [`render`].
#[derive(Default, Clone)]
pub struct Record {
    pub filename: Option<String>,
    /// Full resolution as loaded, working copy size, and the exported size.
    pub full_res: Option<(u32, u32)>,
    pub working_res: Option<(u32, u32)>,
    pub output_size: Option<(u32, u32)>,
    /// What happened to the colour profile: `sRGB`, `<name> → sRGB`, or `none, taken as sRGB`.
    pub profile: Option<String>,
    pub bgc: Option<String>,
    pub fgc: Option<String>,

    // 02 letterbox check (proxy in full-res pixels)
    pub kinds: Option<[EdgeKind; 4]>,
    pub bars: Option<Rect>,
    pub keep: Option<Rect>,
    pub proxy: Option<Rect>,
    /// The proxy's share of the measured area, in percent.
    pub proxy_share: Option<f64>,
    pub texture: Option<f32>,
    /// Did trim 2 move trim 1's box?
    pub second_layer: Option<bool>,
    // trims (working pixels)
    pub crop: Option<Rect>,
    /// `(lo, gamma, hi)`; `None` when there was no range to spread.
    pub levels: Option<(u8, f64, u8)>,

    // 15 the mask and the edge check
    pub mask_coverage: Option<f64>,
    /// The mask box's width divided by its height.
    pub mask_aspect: Option<f64>,
    pub eix: Option<String>,
    pub mask_too_small: Option<bool>,
    pub headcut_on: bool,
    /// What the no-face heuristic answered, only when it ran: `line at row N` (the bars-room rule may still refuse it) or `no cut: <check>`.
    pub heuristic: Option<String>,
    /// The model run's error text, only when it really failed.
    pub model_error: Option<String>,
    /// The run ended in an `Err`: the batch leaves this image in INPUT.
    pub left_in_input: bool,

    // 90 the route
    pub route: Option<String>,
    pub bbox: Option<Rect>,
    pub canvas: Option<(i64, i64, u32)>,
    pub note: Vec<String>,

    // bookkeeping, filled by `image`
    sizes: Vec<(u8, (u32, u32))>,
    save_failed: Vec<u8>,
}

/// One image's trace handle: it travels with the image, as a `&mut Session` parameter to every
/// call that records a row or saves a stage picture. Dropping it writes that image's `log.txt`.
/// `Send`, not `Sync`. Inert (`state` is `None`) unless [`debug_enabled`]: nothing runs, nothing is written.
pub struct Session {
    state: Option<State>,
}

struct State {
    dir: PathBuf,
    stem: String,
    /// The output file's extension, for the KO export placeholder.
    ext: String,
    rec: Record,
}

/// `true` when a `PPRONI_DEBUG_TAGS` file sits next to the running executable. One lookup per
/// process, cached. The exporter's filename tags and the trace both read this.
pub fn debug_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("PPRONI_DEBUG_TAGS")))
            .is_some_and(|p| p.is_file())
    })
}

/// Start tracing one image (inert unless [`debug_enabled`]). Stage images and `log.txt` go into
/// `output.parent()` under `output`'s file stem, as the exporter's `<stem>_segmask.jpg` does.
pub fn begin(output: &Path) -> Session {
    if !debug_enabled() {
        return Session::inert();
    }
    let dir = output.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
    let _ = std::fs::create_dir_all(&dir);
    let stem = output.file_stem().and_then(|s| s.to_str()).unwrap_or("image").to_owned();
    let ext = output.extension().and_then(|s| s.to_str()).unwrap_or("jpg").to_owned();
    Session { state: Some(State { dir, stem, ext, rec: Record::default() }) }
}

impl Session {
    /// A handle that traces nothing, whatever the marker says: for callers with no image to trace.
    pub fn inert() -> Session {
        Session { state: None }
    }

    /// Is this handle tracing? For callers that would otherwise build something expensive just to
    /// hand it to [`Session::image`] or [`Session::record`] — normally the closures make this unnecessary.
    #[allow(dead_code)]
    pub fn active(&self) -> bool {
        self.state.is_some()
    }

    /// Save one stage as `<stem>  -  <index>.jpg`. `make` runs only while tracing.
    pub fn image(&mut self, index: u8, make: impl FnOnce() -> RgbImage) {
        let Some(state) = self.state.as_mut() else { return };
        let img = make();
        let path = state.dir.join(format!("{}  -  {index:02}.jpg", state.stem));
        let saved = super::exporter::save::save_jpeg_srgb(&img, &path, 90);
        state.rec.sizes.retain(|(i, _)| *i != index);
        state.rec.save_failed.retain(|i| *i != index);
        if saved.is_err() {
            state.rec.save_failed.push(index);
        } else {
            state.rec.sizes.push((index, (img.width(), img.height())));
        }
    }

    /// Set fields of this image's [`Record`]. `set` runs only while tracing, so it may compute freely.
    pub fn record(&mut self, set: impl FnOnce(&mut Record)) {
        if let Some(state) = self.state.as_mut() {
            set(&mut state.rec);
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let Some(state) = self.state.take() else { return };
        // A stage never reached still gets its picture: grey, and no size in the log.
        for index in ALL_STAGES {
            let path = state.dir.join(format!("{}  -  {index:02}.jpg", state.stem));
            if !state.rec.sizes.iter().any(|(i, _)| *i == index) && !state.rec.save_failed.contains(&index) {
                let grey = placeholder(state.rec.left_in_input);
                let _ = super::exporter::save::save_jpeg_srgb(&grey, &path, 90);
            }
        }
        // Every image leaves the same files. No verdict means no segmask: put a grey one
        // there. An image left in INPUT has no export either: put a KO picture where it
        // would be, named as a no-verdict export.
        let segmask = state.dir.join(format!("{}_segmask.jpg", state.stem));
        if !segmask.exists() {
            let _ = super::exporter::save::save_jpeg_srgb(&placeholder(state.rec.left_in_input), &segmask, 90);
        }
        if state.rec.left_in_input {
            let export = state.dir.join(format!(
                "{}--EIX={}.{}",
                state.stem,
                super::shot_classifier::shotcode::NO_VERDICT_EIX,
                state.ext
            ));
            let _ = placeholder(true).save(&export);
        }
        let path = state.dir.join(format!("{}  -  log.txt", state.stem));
        let _ = std::fs::write(path, render(&state.rec));
    }
}

/// The picture for a stage that was never reached: flat grey, with "IMG = KO" in black across the
/// middle when the image is one the batch leaves in INPUT.
fn placeholder(ko: bool) -> RgbImage {
    const SIDE: u32 = 256;
    const SCALE: u32 = 5;
    let mut img = RgbImage::from_pixel(SIDE, SIDE, Rgb([128, 128, 128]));
    if !ko {
        return img;
    }
    // 5x7 letters, one string per row; a space is a blank cell.
    let glyph = |c: char| -> [&'static str; 7] {
        match c {
            'I' => ["#####", "..#..", "..#..", "..#..", "..#..", "..#..", "#####"],
            'M' => ["#...#", "##.##", "#.#.#", "#.#.#", "#...#", "#...#", "#...#"],
            'G' => [".###.", "#...#", "#....", "#.###", "#...#", "#...#", ".###."],
            '=' => [".....", ".....", "#####", ".....", "#####", ".....", "....."],
            'K' => ["#...#", "#..#.", "#.#..", "##...", "#.#..", "#..#.", "#...#"],
            'O' => [".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."],
            _ => ["....."; 7],
        }
    };
    let text = "IMG = KO";
    let cell = 6 * SCALE;
    let (width, height) = (text.chars().count() as u32 * cell - SCALE, 7 * SCALE);
    let (x0, y0) = ((SIDE - width) / 2, (SIDE - height) / 2);
    for (i, c) in text.chars().enumerate() {
        for (row, bits) in glyph(c).iter().enumerate() {
            for (col, bit) in bits.chars().enumerate() {
                if bit != '#' {
                    continue;
                }
                for dy in 0..SCALE {
                    for dx in 0..SCALE {
                        let x = x0 + i as u32 * cell + col as u32 * SCALE + dx;
                        let y = y0 + row as u32 * SCALE + dy;
                        img.put_pixel(x, y, Rgb([0, 0, 0]));
                    }
                }
            }
        }
    }
    img
}

// ---- the log text -----------------------------------------------------------------------------

/// A number right-aligned in `w` columns, or `w` underscores when there is none.
fn num(v: Option<i64>, w: usize) -> String {
    v.map_or_else(|| "_".repeat(w), |v| format!("{v:>w$}"))
}

fn dims(d: Option<(u32, u32)>, sep: &str) -> String {
    match d {
        Some((w, h)) => format!("{w}{sep}{h}"),
        None => format!("_{sep}_"),
    }
}

/// `x: xxxx  y: yyyy`
fn rect_top(r: Option<Rect>) -> String {
    format!("x: {}  y: {}", num(r.map(|r| r.x as i64), 4), num(r.map(|r| r.y as i64), 4))
}

/// `w: wwww  h: hhhh`
fn rect_bottom(r: Option<Rect>) -> String {
    format!("w: {}  h: {}", num(r.map(|r| r.w as i64), 4), num(r.map(|r| r.h as i64), 4))
}

fn rect_inline(r: Option<Rect>) -> String {
    r.map_or_else(|| "None".to_owned(), |r| format!("x:{} y:{} w:{} h:{}", r.x, r.y, r.w, r.h))
}

fn flag(v: Option<bool>) -> String {
    v.map_or("_", |b| if b { "1" } else { "0" }).to_owned()
}

/// The legend the stage pictures share. Fixed text.
const EXPLAINER: &str = "\
Explainer:
- 02 Letterbox check      cyan = product proxy
                          green = BG (flat, same colour as the border BG)
                          orange = flat other (flat, but another colour)
                          magenta = varied (real content reaches this edge)
                          dimmed = trimmed bars

- 03 Trim working copy    cyan = trim 1 (full-res ML approx of product bbox)
                          yellow = trim 2 (only when it moved, indicates a frame)
                          green = trim 1's crop

- 90 Route decision       cyan = bbox
                          yellow = final canvas
                          grey = invented area
                          red = edge touches
                          orange = edge gated but cleared
";

/// The whole `log.txt`: one fixed layout, so every image's log reads the same.
/// Slot rules: `xxxx` numbers are 4 wide and padded on the left; see docs/architecture/modules/core-trace.md.
pub fn render(r: &Record) -> String {
    let mut o = String::new();
    let head = |label: &str, v: String| format!("{label:<23}{v}\n");
    let size_of = |index: u8| r.sizes.iter().find(|(i, _)| *i == index).map(|(_, d)| *d);
    let failed = |index: u8| if r.save_failed.contains(&index) { "  [SAVE FAILED]" } else { "" };
    let none = || "____".to_owned();

    o += &head("Filename:", r.filename.clone().unwrap_or_else(none));
    o += &head("Full-res:", dims(r.full_res, " x "));
    o += &head("Working res:", dims(r.working_res, " x "));
    o += &head("Output size:", dims(r.output_size, " x "));
    o += &head("Color profile:", r.profile.clone().unwrap_or_else(none));
    o += &format!(
        "{:<23}FGC: #{}\n\n",
        format!("BGC: #{}", r.bgc.as_deref().unwrap_or("______")),
        r.fgc.as_deref().unwrap_or("______")
    );

    // 01, 02
    o += &format!("{:<23}Homogenize input (exif, flatten, alpha to white){}\n", "01 [Preprocessing]", failed(stage::ORIGINAL));
    o += &format!("{:<23}Check the edges for padding bars{}\n", "02 [Letterbox]", failed(stage::LETTERBOX));
    let kinds = r.kinds.map_or_else(
        || "[_, _, _, _]".to_owned(),
        |k| {
            let name = |k: &EdgeKind| if *k == EdgeKind::Backdrop { "BG".to_owned() } else { format!("{k:?}") };
            format!("[{}]", k.iter().map(name).collect::<Vec<_>>().join(", "))
        },
    );
    o += &head("    Edges[T,R,B,L]", kinds);
    o += &head("    bars", format!("{}, keep {};", rect_inline(r.bars), rect_inline(r.keep)));
    o += match (r.bars, r.keep) {
        (None, _) => "    → No bars measured\n",
        (Some(_), Some(_)) => "    → Bars found, interior textured: bars cut\n",
        (Some(_), None) => "    → Bars found, interior not textured: not cut\n",
    };
    o += &format!(
        "    → {}% of {} covered by the product proxy\n",
        r.proxy_share.map_or_else(none, |s| format!("{s:.1}")),
        if r.bars.is_some() { "the kept area" } else { "OG" }
    );
    o += match r.second_layer {
        Some(true) => "    → Second layer inside trim 1's box, flagged for the frame check\n",
        Some(false) => "    → No second layer inside trim 1's box\n",
        None => "    → ____\n",
    };
    o += &format!("    Bbox   {}\n", rect_top(r.proxy));
    o += &format!("           {}\n", rect_bottom(r.proxy));
    o += &format!("    Crop   {}\n", rect_top(r.crop));
    o += &format!("           {}\n", rect_bottom(r.crop));
    o += &match r.levels {
        Some((lo, g, hi)) => format!("    Levels: {lo} - {g:.3} - {hi}\n"),
        None => "    Levels: none\n".to_owned(),
    };
    o += &format!(
        "    Texture outside proxy: {} (flat =< {})\n\n",
        r.texture.map_or_else(none, |t| format!("{t:.2}")),
        config::T_TEXTURE_HIGHPASS
    );

    // 03
    let conclusion = match (r.texture, r.second_layer) {
        (Some(t), Some(second)) => format!(
            "{} BG, {}, {}",
            if t > config::T_TEXTURE_HIGHPASS { "Non-flat" } else { "Flat" },
            if r.keep.is_some() { "bars cut" } else { "no bars" },
            if second { "second layer" } else { "single layer" }
        ),
        _ => none(),
    };
    o += &format!("{:<32}{conclusion}{}\n", "03 [BGTRIM] Analysis", failed(stage::TRIM));

    // 11, 12, 15
    let model = |index: u8, label: &str| {
        let d = size_of(index);
        let size = d.map_or_else(|| "_x_".to_owned(), |(w, h)| format!("{w}x{h}"));
        format!("{:<32}({size}){}\n", format!("{index} [ONNX]   {label}"), failed(index))
    };
    o += &model(stage::PRIMARY + 1, "Input: Trimmed OG");
    o += &model(stage::PRIMARY + 2, "Output Raw logits");
    if let Some(e) = &r.model_error {
        o += &format!("    → Model error: {}
", e.split_whitespace().collect::<Vec<_>>().join(" "));
    }
    o += &model(stage::PRIMARY + 5, "Resampled mask");
    let row = |label: &str, v: String| format!("{:<27}{v}\n", label);
    o += &row("    EIX", r.eix.clone().unwrap_or_else(none));
    o += &row("    Segmask coverage", r.mask_coverage.map_or_else(none, |c| format!("{c:.1}%")));
    o += &row("    Segmask aspect ratio", r.mask_aspect.map_or_else(none, |a| format!("{a:.2}")));
    o += &row("    Mask_too_small", flag(r.mask_too_small));
    o += "\n";
    o += &row("    Headcut", if r.headcut_on { "on" } else { "off" }.to_owned());
    if let Some(h) = &r.heuristic {
        o += &row("    Heuristic", h.clone());
    }
    o += "\n";

    // 90
    o += &format!("90 {}{}\n", r.route.clone().unwrap_or_else(|| "[____]".to_owned()), failed(stage::R1_PLAN));
    let sub = |x: Option<i64>, y: Option<i64>, w: Option<i64>, h: Option<i64>| {
        format!("x: {}  y: {} w: {}  h: {}", num(x, 4), num(y, 4), num(w, 4), num(h, 4))
    };
    let b = r.bbox;
    o += &format!(
        "    bbox        {}\n",
        sub(b.map(|b| b.x as i64), b.map(|b| b.y as i64), b.map(|b| b.w as i64), b.map(|b| b.h as i64))
    );
    let c = r.canvas;
    o += &format!(
        "    → canvas    {}\n",
        sub(c.map(|c| c.0), c.map(|c| c.1), c.map(|c| c.2 as i64), c.map(|c| c.2 as i64))
    );
    let note = if r.note.is_empty() { "none".to_owned() } else { r.note.join(" | ") };
    o += &format!("    note        {note}\n\n");

    o += EXPLAINER;
    o
}

// ---- picture builders -------------------------------------------------------------------------
// Turn the pipeline's own data into something viewable; only called inside the closures above.

/// A mask as a black-and-white picture.
pub fn mask_image(mask: &Mask) -> RgbImage {
    let mut img = RgbImage::new(mask.width.max(1), mask.height.max(1));
    for (px, &v) in img.pixels_mut().zip(&mask.data) {
        *px = Rgb([v, v, v]);
    }
    img
}

/// Greyscale from raw values, stretched so the smallest becomes black and the largest white.
/// (Logits have no fixed range, so a fixed scale would leave most images unreadable.)
pub fn stretched_gray(values: &[f32], w: u32, h: u32) -> RgbImage {
    let (lo, hi) = values.iter().fold((f32::MAX, f32::MIN), |(l, h), &v| (l.min(v), h.max(v)));
    let span = (hi - lo).max(f32::EPSILON);
    let mut img = RgbImage::new(w, h);
    for (px, &v) in img.pixels_mut().zip(values) {
        let g = (((v - lo) / span) * 255.0).round() as u8;
        *px = Rgb([g, g, g]);
    }
    img
}

/// Greyscale from values already in 0..=1.
pub fn unit_gray(values: &[f32], w: u32, h: u32) -> RgbImage {
    let mut img = RgbImage::new(w, h);
    for (px, &v) in img.pixels_mut().zip(values) {
        let g = (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        *px = Rgb([g, g, g]);
    }
    img
}

/// A three-channel planar (CHW) tensor as a colour picture, stretched over its whole range.
pub fn stretched_chw(chw: &[f32], w: u32, h: u32) -> RgbImage {
    let plane = (w * h) as usize;
    let (lo, hi) = chw.iter().fold((f32::MAX, f32::MIN), |(l, h), &v| (l.min(v), h.max(v)));
    let span = (hi - lo).max(f32::EPSILON);
    let to_u8 = |v: f32| (((v - lo) / span) * 255.0).round() as u8;
    let mut img = RgbImage::new(w, h);
    for (i, px) in img.pixels_mut().enumerate() {
        *px = Rgb([to_u8(chw[i]), to_u8(chw[plane + i]), to_u8(chw[2 * plane + i])]);
    }
    img
}

/// `base` with everything outside the mask dimmed and tinted blue, so the silhouette can be judged
/// against the picture. The subject keeps its own colours — tinting it instead hid red products.
pub fn tint(base: &RgbImage, mask: &Mask) -> RgbImage {
    let mut out = base.clone();
    for y in 0..out.height() {
        for x in 0..out.width() {
            if !mask.get(x * mask.width / out.width().max(1), y * mask.height / out.height().max(1)) {
                let Rgb([r, g, b]) = *out.get_pixel(x, y);
                out.put_pixel(x, y, Rgb([r / 3, g / 3, b / 3 + 110]));
            }
        }
    }
    out
}

/// A hollow rectangle, clipped to the picture. `(x, y)` may be negative.
pub fn outline(img: &mut RgbImage, x: i64, y: i64, w: u32, h: u32, colour: [u8; 3], thick: u32) {
    let (iw, ih) = (img.width() as i64, img.height() as i64);
    let mut paint = |px: i64, py: i64| {
        if px >= 0 && py >= 0 && px < iw && py < ih {
            img.put_pixel(px as u32, py as u32, Rgb(colour));
        }
    };
    let (w, h, t) = (w as i64, h as i64, thick as i64);
    for d in 0..t {
        for i in 0..w {
            paint(x + i, y + d);
            paint(x + i, y + h - 1 - d);
        }
        for j in 0..h {
            paint(x + d, y + j);
            paint(x + w - 1 - d, y + j);
        }
    }
}

/// The letterbox check on the original: a bar along each edge, `kinds` in `[T, R, B, L]` order.
/// `bars` (the part the check would keep) dims the rest; `proxy` is tinted cyan and outlined.
/// Colours: see docs/architecture/modules/core-trace.md.
pub fn letterbox_view(original: &RgbImage, kinds: [EdgeKind; 4], bars: Option<Rect>, proxy: Option<Rect>) -> RgbImage {
    let mut img = original.clone();
    let (w, h) = (img.width(), img.height());
    if let Some(k) = bars {
        for y in 0..h {
            for x in 0..w {
                if x < k.x || x >= k.x + k.w || y < k.y || y >= k.y + k.h {
                    let Rgb([r, g, b]) = *img.get_pixel(x, y);
                    img.put_pixel(x, y, Rgb([r / 4, g / 4, b / 4]));
                }
            }
        }
    }
    let thick = ((w.max(h) / 400).max(2)) as u32;
    if let Some(p) = proxy {
        for y in p.y..(p.y + p.h).min(h) {
            for x in p.x..(p.x + p.w).min(w) {
                let Rgb([r, g, b]) = *img.get_pixel(x, y);
                img.put_pixel(x, y, Rgb([r / 2, g / 2 + 127, b / 2 + 127]));
            }
        }
        outline(&mut img, p.x as i64, p.y as i64, p.w, p.h, [0, 255, 255], thick);
    }
    let bar = (w.max(h) / 100).max(4);
    for (i, kind) in kinds.iter().enumerate() {
        let colour = match kind {
            EdgeKind::Backdrop => [0, 200, 0],
            EdgeKind::FlatOther => [255, 165, 0],
            EdgeKind::Varied => [255, 0, 255],
        };
        // Top, Right, Bottom, Left.
        let (x, y, bw, bh) = match i {
            0 => (0, 0, w, bar),
            1 => (w.saturating_sub(bar), 0, bar, h),
            2 => (0, h.saturating_sub(bar), w, bar),
            _ => (0, 0, bar, h),
        };
        for py in y..(y + bh).min(h) {
            for px in x..(x + bw).min(w) {
                img.put_pixel(px, py, Rgb(colour));
            }
        }
    }
    img
}

/// The pass-1 gate: the mask tinted, and each edge's band outlined — red if the gate found
/// foreground in it (so pass 2 runs), green if not.
pub fn gate_view(working: &RgbImage, mask: &Mask, margin_px: u32, near: &[Edge]) -> RgbImage {
    let mut img = tint(working, mask);
    let (w, h) = (img.width(), img.height());
    let m = margin_px.min(w).min(h);
    for edge in Edge::ALL {
        let colour = if near.contains(&edge) { [255, 0, 0] } else { [0, 200, 0] };
        let (x, y, bw, bh) = match edge {
            Edge::Top => (0, 0, w, m),
            Edge::Bottom => (0, h - m, w, m),
            Edge::Left => (0, 0, m, h),
            Edge::Right => (w - m, 0, m, h),
        };
        outline(&mut img, x as i64, y as i64, bw, bh, colour, 2);
    }
    img
}

/// The edge verdict: a thick bar along each edge — red where the subject touches it, orange where
/// the gate flagged it but refinement said no, nothing where the gate never looked.
pub fn verdict_view(working: &RgbImage, mask: &Mask, near: &[Edge], touching: &[Edge]) -> RgbImage {
    let mut img = tint(working, mask);
    let (w, h) = (img.width(), img.height());
    let bar = (w.max(h) / 100).max(4);
    for edge in near {
        let colour = if touching.contains(edge) { [255, 0, 0] } else { [255, 165, 0] };
        let (x, y, bw, bh) = match edge {
            Edge::Top => (0, 0, w, bar),
            Edge::Bottom => (0, h.saturating_sub(bar), w, bar),
            Edge::Left => (0, 0, bar, h),
            Edge::Right => (w.saturating_sub(bar), 0, bar, h),
        };
        for py in y..(y + bh).min(h) {
            for px in x..(x + bw).min(w) {
                img.put_pixel(px, py, Rgb(colour));
            }
        }
    }
    img
}

/// Stage 90 on the original: subject box and R1's planned square on a grey canvas padded wherever
/// the square reaches past the picture, gated-edge bars under the outlines. Either box may be
/// missing. Colours: see docs/architecture/modules/core-trace.md.
pub fn plan_view(
    original: &RgbImage,
    subject: Option<Rect>,
    plan: Option<(i64, i64, u32)>,
    gated: &[Edge],
    touching: &[Edge],
) -> RgbImage {
    let (w, h) = (original.width() as i64, original.height() as i64);
    let (pad_l, pad_t, pad_r, pad_b) = match plan {
        Some((sq_x, sq_y, side)) => (
            (-sq_x).max(0),
            (-sq_y).max(0),
            (sq_x + side as i64 - w).max(0),
            (sq_y + side as i64 - h).max(0),
        ),
        None => (0, 0, 0, 0),
    };

    let mut canvas = RgbImage::from_pixel(
        (w + pad_l + pad_r) as u32,
        (h + pad_t + pad_b) as u32,
        Rgb([128, 128, 128]),
    );
    image::imageops::replace(&mut canvas, original, pad_l, pad_t);

    let thick = ((w.max(h) / 400).max(2)) as u32;
    // Semi-transparent edge bars drawn first so the subject/square outlines sit above them.
    overlay_edge_bars(&mut canvas, original.width(), original.height(), pad_l as u32, pad_t as u32, gated, touching);
    if let Some(s) = subject {
        outline(&mut canvas, pad_l + s.x as i64, pad_t + s.y as i64, s.w, s.h, [0, 255, 255], thick);
    }
    if let Some((sq_x, sq_y, side)) = plan {
        outline(&mut canvas, pad_l + sq_x, pad_t + sq_y, side, side, [255, 255, 0], thick);
    }
    canvas
}

/// Blends a bar colour at 50% alpha along each gated edge of the original-image region on
/// `canvas` (the area at `(pad_x, pad_y) .. +(w, h)`): red = touches, orange = gated but cleared.
fn overlay_edge_bars(
    canvas: &mut RgbImage,
    w: u32,
    h: u32,
    pad_x: u32,
    pad_y: u32,
    gated: &[Edge],
    touching: &[Edge],
) {
    let bar = (w.max(h) / 100).max(4);
    for edge in gated {
        let colour = if touching.contains(edge) { [255u8, 0, 0] } else { [255, 165, 0] };
        let (x0, y0, bw, bh) = match edge {
            Edge::Top => (0u32, 0u32, w, bar),
            Edge::Bottom => (0, h.saturating_sub(bar), w, bar),
            Edge::Left => (0, 0, bar, h),
            Edge::Right => (w.saturating_sub(bar), 0, bar, h),
        };
        for py in y0..(y0 + bh).min(h) {
            for px in x0..(x0 + bw).min(w) {
                let dst = canvas.get_pixel_mut(pad_x + px, pad_y + py);
                dst[0] = ((dst[0] as u16 + colour[0] as u16) / 2) as u8;
                dst[1] = ((dst[1] as u16 + colour[1] as u16) / 2) as u8;
                dst[2] = ((dst[2] as u16 + colour[2] as u16) / 2) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: u32, y: u32, w: u32, h: u32) -> Rect {
        Rect { x, y, w, h }
    }

    /// Image 11 of the core set, as the layout was designed on it. Filename and output size are made up.
    fn sample() -> Record {
        let mut rec = Record::default();
        rec.filename = Some("11.jpg".into());
        rec.full_res = Some((1385, 2000));
        rec.working_res = Some((709, 1024));
        rec.output_size = Some((1457, 1457));
        rec.profile = Some("sRGB".into());
        rec.bgc = Some("fefefe".into());
        rec.fgc = Some("d71d22".into());
        rec.kinds = Some([EdgeKind::Backdrop; 4]);
        rec.proxy = Some(r(16, 318, 1369, 1374));
        rec.proxy_share = Some(67.9);
        rec.texture = Some(0.0);
        rec.second_layer = Some(false);
        rec.crop = Some(r(0, 160, 709, 709));
        rec.levels = Some((23, 1.099, 255));
        rec.mask_coverage = Some(42.3);
        rec.mask_aspect = Some(0.6);
        rec.eix = Some("0000".into());
        rec.mask_too_small = Some(false);
        rec.route = Some("[R1 - CenterAndStretch]".into());
        rec.bbox = Some(r(21, 320, 1343, 1344));
        rec.canvas = Some((-36, 263, 1457));
        rec.sizes = vec![(11, (512, 512)), (12, (512, 512)), (15, (709, 709))];
        rec
    }

    #[test]
    fn the_log_follows_the_designed_layout() {
        let expected = include_str!("../../tests/fixtures/log_layout_sample.txt");
        assert_eq!(render(&sample()), expected);
    }

    #[test]
    fn a_run_that_got_nowhere_still_prints_every_row() {
        let log = render(&Record::default());
        for needle in [
            "Filename:              ____",
            "BGC: #______           FGC: #______",
            "    Bbox   x: ____  y: ____",
            "    Segmask aspect ratio   ____",
            "03 [BGTRIM] Analysis            ____",
            "11 [ONNX]   Input: Trimmed OG   (_x_)",
            "    EIX                    ____",
            "    Headcut                off",
            "90 [____]",
            "    → canvas    x: ____  y: ____ w: ____  h: ____",
            "    note        none",
        ] {
            assert!(log.contains(needle), "missing: {needle}\n{log}");
        }
        assert!(log.ends_with("orange = edge gated but cleared\n"));
    }

    #[test]
    fn a_model_error_gets_its_row_and_bars_get_their_rows() {
        let mut rec = sample();
        rec.model_error = Some("session run failed:
 out of memory".into());
        rec.bars = Some(r(0, 187, 1024, 649));
        rec.keep = Some(r(0, 187, 1024, 649));
        let log = render(&rec);
        assert!(log.contains("12 [ONNX]   Output Raw logits   (512x512)
    → Model error: session run failed: out of memory
15 [ONNX]"), "{log}");
        assert!(log.contains("    bars               x:0 y:187 w:1024 h:649, keep x:0 y:187 w:1024 h:649;
"), "{log}");
        assert!(log.contains("    → Bars found, interior textured: bars cut
"), "{log}");
        assert!(log.contains("    → 67.9% of the kept area covered by the product proxy
"), "{log}");
        // No error, no row.
        assert!(!render(&sample()).contains("Model error"));
    }

    /// 41.4 moves a handle inside a per-image value that crosses threads.
    #[test]
    fn the_heuristic_gets_a_row_only_when_it_ran() {
        let mut rec = sample();
        assert!(!render(&rec).contains("Heuristic"));
        rec.heuristic = Some("line at row 130".into());
        assert!(render(&rec).contains(&format!("{:<27}line at row 130
", "    Heuristic")), "{}", render(&rec));
        rec.heuristic = Some("no cut: RedVeto".into());
        assert!(render(&rec).contains(&format!("{:<27}no cut: RedVeto
", "    Heuristic")));
    }

    #[test]
    fn the_handle_can_move_between_threads() {
        fn send<T: Send>() {}
        send::<Session>();
    }

    #[test]
    fn an_inert_handle_runs_no_closure() {
        let mut trace = Session::inert();
        assert!(!trace.active());
        trace.image(stage::ORIGINAL, || panic!("an inert handle must not build a picture"));
        trace.record(|_| panic!("an inert handle must not run a record closure"));
    }

    #[test]
    fn the_placeholder_is_grey_and_says_ko_only_for_a_ko_image() {
        let plain = placeholder(false);
        assert!(plain.pixels().all(|p| p.0 == [128, 128, 128]));
        let ko = placeholder(true);
        assert_eq!(ko.get_pixel(0, 0).0, [128, 128, 128]);
        assert!(ko.pixels().any(|p| p.0 == [0, 0, 0]));
    }
}

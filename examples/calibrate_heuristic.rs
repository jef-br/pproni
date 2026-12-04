//! Dev tool, never part of the shipped exe: calibrates the no-face heuristic against YuNet. For each
//! image in a folder where YuNet finds exactly one face, prints one CSV row:
//! `file,yunet_cut_row,heuristic,height`. Rows are working-resolution rows of the picture after
//! framing (the box `core::detect` hands the headcut), the same picture for both; `heuristic` is its
//! cut row or `no cut: <check>`; `height` is that picture's height. The heuristic runs whatever the
//! top edge says, so every one-face image gets a row. Images with no or several faces are skipped.
//!
//! Usage: cargo run --release --example calibrate_heuristic -- <image folder>
//! Same runtime and graphics card as the exe (`core::preflight`). See docs/work-state/2026-12-03-headcut-epic-plan.md.

use image::imageops;
use pproni::core::options::Options;
use pproni::core::preprocessor::{heuristic, maria_antonieta};
use pproni::core::{detect, preflight, trace};
use std::path::{Path, PathBuf};

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| {
        eprintln!("usage: calibrate_heuristic <image folder>");
        std::process::exit(2);
    }));
    if let Err(e) = preflight() {
        eprintln!("cannot start: {e}");
        std::process::exit(1);
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| is_image(p))
        .collect();
    files.sort();

    println!("file,yunet_cut_row,heuristic,height");
    for file in files {
        let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let options = Options { enable_headcuts: true };
        let detected = match detect(&file, &options, &mut trace::Session::inert()) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("{name}: {e}");
                continue;
            }
        };
        let (Some(face), Some((_, mask))) = (&detected.face, &detected.classified) else { continue };
        let c = face.content;
        let picture = imageops::crop_imm(&detected.prep.working, c.x, c.y, c.w, c.h).to_image();
        let mask = mask.cropped(c);
        let Some(faces) = maria_antonieta::face_lines(&picture, &mask) else { continue };
        let [yunet] = faces[..] else { continue };
        let yunet = yunet.map_or("none".to_owned(), |row| row.to_string());
        let found = match heuristic::find_cut(&picture, &mask) {
            Ok(row) => row.to_string(),
            Err(why) => format!("no cut: {why:?}"),
        };
        println!("{name},{yunet},{found},{}", picture.height());
    }
}

fn is_image(p: &Path) -> bool {
    matches!(
        p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(),
        Some("jpg" | "jpeg" | "png" | "webp" | "bmp")
    )
}

//! Neighbour lookup: the cut exports of earlier runs that sit in the batch's folders, found by file
//! name and read for their mark. #42 uses them as the cut benchmark of a group; nothing calls this
//! yet. See docs/work-state/2026-12-03-headcut-epic-plan.md (41.5).

use super::groups;
use pproni::core::exporter::save::read_mark_file;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

/// Suffix of the exporter's mask picture, before the extension (`<stem>_segmask.jpg`).
const SEGMASK_SUFFIX: &str = "_segmask";
/// Between a trace picture's stem and its stage number (`<stem>  -  NN.jpg`), as `core::trace` writes it.
const TRACE_SEPARATOR: &str = "  -  ";
/// Start of the debug-tag suffix the exporter appends to a stem (`--EIX=<trbl>[--BGC=..][--FGC=..]`).
const TAG_START: &str = "--EIX=";

/// The marked JPEGs in `input` and `output`, each folder read as `batch::collect` reads its input:
/// the folder itself plus its direct subfolders, no deeper. Keyed by [`groups::key`] of the file's
/// name without its debug tag, under the batch's `noise` words. Each list is (path, mark) sorted by
/// path. A file with no mark, a debug side file, or an empty key is left out.
/// A JPEG is a file whose extension is `jpg`, in any letter case: the exporter writes no other.
/// A folder that cannot be read counts as empty.
pub fn find(
    input: &Path,
    output: &Path,
    noise: &HashSet<String>,
) -> BTreeMap<BTreeSet<String>, Vec<(PathBuf, f32)>> {
    let mut found: BTreeMap<BTreeSet<String>, Vec<(PathBuf, f32)>> = BTreeMap::new();
    for path in jpegs(input).into_iter().chain(jpegs(output)) {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if is_debug_side_file(name) {
            continue;
        }
        let key = groups::key(&strip_debug_tag(name), noise);
        if key.is_empty() {
            continue;
        }
        if let Some(mark) = read_mark_file(&path) {
            found.entry(key).or_default().push((path, mark));
        }
    }
    for list in found.values_mut() {
        list.sort_by(|a, b| a.0.cmp(&b.0));
    }
    found
}

/// The `.jpg` files in `dir` and in its direct subfolders.
fn jpegs(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut subdirs = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return files;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            subdirs.push(path);
        } else if is_jpg(&path) {
            files.push(path);
        }
    }
    for sub in subdirs {
        let Ok(entries) = std::fs::read_dir(&sub) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() && is_jpg(&path) {
                files.push(path);
            }
        }
    }
    files
}

fn is_jpg(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("jpg"))
}

/// True for a `.jpg` that Pproni writes beside an export for debugging: `<stem>_segmask.jpg` or a
/// trace picture `<stem>  -  NN.jpg`. (`<stem>  -  log.txt` is no JPEG and never gets here.)
fn is_debug_side_file(name: &str) -> bool {
    let stem = name.rfind('.').map_or(name, |dot| &name[..dot]);
    if stem.ends_with(SEGMASK_SUFFIX) {
        return true;
    }
    stem.rsplit_once(TRACE_SEPARATOR)
        .is_some_and(|(_, stage)| !stage.is_empty() && stage.bytes().all(|b| b.is_ascii_digit()))
}

/// `name` without its debug tag: from the first `--EIX=` of the stem up to the extension.
fn strip_debug_tag(name: &str) -> String {
    let (stem, ext) = name.rfind('.').map_or((name, ""), |dot| name.split_at(dot));
    let stem = stem.find(TAG_START).map_or(stem, |at| &stem[..at]);
    format!("{stem}{ext}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};
    use pproni::core::exporter::save::save_jpeg_marked;

    /// A fresh folder under the system temp folder, removed when dropped.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let dir = std::env::temp_dir().join(format!("pproni_test_neighbours_{name}_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("make scratch folder");
            Scratch(dir)
        }

        fn path(&self, relative: &str) -> PathBuf {
            self.0.join(relative)
        }

        /// A JPEG at `relative`, marked with `mark` when given.
        fn jpeg(&self, relative: &str, mark: Option<f32>) -> PathBuf {
            let path = self.path(relative);
            std::fs::create_dir_all(path.parent().unwrap()).expect("make folder");
            let img = RgbImage::from_pixel(8, 8, Rgb([200, 100, 50]));
            save_jpeg_marked(&img, &path, 90, mark).expect("save");
            path
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn key_of(words: &[&str]) -> BTreeSet<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn the_debug_tag_goes_from_eix_to_the_extension() {
        assert_eq!(strip_debug_tag("lumo_navy_B--EIX=0110.jpg"), "lumo_navy_B.jpg");
        assert_eq!(
            strip_debug_tag("lumo_navy_B--EIX=0110--BGC=ffffff--FGC=102030.jpg"),
            "lumo_navy_B.jpg"
        );
        assert_eq!(strip_debug_tag("lumo_navy_B--EIX=____.jpg"), "lumo_navy_B.jpg");
        assert_eq!(strip_debug_tag("lumo.navy_B.jpg"), "lumo.navy_B.jpg");
        assert_eq!(strip_debug_tag("lumo_navy_B"), "lumo_navy_B");
    }

    #[test]
    fn side_files_are_the_segmask_and_the_trace_pictures_only() {
        assert!(is_debug_side_file("lumo_navy_B_segmask.jpg"));
        assert!(is_debug_side_file("lumo_navy_B  -  07.jpg"));
        assert!(is_debug_side_file("lumo_navy_B  -  15.jpg"));
        assert!(!is_debug_side_file("lumo_navy_B.jpg"));
        assert!(!is_debug_side_file("lumo_navy_B--EIX=0110.jpg"));
        assert!(!is_debug_side_file("lumo - navy_B.jpg"));
        assert!(!is_debug_side_file("lumo  -  navy.jpg"));
    }

    #[test]
    fn marked_exports_are_found_by_key_and_the_rest_is_left_out() {
        let input = Scratch::new("in");
        let output = Scratch::new("out");
        let none = HashSet::new();

        // Input: a marked file, an unmarked one, a subfolder, and a second level that is ignored.
        let lumo_in = input.jpeg("Lumo_navy_B.jpg", Some(0.8));
        input.jpeg("Zinto_teal_B.jpg", None);
        let kestra_sub = input.jpeg("shoes/Kestra_ivory_F.jpg", Some(0.3));
        input.jpeg("shoes/deep/Kestra_ivory_B.jpg", Some(0.9));
        input.jpeg("shoes/deep/Abigail_green_B.jpg", Some(0.9));

        // Output: debug-tagged exports, side files, an empty key, a non-JPEG name, a second level.
        let lumo_out = output.jpeg("Lumo_navy_F--EIX=0110--BGC=ffffff--FGC=102030.jpg", Some(0.6));
        let kestra_out = output.jpeg("shoes/Kestra_ivory_B--EIX=____.jpg", Some(0.4));
        output.jpeg("Lumo_navy_F_segmask.jpg", Some(0.1));
        output.jpeg("Lumo_navy_F  -  03.jpg", Some(0.1));
        std::fs::write(output.path("Lumo_navy_F  -  log.txt"), "ma:0.1").unwrap();
        output.jpeg("77Q_31_95--EIX=0110.jpg", Some(0.5));
        output.jpeg("second/level/Lumo_navy_B.jpg", Some(0.2));

        let found = find(&input.0, &output.0, &none);

        let mut expected_keys = vec![key_of(&["kestra", "ivory"]), key_of(&["lumo", "navy"])];
        expected_keys.sort();
        assert_eq!(found.keys().cloned().collect::<Vec<_>>(), expected_keys);

        // Written as `ma:0.8000` and read back, so the values are the same `f32` as the literals.
        let mut lumo = vec![(lumo_in, 0.8), (lumo_out, 0.6)];
        lumo.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(found[&key_of(&["lumo", "navy"])], lumo);

        let mut kestra = vec![(kestra_sub, 0.3), (kestra_out, 0.4)];
        kestra.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(found[&key_of(&["kestra", "ivory"])], kestra);
    }

    #[test]
    fn noise_words_are_left_out_of_the_key() {
        let input = Scratch::new("noise_in");
        let output = Scratch::new("noise_out");
        let marked = output.jpeg("Acme_lumo_B--EIX=0110.jpg", Some(0.7));
        let noise = HashSet::from(["acme".to_owned()]);

        let found = find(&input.0, &output.0, &noise);

        assert_eq!(found.len(), 1);
        let list = &found[&key_of(&["lumo"])];
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].0, marked);
    }

    #[test]
    fn a_missing_folder_gives_no_neighbours() {
        let gone = std::env::temp_dir().join("pproni_test_neighbours_does_not_exist");
        assert!(find(&gone, &gone, &HashSet::new()).is_empty());
    }
}

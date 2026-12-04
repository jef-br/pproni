//! Groups a batch by file name. Each name reduces to a set of words, its key; files with the same
//! non-empty key are shots of one product. The rule is PRISM's exact-key sibling match, without its
//! loose second pass; the size cap is Pproni's own (`GROUP_MAX_MEMBERS`). Pure functions on names:
//! no file access.
//! Names must come without Pproni's debug-tag suffix (`--EIX=...`): nothing here strips it.

use pproni::core::config::{
    CODE_MAX_LETTERS, GROUP_MAX_MEMBERS, NOISE_FLOOR_FILES, NOISE_SHARE, SHOT_NUMBER_MAX_DIGITS,
    SHOT_WORDS,
};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The grouping key of `file_name`: its words minus `noise`, the noise words of its batch (see
/// [`groups`]). Empty when the name says nothing about the product (`77Q_31_95.jpg`).
/// `file_name` is a bare name, no folder; the text after its last `.` is the extension, ignored.
pub fn key(file_name: &str, noise: &HashSet<String>) -> BTreeSet<String> {
    let mut key = words(file_name);
    key.retain(|word| !noise.contains(word));
    key
}

/// Groups the batch `names` by [`key`]. Returns indices into `names`, each exactly once. Files with
/// the same non-empty key form one group, of at most `GROUP_MAX_MEMBERS` (a bigger one is cut into
/// consecutive groups of that size, in member order); a file with an empty key, or a key no other
/// file has, is a group of one. The batch's noise words are left out of every key: see
/// `NOISE_SHARE`. Members are sorted by name, groups by their first member's name, in plain `str`
/// order (byte order: `B` before `a`).
pub fn groups(names: &[&str]) -> Vec<Vec<usize>> {
    let all: Vec<BTreeSet<String>> = names.iter().map(|name| words(name)).collect();
    let noise = batch_noise(&all);

    let mut out = Vec::new();
    let mut shared: BTreeMap<BTreeSet<String>, Vec<usize>> = BTreeMap::new();
    for (i, name) in names.iter().enumerate() {
        let key = key(name, &noise);
        if key.is_empty() {
            out.push(vec![i]);
        } else {
            shared.entry(key).or_default().push(i);
        }
    }
    out.extend(shared.into_values());

    for group in &mut out {
        group.sort_by_key(|&i| names[i]);
    }
    // A group over the cap is cut into consecutive groups of at most `GROUP_MAX_MEMBERS`.
    let mut out: Vec<Vec<usize>> = out
        .iter()
        .flat_map(|group| group.chunks(GROUP_MAX_MEMBERS).map(<[usize]>::to_vec))
        .collect();
    out.sort_by_key(|group| names[group[0]]);
    out
}

/// The words of `file_name`, before batch noise: lowercased and unaccented, cut at every character
/// that is not `a-z` or `0-9`. A piece of 1 to `CODE_MAX_LETTERS` letters then digits is a code,
/// kept whole (`f2`); other pieces are cut where letters meet digits (`magenta76` → `magenta`,
/// `76`). Single characters, shot numbers and `SHOT_WORDS` are dropped; everything else is kept.
fn words(file_name: &str) -> BTreeSet<String> {
    let stem = file_name
        .rfind('.')
        .map_or(file_name, |dot| &file_name[..dot]);
    let clean: String = stem.to_lowercase().chars().filter_map(unaccent).collect();

    let mut words = BTreeSet::new();
    for piece in clean.split(|c: char| !c.is_ascii_lowercase() && !c.is_ascii_digit()) {
        if is_code(piece) {
            words.insert(piece.to_owned());
            continue;
        }
        for part in letter_digit_runs(piece) {
            let digits = part.bytes().all(|b| b.is_ascii_digit());
            let shot_number = digits && part.len() <= SHOT_NUMBER_MAX_DIGITS;
            if part.len() >= 2 && !shot_number && !SHOT_WORDS.contains(&part) {
                words.insert(part.to_owned());
            }
        }
    }
    words
}

/// The noise words of a batch, from one word set per file (see `NOISE_SHARE`).
fn batch_noise(all: &[BTreeSet<String>]) -> HashSet<String> {
    let mut files_per_word: HashMap<&str, usize> = HashMap::new();
    for words in all {
        for word in words {
            *files_per_word.entry(word.as_str()).or_default() += 1;
        }
    }
    let limit = (all.len() as f64 * NOISE_SHARE).max(NOISE_FLOOR_FILES as f64);
    files_per_word
        .into_iter()
        .filter(|&(_, files)| files as f64 > limit)
        .map(|(word, _)| word.to_owned())
        .collect()
}

/// True for a piece of 1 to `CODE_MAX_LETTERS` letters followed by digits only (`f2`, `z123456`).
fn is_code(piece: &str) -> bool {
    let letters = piece.bytes().take_while(u8::is_ascii_lowercase).count();
    (1..=CODE_MAX_LETTERS).contains(&letters)
        && letters < piece.len()
        && piece.bytes().skip(letters).all(|b| b.is_ascii_digit())
}

/// `piece` cut where letters meet digits: `magenta76` → `magenta`, `76`; `25w` → `25`, `w`.
/// Byte indices are safe: `piece` is ASCII.
fn letter_digit_runs(piece: &str) -> Vec<&str> {
    let bytes = piece.as_bytes();
    let mut runs = Vec::new();
    let mut start = 0;
    for i in 1..bytes.len() {
        if bytes[i].is_ascii_digit() != bytes[i - 1].is_ascii_digit() {
            runs.push(&piece[start..i]);
            start = i;
        }
    }
    runs.push(&piece[start..]);
    runs
}

/// `c` without its accent; expects lowercase. `None` for a combining accent (U+0300 to U+036F, as
/// in decomposed names); the plain letter for the accented letters of Latin-1 and Latin
/// Extended-A; `c` itself otherwise. Letters with no plain form (`ø`, `ß`, `æ`, `ł`) and accented
/// letters of other blocks (`ș`) stay, so they cut the word later.
fn unaccent(c: char) -> Option<char> {
    let plain = match c {
        '\u{300}'..='\u{36f}' => return None,
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' => 'd',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ĥ' => 'h',
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' => 'i',
        'ĵ' => 'j',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' => 's',
        'ţ' | 'ť' => 't',
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ŵ' => 'w',
        'ý' | 'ÿ' | 'ŷ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        _ => c,
    };
    Some(plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(words: &[&str]) -> BTreeSet<String> {
        words.iter().map(|word| word.to_string()).collect()
    }

    /// The key with no batch noise.
    fn bare_key(file_name: &str) -> BTreeSet<String> {
        key(file_name, &HashSet::new())
    }

    /// The usual back + front pair: view letters drop out, so both names give one key.
    #[test]
    fn back_and_front_of_one_product_group() {
        let names = ["Lumo_navy_B.jpg", "Lumo_navy_F.jpg"];
        assert_eq!(bare_key(names[0]), set(&["lumo", "navy"]));
        assert_eq!(groups(&names), vec![vec![0, 1]]);
    }

    /// `bottom` is not a shot word; ` (1)`, `_2` and view letters are dropped; `Z123456` is a code.
    #[test]
    fn keys_of_the_extract_examples() {
        assert_eq!(
            bare_key("Kestra_ivory_B - BOTTOM (1).jpg"),
            set(&["kestra", "bottom", "ivory"])
        );
        assert_eq!(bare_key("Zinto_teal_2.jpg"), set(&["zinto", "teal"]));
        assert_eq!(
            bare_key("QQ shop Z123456.jpg"),
            set(&["qq", "shop", "z123456"])
        );
    }

    /// Two empty keys are equal but never a group; a key with no partner is a group of one too.
    #[test]
    fn empty_key_or_no_partner_is_a_group_of_one() {
        assert!(bare_key("77Q_31_95.jpg").is_empty());
        assert_eq!(
            groups(&["77Q_31_95.jpg", "77Q_604.jpg"]),
            vec![vec![0], vec![1]]
        );
        assert_eq!(
            groups(&["lumo_teal_B.jpg", "Lumo_navy_B.jpg"]),
            vec![vec![1], vec![0]]
        );
    }

    /// `det0` is cut into `det` + `0` (three letters is too long for a code), so `det` stays in
    /// every key; the 8-digit stem decides the group.
    #[test]
    fn production_shape_groups_by_stem() {
        let names = [
            "12345678_det0.jpg",
            "12345678_det1.jpg",
            "87654321_det0.jpg",
        ];
        assert_eq!(bare_key(names[0]), set(&["12345678", "det"]));
        assert_eq!(groups(&names), vec![vec![0, 1], vec![2]]);
    }

    #[test]
    fn letters_and_digits_split_but_short_codes_stay_whole() {
        assert_eq!(
            bare_key("CARDIGAN_MAGENTA76_A.jpg"),
            set(&["cardigan", "magenta"])
        );
        assert_eq!(
            groups(&["CARDIGAN_MAGENTA76_A.jpg", "cardigan_76_magenta_C.jpg"]),
            vec![vec![0, 1]]
        );
        assert_eq!(
            bare_key("magenta2025_E180.jpg"),
            set(&["2025", "e180", "magenta"])
        );
        assert_eq!(
            bare_key("Abigail_green_F2.jpg"),
            set(&["abigail", "f2", "green"])
        );
    }

    /// Precomposed (Latin-1, Latin Extended-A) and decomposed accents all strip; letters with no
    /// plain form cut the word.
    #[test]
    fn accents_are_stripped() {
        let names = [
            "Ârïsa_crème_B.jpg",
            "arisa_creme_F.jpg",
            "Ari\u{308}sa_cre\u{300}me_S.jpg",
        ];
        assert_eq!(bare_key(names[0]), set(&["arisa", "creme"]));
        assert_eq!(groups(&names), vec![vec![2, 1, 0]]);
        assert_eq!(
            bare_key("Škoda_Kraków_İzmir.jpg"),
            set(&["izmir", "krakow", "skoda"])
        );
        assert_eq!(bare_key("Søren_Łódź.jpg"), set(&["odz", "ren"]));
    }

    #[test]
    fn case_and_extension_do_not_count() {
        assert_eq!(
            groups(&["LUMO_Navy_B.jpg", "lumo_navy_F.PNG"]),
            vec![vec![0, 1]]
        );
        // Only the text after the last dot is the extension.
        assert_eq!(
            bare_key("lumo.navy_B.jpg"),
            set(&["lumo", "navy"])
        );
    }

    /// Noise needs both: more than half the batch and more than `NOISE_FLOOR_FILES` files.
    #[test]
    fn batch_noise_needs_more_than_half_and_more_than_ten_files() {
        let acme_is_noise = |files: usize, carriers: usize| {
            let all: Vec<BTreeSet<String>> = (0..files)
                .map(|i| {
                    let mut words = BTreeSet::from([format!("product{i}")]);
                    if i < carriers {
                        words.insert("acme".to_owned());
                    }
                    words
                })
                .collect();
            batch_noise(&all).contains("acme")
        };
        assert!(acme_is_noise(20, 11));
        assert!(!acme_is_noise(20, 10));
        assert!(acme_is_noise(21, 11));
        assert!(!acme_is_noise(15, 10)); // more than half, not more than 10 files
        assert!(!acme_is_noise(30, 11)); // more than 10 files, not more than half
    }

    /// `files` names, the first `carriers` with the brand word `acme`. The first name
    /// (`acme_prodaa_B`) and the last (`prodaa_F`) share a key only when `acme` is noise.
    fn branded_batch(files: usize, carriers: usize) -> Vec<String> {
        let letter = |n: usize| (b'a' + n as u8) as char;
        (0..files)
            .map(|i| {
                let brand = if i < carriers { "acme_" } else { "" };
                let (product, view) = if i == files - 1 { (0, 'F') } else { (i, 'B') };
                let product = format!("prod{}{}", letter(product / 26), letter(product % 26));
                format!("{brand}{product}_{view}.jpg")
            })
            .collect()
    }

    #[test]
    fn batch_noise_drops_out_of_every_key() {
        let first_and_last_together = |names: Vec<String>| {
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            let last = names.len() - 1;
            groups(&names)
                .iter()
                .any(|group| group.contains(&0) && group.contains(&last))
        };
        assert!(first_and_last_together(branded_batch(20, 11)));
        assert!(!first_and_last_together(branded_batch(20, 10)));
    }

    #[test]
    fn groups_come_sorted_by_name() {
        let names = [
            "zeta_red_F.jpg",
            "alpha_blue_F.jpg",
            "zeta_red_B.jpg",
            "77Q_31_95.jpg",
            "alpha_blue_B.jpg",
        ];
        assert_eq!(groups(&names), vec![vec![3], vec![4, 1], vec![2, 0]]);
    }

    /// A key shared by more than `GROUP_MAX_MEMBERS` files is cut into consecutive groups of at most
    /// that many, in name order; a group at the cap stays whole. `members` files of one product
    /// come first (indices `0..members`), then twice as many files with no key, so the shared words are not batch noise.
    #[test]
    fn a_group_over_the_cap_is_split_in_order() {
        let split = |members: usize| {
            let names: Vec<String> = (0..members)
                .map(|i| format!("lumo_navy_{i:02}.jpg"))
                .chain((0..2 * members).map(|i| format!("77Q_{i}_95.jpg")))
                .collect();
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            let found = groups(&names);
            found.into_iter().filter(|group| group[0] < members).collect::<Vec<_>>()
        };
        let full = GROUP_MAX_MEMBERS;
        assert_eq!(split(full), vec![(0..full).collect::<Vec<_>>()]);
        assert_eq!(split(full + 1), vec![(0..full).collect::<Vec<_>>(), vec![full]]);
        assert_eq!(
            split(2 * full + 1),
            vec![(0..full).collect::<Vec<_>>(), (full..2 * full).collect::<Vec<_>>(), vec![2 * full]]
        );
    }

    /// Counts only, never a name, over the file names in the git-ignored `JB headcut images`
    /// folder: no batch noise, 19 empty keys, and 241 non-empty groups.
    #[test]
    #[ignore = "needs the git-ignored JB headcut images folder"]
    fn headcut_test_folder_counts() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/JB headcut images");
        let names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        assert_eq!(names.len(), 510);
        let all: Vec<BTreeSet<String>> = names.iter().map(|name| words(name)).collect();
        let noise = batch_noise(&all);
        assert!(noise.is_empty(), "{} noise words", noise.len());

        let grouped = groups(&names);
        let empty = grouped
            .iter()
            .filter(|group| key(names[group[0]], &noise).is_empty())
            .count();
        assert_eq!(empty, 19);
        assert_eq!(grouped.len() - empty, 241);
    }
}

//! Batch processing: enumerate the images in `input` and its direct subfolders, and process each.
//! Matches the folder-bootstrap flow in `docs/diagrams/JBA2B.drawio.svg`.

use super::i18n::Lang;
use super::groups;
use super::progress::Progress;
use pproni::core;
use pproni::core::options::Options;
use pproni::core::trace;
use rayon::prelude::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

pub struct Summary {
    pub ok: usize,
    pub failed: usize,
    pub seconds: f64,
    /// One line per failed file, collected not printed: the progress bar owns the screen until the
    /// shell reports them.
    pub failures: Vec<String>,
}

const SUPPORTED: &[&str] = &["jpg", "jpeg", "png", "bmp", "tif", "tiff", "webp"];

/// Process every supported image in `input` into `output`. The batch is grouped by file name
/// (`groups`); groups run in parallel, and inside a group one thread detects every member, then cuts
/// them. Originals of successes move to `backup` (core's exporter does it); failures stay in `input`
/// untouched. `footer`: the lines held under the progress bar for the whole run. `options` goes
/// unchanged to every file.
pub fn run(
    input: &Path,
    output: &Path,
    backup: &Path,
    footer: &[String],
    lang: Lang,
    options: &Options,
) -> Summary {
    let start = Instant::now();
    let _ = std::fs::create_dir_all(output);
    let _ = std::fs::create_dir_all(backup);

    let ok = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::new());
    let jobs = collect(input, output, backup);
    let progress = Progress::new(jobs.len(), footer, lang);
    // The key reads the bare file name, subfolder or not.
    let names: Vec<String> = jobs
        .iter()
        .map(|(src, _, _)| src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    groups::groups(&names).par_iter().for_each(|group| {
        let members: Vec<&Job> = group.iter().map(|&i| &jobs[i]).collect();
        run_group(
            &members,
            |(src, dest, backup_dest)| {
                if let Some(parent) = dest.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if let Some(parent) = backup_dest.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                // As `core::process_file` starts its trace.
                let mut trace = trace::begin(dest);
                trace.record(|r| {
                    r.filename = src.file_name().map(|n| n.to_string_lossy().into_owned());
                    r.headcut_on = options.enable_headcuts;
                });
                trace
            },
            |(src, _, _), trace| core::detect(src, options, trace),
            |detected, (src, dest, backup_dest), trace| core::cut(detected, src, dest, backup_dest, trace),
            |(src, _, _), done| {
                match done {
                    Ok(()) => {
                        ok.fetch_add(1, Ordering::Relaxed);
                    }
                    Err(e) => {
                        if let Ok(mut list) = failures.lock() {
                            list.push(format!("failed: {} — {e}", src.display()));
                        }
                    }
                }
                progress.tick();
            },
        );
    });

    let failures = failures.into_inner().unwrap_or_default();
    Summary {
        ok: ok.load(Ordering::Relaxed),
        failed: failures.len(),
        seconds: (start.elapsed().as_secs_f64() * 100.0).round() / 100.0,
        failures,
    }
}

/// Source, destination and backup path of one image, as [`collect`] makes them.
type Job = (PathBuf, PathBuf, PathBuf);

/// One group on the calling thread: `begin` starts each member's trace, `detect` runs on every
/// member in the group's order, then `cut` on each member that detected, in the same order. A
/// member that fails in either step is reported to `done` with its error and its trace marked as
/// left in INPUT; the other members go on. `done` is called once per member, as that member
/// finishes: on its detect failure, or after its cut.
fn run_group<D>(
    members: &[&Job],
    begin: impl Fn(&Job) -> trace::Session,
    detect: impl Fn(&Job, &mut trace::Session) -> Result<D, String>,
    cut: impl Fn(D, &Job, &mut trace::Session) -> Result<(), String>,
    done: impl Fn(&Job, Result<(), String>),
) {
    let mut detected = Vec::new();
    for &job in members {
        let mut trace = begin(job);
        match detect(job, &mut trace) {
            Ok(found) => detected.push((job, trace, found)),
            Err(e) => {
                trace.record(|r| r.left_in_input = true);
                done(job, Err(e));
            }
        }
    }
    for (job, mut trace, found) in detected {
        let result = cut(found, job, &mut trace);
        if result.is_err() {
            trace.record(|r| r.left_in_input = true);
        }
        done(job, result);
    }
}

/// (source, destination, backup) triples. Images in `input` map into `output` and `backup`; images
/// in a direct subfolder map into a same-named subfolder of each (no deeper). A subfolder with no
/// images gets no counterpart. The backup keeps the original name; only the output becomes `.jpg`.
fn collect(input: &Path, output: &Path, backup: &Path) -> Vec<Job> {
    let mut jobs = Vec::new();
    let Ok(entries) = std::fs::read_dir(input) else {
        return jobs;
    };

    let mut subdirs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            subdirs.push(path);
        } else if is_supported(&path) {
            let dest = output.join(dest_name(&path));
            let kept = backup.join(source_name(&path));
            jobs.push((path, dest, kept));
        }
    }

    subdirs.sort();
    for dir in subdirs {
        let Some(name) = dir.file_name() else { continue };
        let Ok(sub_entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in sub_entries.flatten() {
            let path = entry.path();
            if path.is_file() && is_supported(&path) {
                let dest = output.join(name).join(dest_name(&path));
                let kept = backup.join(name).join(source_name(&path));
                jobs.push((path, dest, kept));
            }
        }
    }

    jobs.sort();
    jobs
}

fn is_supported(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| SUPPORTED.contains(&e.to_ascii_lowercase().as_str()))
            .unwrap_or(false)
}

fn dest_name(path: &Path) -> String {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("image");
    format!("{stem}.jpg")
}

/// The original's own file name, kept as-is for the backup copy.
fn source_name(path: &Path) -> String {
    path.file_name()
        .and_then(|s| s.to_str())
        .map(str::to_owned)
        .unwrap_or_else(|| dest_name(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn job(name: &str) -> Job {
        (PathBuf::from(name), PathBuf::new(), PathBuf::new())
    }

    /// Every member of a group is detected before any is cut; cuts keep the group's order; a member
    /// that fails detect or cut is reported when it fails, and the others go on.
    #[test]
    fn a_group_detects_every_member_before_it_cuts() {
        let jobs = [job("a"), job("b"), job("c"), job("d")];
        let members: Vec<&Job> = jobs.iter().collect();
        let events = RefCell::new(Vec::new());
        let log = |what: &str, job: &Job| events.borrow_mut().push(format!("{what} {}", job.0.display()));
        run_group(
            &members,
            |_| trace::Session::inert(),
            |job, _| {
                log("detect", job);
                if job.0 == Path::new("b") { Err("no".to_owned()) } else { Ok(()) }
            },
            |(), job, _| {
                log("cut", job);
                if job.0 == Path::new("c") { Err("no".to_owned()) } else { Ok(()) }
            },
            |job, result| log(if result.is_ok() { "ok" } else { "failed" }, job),
        );
        assert_eq!(
            *events.borrow(),
            ["detect a", "detect b", "failed b", "detect c", "detect d", "cut a", "ok a", "cut c", "failed c", "cut d", "ok d"]
        );
    }
}

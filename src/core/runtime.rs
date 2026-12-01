//! The ONNX Runtime shared library, carried inside the executable and written out once to a
//! per-user cache directory, because `ort`'s `load-dynamic` needs a real path.
//! See docs/architecture/05-single-exe.md.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// The DirectML build of ONNX Runtime (graphics card or CPU), the only runtime Pproni carries.
/// Gitignored, at the repo root; a missing file fails the build.
static DYLIB_BYTES: &[u8] =
    include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/onnxruntime-directml.dll"));

const DYLIB_NAME: &str = "pproni.dll";

/// Every file the runtime needs on disk, as (name, bytes). `DirectML.dll` is not one of them: it
/// comes with Windows 10 1903 and newer. See docs/architecture/modules/core-runtime.md.
fn embedded_files() -> [(&'static str, &'static [u8]); 1] {
    [(DYLIB_NAME, DYLIB_BYTES)]
}

/// Path to an `onnxruntime.dll` on disk that `ort` can load.
///
/// `ORT_DYLIB_PATH` wins when it points at a real file (the `examples/` dev harness). Otherwise
/// the embedded copy is materialised in a temp directory and that path is returned.
pub fn onnxruntime_dylib() -> Result<PathBuf, String> {
    if let Some(p) = std::env::var_os("ORT_DYLIB_PATH") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Ok(p);
        }
    }
    extract_embedded()
}

/// Write the embedded files to `<base>/pproni/`, reusing any already there with the same hash;
/// a file with a different hash is overwritten by the exe's own copy.
/// `<base>` is the first writable of `%LOCALAPPDATA%`, the system temp dir and the exe's own
/// directory, so a machine with an unset or read-only `TEMP` still starts.
fn extract_embedded() -> Result<PathBuf, String> {
    let subdir = "pproni";
    let mut last_err = String::from("no writable directory for the ONNX Runtime");
    let files: Vec<(&str, &[u8], u64)> =
        embedded_files().iter().map(|&(name, bytes)| (name, bytes, hash(bytes))).collect();

    'bases: for base in candidate_bases() {
        let dir = base.join(subdir);

        if files.iter().all(|&(name, _, want)| same_on_disk(&dir.join(name), want)) {
            return Ok(dir.join(DYLIB_NAME));
        }
        if let Err(e) = fs::create_dir_all(&dir).map_err(|e| e.to_string()) {
            last_err = format!("create {}: {e}", dir.display());
            continue;
        }
        for &(name, bytes, want) in &files {
            if same_on_disk(&dir.join(name), want) {
                continue;
            }
            if let Err(e) = write_atomically(&dir, name, bytes, want) {
                last_err = e;
                continue 'bases;
            }
        }
        return Ok(dir.join(DYLIB_NAME));
    }
    Err(last_err)
}

/// Directories to try as the extraction root, best first.
fn candidate_bases() -> Vec<PathBuf> {
    let mut bases = Vec::new();
    if let Some(p) = std::env::var_os("LOCALAPPDATA") {
        bases.push(PathBuf::from(p));
    }
    bases.push(std::env::temp_dir());
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf))
    {
        bases.push(dir);
    }
    bases
}

/// Write to a uniquely named sibling, then rename into place. A half-written
/// file never carries the final name, and concurrent Pproni processes racing on
/// the same target are harmless — the loser sees the winner's finished file.
fn write_atomically(dir: &Path, name: &str, bytes: &[u8], want: u64) -> Result<(), String> {
    let dest = dir.join(name);
    let tmp = dir.join(format!("{}.{}.tmp", name, std::process::id()));

    let mut f = fs::File::create(&tmp)
        .map_err(|e| format!("create {}: {e}", tmp.display()))?;
    f.write_all(bytes)
        .and_then(|_| f.sync_all())
        .map_err(|e| format!("write {}: {e}", tmp.display()))?;
    drop(f);

    match fs::rename(&tmp, &dest) {
        Ok(()) => Ok(()),
        Err(_) if same_on_disk(&dest, want) => {
            let _ = fs::remove_file(&tmp);
            Ok(())
        }
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(format!("rename into {}: {e}", dest.display()))
        }
    }
}

/// True when the file at `path` exists and its hash is `want`.
fn same_on_disk(path: &Path, want: u64) -> bool {
    fs::read(path).map(|d| hash(&d) == want).unwrap_or(false)
}

/// FNV-1a over every byte. Only used to tell two copies of the runtime apart, within one run.
fn hash(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

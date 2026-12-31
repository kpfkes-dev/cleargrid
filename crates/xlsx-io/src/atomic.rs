#![forbid(unsafe_code)]

//! Crash-safe atomic file writer (temp file in target directory + `sync_all` + `rename`).

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);
#[cfg(any(windows, test))]
const WINDOWS_LONG_PATH_THRESHOLD: usize = 240;

#[cfg(any(windows, test))]
fn apply_windows_extended_prefix(path_str: &str) -> String {
    if path_str.len() <= WINDOWS_LONG_PATH_THRESHOLD || path_str.starts_with(r"\\?\") {
        return path_str.to_owned();
    }
    let normalized = path_str.replace('/', r"\");
    if let Some(unc_tail) = normalized.strip_prefix(r"\\") {
        format!(r"\\?\UNC\{unc_tail}")
    } else {
        format!(r"\\?\{normalized}")
    }
}

fn prepare_path_for_os(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let abs = if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir()
                .map(|cwd| cwd.join(path))
                .unwrap_or_else(|_| path.to_path_buf())
        };
        if let Some(s) = abs.to_str()
            && s.len() > WINDOWS_LONG_PATH_THRESHOLD {
                return PathBuf::from(apply_windows_extended_prefix(s));
            }
        abs
    }
    #[cfg(not(windows))]
    {
        path.to_path_buf()
    }
}

fn is_unc_raw(s: &str) -> bool {
    let t = s.trim();
    (t.starts_with(r"\\")
        && (!t.starts_with(r"\\?\")
            || t.starts_with(r"\\?\UNC\")
            || t.starts_with(r"\\?\unc\")))
        || t.starts_with("//")
}

fn check_symlink_not_unc(path: &Path) -> io::Result<()> {
    if let Ok(target) = fs::read_link(path)
        && let Some(s) = target.to_str()
            && is_unc_raw(s) {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "refusing to follow symlink to UNC/network path",
                ));
            }
    Ok(())
}

fn resolve_atomic_target(path: &Path) -> io::Result<PathBuf> {
    let input_path = prepare_path_for_os(path);
    if fs::symlink_metadata(&input_path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        check_symlink_not_unc(&input_path)?;
        let link_parent = input_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let canon_parent = fs::canonicalize(link_parent)?;
        let canon_target = fs::canonicalize(&input_path)?;
        if !canon_target.starts_with(&canon_parent) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "symlink target escapes parent directory",
            ));
        }
        Ok(prepare_path_for_os(&canon_target))
    } else {
        Ok(input_path)
    }
}

/// Atomically writes `bytes` to `path` via a sibling temporary file, `sync_all()`, and `rename()`.
/// If `path` is a symbolic link, its resolved target must remain inside the link's parent directory.
pub fn write_file_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let resolved = resolve_atomic_target(path)?;
    write_resolved_atomic(resolved.as_path(), bytes)
}

/// Atomically streams a file to `path` via a sibling temporary file, `sync_all()`, and `rename()`.
/// The closure writes into the temporary file; nothing is replaced if it returns an error.
pub fn write_file_atomic_stream<F>(path: &Path, write_fn: F) -> io::Result<()>
where
    F: FnOnce(&mut fs::File) -> io::Result<()>,
{
    let resolved = resolve_atomic_target(path)?;
    write_resolved_atomic_with(resolved.as_path(), write_fn)
}

/// Atomically writes `bytes` to `path`, guaranteeing that both `path` and any symlink target
/// stay strictly within `allowed_root`.
pub fn write_file_atomic_in_root(path: &Path, bytes: &[u8], allowed_root: &Path) -> io::Result<()> {
    if let Some(s) = path.to_str()
        && is_unc_raw(s) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "refusing to write to UNC/network path",
            ));
        }
    let canon_root = fs::canonicalize(allowed_root)?;
    let input_path = prepare_path_for_os(path);
    let is_sym = fs::symlink_metadata(&input_path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false);
    let resolved = if is_sym {
        check_symlink_not_unc(&input_path)?;
        let canon_target = fs::canonicalize(&input_path)?;
        if !canon_target.starts_with(&canon_root) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "symlink target escapes allowed root directory",
            ));
        }
        prepare_path_for_os(&canon_target)
    } else {
        let parent = input_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let canon_parent = fs::canonicalize(parent)?;
        if !canon_parent.starts_with(&canon_root) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "target path escapes allowed root directory",
            ));
        }
        input_path
    };
    write_resolved_atomic(resolved.as_path(), bytes)
}

fn write_resolved_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_resolved_atomic_with(path, |file| file.write_all(bytes))
}

fn write_resolved_atomic_with<F>(path: &Path, write_fn: F) -> io::Result<()>
where
    F: FnOnce(&mut fs::File) -> io::Result<()>,
{
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file");
    let pid = std::process::id();

    let mut attempt = 0u32;
    let (tmp_path, mut file) = loop {
        let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate_raw: PathBuf = parent.join(format!(".{file_name}.cleargrid.{pid}.{seq}.tmp"));
        let candidate = prepare_path_for_os(&candidate_raw);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(f) => break (candidate, f),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && attempt < 16 => {
                attempt += 1;
                continue;
            }
            Err(e) => return Err(e),
        }
    };

    let write_res = (|| -> io::Result<()> {
        write_fn(&mut file)?;
        file.sync_all()?;
        Ok(())
    })();
    drop(file);

    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(e);
    }

    if let Err(e) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(e);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_extended_prefix_applied_for_long_paths() {
        let short = r"C:\short\file.xlsx";
        assert_eq!(apply_windows_extended_prefix(short), short);

        let long_dir = "a".repeat(250);
        let long_path = format!(r"C:\{long_dir}\file.xlsx.tmp");
        assert_eq!(
            apply_windows_extended_prefix(&long_path),
            format!(r"\\?\C:\{long_dir}\file.xlsx.tmp")
        );

        let long_unc = format!(r"\\server\share\{long_dir}\file.xlsx.tmp");
        assert_eq!(
            apply_windows_extended_prefix(&long_unc),
            format!(r"\\?\UNC\server\share\{long_dir}\file.xlsx.tmp")
        );

        let already = format!(r"\\?\C:\{long_dir}\file.xlsx.tmp");
        assert_eq!(apply_windows_extended_prefix(&already), already);
    }
}

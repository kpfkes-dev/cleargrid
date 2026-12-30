#![forbid(unsafe_code)]

//! Crash-safe atomic file writer (temp file in target directory + `sync_all` + `rename`).

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);
const WINDOWS_LONG_PATH_THRESHOLD: usize = 240;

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
        if let Some(s) = abs.to_str() {
            if s.len() > WINDOWS_LONG_PATH_THRESHOLD {
                return PathBuf::from(apply_windows_extended_prefix(s));
            }
        }
        abs
    }
    #[cfg(not(windows))]
    {
        path.to_path_buf()
    }
}

/// Atomically writes `bytes` to `path` via a sibling temporary file, `sync_all()`, and `rename()`.
/// If `path` is a symbolic link, resolves its target first so the symlink itself is preserved.
pub fn write_file_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let input_path = prepare_path_for_os(path);
    let resolved = if fs::symlink_metadata(&input_path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        prepare_path_for_os(&fs::canonicalize(&input_path)?)
    } else {
        input_path
    };
    let path = resolved.as_path();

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
        file.write_all(bytes)?;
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

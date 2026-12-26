//! Releases (ADR-0022): `<home>/releases/<sha>/{b42,b42d}` and the `current` link.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

/// How many releases are kept.
pub const KEEP: usize = 3;

pub const BINARIES: [&str; 2] = ["b42", "b42d"];

pub fn dir(home: &Path, sha: &str) -> PathBuf {
    home.join("releases").join(sha)
}

/// The link every start of `b42` and `b42d` goes through.
pub fn current(home: &Path) -> PathBuf {
    home.join("current")
}

/// The commit `current` points at.
pub fn current_sha(home: &Path) -> Option<String> {
    std::fs::read_link(current(home))
        .ok()?
        .file_name()?
        .to_str()
        .map(str::to_owned)
}

/// Whether both binaries of `sha` are installed.
pub fn installed(home: &Path, sha: &str) -> bool {
    BINARIES.iter().all(|b| dir(home, sha).join(b).is_file())
}

/// Copy the binaries of `from` into the release of `sha`; all or nothing.
pub fn install(home: &Path, sha: &str, from: &Path) -> Result<()> {
    let partial = dir(home, &format!("{sha}.partial"));
    let _ = std::fs::remove_dir_all(&partial);
    std::fs::create_dir_all(&partial)?;
    for b in BINARIES {
        std::fs::copy(from.join(b), partial.join(b)).with_context(|| format!("no binary {b}"))?;
    }
    let to = dir(home, sha);
    let _ = std::fs::remove_dir_all(&to);
    std::fs::rename(partial, to)?;
    Ok(())
}

/// Point `current` at the release of `sha`, atomically.
pub fn switch(home: &Path, sha: &str) -> Result<()> {
    anyhow::ensure!(installed(home, sha), "no release {sha}");
    let new = home.join("current.new");
    let _ = std::fs::remove_file(&new);
    // Relative, so that the home can move.
    std::os::unix::fs::symlink(Path::new("releases").join(sha), &new)?;
    std::fs::rename(new, current(home))?;
    Ok(())
}

/// Remove all but [`KEEP`] releases: those in `keep`, then the newest others.
pub fn prune(home: &Path, keep: &[&str]) -> Result<()> {
    let mut others: Vec<_> = std::fs::read_dir(home.join("releases"))?
        .flatten()
        .filter(|e| !keep.iter().any(|k| e.file_name() == *k))
        .map(|e| (e.metadata().and_then(|m| m.modified()).ok(), e.path()))
        .collect();
    others.sort();
    let room = KEEP.saturating_sub(keep.len());
    for (_, path) in others.iter().rev().skip(room) {
        std::fs::remove_dir_all(path)?;
    }
    Ok(())
}

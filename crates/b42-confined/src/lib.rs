//! Files in a directory an agent can write, the clone or the home of a run (SYS-61).
//!
//! The host opens them below that directory and follows no symlink in any part of the path, so
//! nothing the agent left there leads to another file. Only a regular file is read, up to a
//! size limit; a pipe does not block the daemon.
//!
//! `root` is a directory the daemon made and the agent cannot replace; `rel` is a path below it.

use rustix::fs::{AtFlags, CWD, Dir, FileType, Mode, OFlags};
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::OwnedFd;
use std::path::{Component, Path};

/// The most [`read`] and [`read_to_string`] take.
pub const MAX_BYTES: u64 = 4 * 1024 * 1024;
/// The most entries [`list`] takes.
const MAX_ENTRIES: usize = 10_000;

const DIRECTORY: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);

fn refused(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, format!("refused: {why}"))
}

/// The names of `rel`: no `..`, not absolute.
fn names(rel: &Path) -> io::Result<Vec<&OsStr>> {
    rel.components()
        .filter(|c| *c != Component::CurDir)
        .map(|c| match c {
            Component::Normal(n) => Ok(n),
            _ => Err(refused("a path that leaves its directory")),
        })
        .collect()
}

/// The directory `dirs` below `root`, one part at a time.
fn walk(root: &Path, dirs: &[&OsStr]) -> io::Result<OwnedFd> {
    let mut at = rustix::fs::openat(CWD, root, DIRECTORY, Mode::empty())?;
    for name in dirs {
        at = rustix::fs::openat(&at, *name, DIRECTORY, Mode::empty())?;
    }
    Ok(at)
}

/// The directory that holds `rel`, and its name there.
fn parent<'a>(root: &Path, rel: &'a Path) -> io::Result<(OwnedFd, &'a OsStr)> {
    let names = names(rel)?;
    let (name, dirs) = names.split_last().ok_or_else(|| refused("no file name"))?;
    Ok((walk(root, dirs)?, name))
}

/// Open the regular file `rel` for reading.
pub fn open(root: &Path, rel: impl AsRef<Path>) -> io::Result<File> {
    let (dir, name) = parent(root, rel.as_ref())?;
    // `NONBLOCK`: opening a pipe must not wait for a writer.
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let file = File::from(rustix::fs::openat(&dir, name, flags, Mode::empty())?);
    if !file.metadata()?.is_file() {
        return Err(refused("not a regular file"));
    }
    Ok(file)
}

/// The bytes of `rel`, at most [`MAX_BYTES`].
pub fn read(root: &Path, rel: impl AsRef<Path>) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    open(root, rel)?.take(MAX_BYTES + 1).read_to_end(&mut out)?;
    if out.len() as u64 > MAX_BYTES {
        return Err(refused("the file is too large"));
    }
    Ok(out)
}

pub fn read_to_string(root: &Path, rel: impl AsRef<Path>) -> io::Result<String> {
    String::from_utf8(read(root, rel)?).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// The names in the directory `rel` and what each is, a symlink as a symlink.
pub fn list(root: &Path, rel: impl AsRef<Path>) -> io::Result<Vec<(String, FileType)>> {
    let dir = walk(root, &names(rel.as_ref())?)?;
    let mut out = Vec::new();
    for entry in Dir::read_from(&dir)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().to_str() else {
            continue;
        };
        if name == "." || name == ".." {
            continue;
        }
        if out.len() == MAX_ENTRIES {
            return Err(refused("too many files"));
        }
        let stat = rustix::fs::statat(&dir, name, AtFlags::SYMLINK_NOFOLLOW)?;
        out.push((name.to_owned(), FileType::from_raw_mode(stat.st_mode)));
    }
    Ok(out)
}

/// Replace `rel` by a new file with `bytes`, written whole and renamed. A symlink in its place,
/// or in the place of the temporary file, is replaced, never written through.
pub fn write(root: &Path, rel: impl AsRef<Path>, bytes: &[u8]) -> io::Result<()> {
    let (dir, name) = parent(root, rel.as_ref())?;
    let mut tmp = name.to_owned();
    tmp.push(".tmp");
    // What is in the way goes; a directory stays and the open below fails.
    let _ = rustix::fs::unlinkat(&dir, &tmp, AtFlags::empty());
    let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mode = Mode::RUSR | Mode::WUSR | Mode::RGRP | Mode::ROTH;
    File::from(rustix::fs::openat(&dir, &tmp, flags, mode)?).write_all(bytes)?;
    rustix::fs::renameat(&dir, &tmp, &dir, name)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn sys61_reads_and_writes_stay_below_the_root() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path().join("root");
        std::fs::create_dir_all(root.join("a")).unwrap();
        std::fs::write(t.path().join("out"), "secret").unwrap();
        std::fs::write(root.join("a/f"), "ok").unwrap();
        assert_eq!(read_to_string(&root, "a/./f").unwrap(), "ok");

        symlink(t.path().join("out"), root.join("link")).unwrap();
        symlink(t.path(), root.join("up")).unwrap();
        let absolute = t.path().join("out");
        for rel in ["link", "up/out", "../out", absolute.to_str().unwrap()] {
            assert!(read(&root, rel).is_err(), "{rel}");
        }
        assert!(list(&root, "up").is_err());
        assert!(write(&root, "up/out", b"x").is_err());
        write(&root, "link", b"new").unwrap();
        assert_eq!(std::fs::read(t.path().join("out")).unwrap(), b"secret");
        assert_eq!(read(&root, "link").unwrap(), b"new");
    }

    #[test]
    fn sys61_a_file_over_the_limit_or_a_directory_is_not_read() {
        let t = tempfile::tempdir().unwrap();
        let big = File::create(t.path().join("big")).unwrap();
        big.set_len(MAX_BYTES + 1).unwrap();
        assert!(read(t.path(), "big").is_err());
        std::fs::create_dir(t.path().join("d")).unwrap();
        assert!(read(t.path(), "d").is_err());
    }
}

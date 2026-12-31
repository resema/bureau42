//! Bug #380: what a cargo test starts must end with that test, also when the test binary is
//! killed and runs no `Drop`. `b42 up` hands the test's pid on to the panes of its server, and
//! `b42 supervise` stops when that process is gone. Outside a cargo test there is no such pid.

use std::path::{Path, PathBuf};

/// The pid of the test binary, for the processes that are not its own children.
pub const VAR: &str = "B42_TEST_PARENT";

/// The test binary this process works for: the one named in [`VAR`], else the parent process
/// if that is one.
pub fn find() -> Option<u32> {
    std::env::var(VAR)
        .ok()
        .and_then(|v| v.parse().ok())
        .or_else(|| Some(std::os::unix::process::parent_id()).filter(|&pid| runs(pid)))
}

/// Whether `pid` is still a running test binary. A zombie is not, and neither is another
/// program that got the pid since.
pub fn runs(pid: u32) -> bool {
    executable(pid).is_some_and(|path| is_test_binary(&path))
}

/// ASSUMPTION: cargo names a test binary `<name>-<16 hex digits>` and builds it into a
/// folder `deps` or, from newer versions, `out`; nothing that runs `b42` for real is like that.
fn is_test_binary(path: &Path) -> bool {
    let in_build_folder = path
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|dir| dir == "deps" || dir == "out");
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    // Linux marks a binary that was built again while it runs.
    let name = name.strip_suffix(" (deleted)").unwrap_or(name);
    in_build_folder
        && name.rsplit_once('-').is_some_and(|(_, hash)| {
            hash.len() == 16 && hash.chars().all(|c| c.is_ascii_hexdigit())
        })
}

#[cfg(target_os = "linux")]
fn executable(pid: u32) -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/exe")).ok()
}

/// Without `/proc`: `ps` gives the path on macOS.
#[cfg(not(target_os = "linux"))]
fn executable(pid: u32) -> Option<PathBuf> {
    let out = std::process::Command::new("ps")
        .args(["-o", "comm=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    let path = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (!path.is_empty()).then(|| path.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_binary_that_cargo_built_for_a_test_is_a_test_binary() {
        for test in [
            "/x/target/debug/deps/f141-0123456789abcdef",
            "/x/target/debug/build/b42/74ca3fcab7a73ab8/out/f141-74ca3fcab7a73ab8",
            "/x/target/debug/deps/f141-0123456789abcdef (deleted)",
        ] {
            assert!(is_test_binary(Path::new(test)), "{test}");
        }
        for other in [
            "/x/target/debug/b42",
            "/x/releases/0123456789abcdef/b42",
            "/x/out/b42",
            "/bin/zsh",
        ] {
            assert!(!is_test_binary(Path::new(other)), "{other}");
        }
        assert!(runs(std::process::id()));
    }
}

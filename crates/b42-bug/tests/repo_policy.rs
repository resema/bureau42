//! This repository's own `bureau42.toml` (G5.B5), read by the real parser.

use b42_bug::policy::Policy;
use globset::Glob;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Globs of `ask` whose files are not there yet: G5.B2 (deploy), the fix for git on the host
/// (`b42-confined`, `trusted.rs`), and kinds of file that must ask when they first appear.
const NOT_YET: &[&str] = &[
    ".cargo/**",
    "crates/b42-confined/**",
    "crates/b42-runner/src/trusted.rs",
    "crates/b42/src/deploy*",
    "crates/b42/src/release*",
    "crates/b42/src/supervise*",
    "crates/b42-wire/src/deploy*",
    "crates/b42-store/src/hold.rs",
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn files() -> Vec<String> {
    let out = Command::new("git")
        .current_dir(root())
        .args(["ls-files", "--cached", "--others", "--exclude-standard"])
        .output()
        .expect("git ls-files");
    assert!(out.status.success());
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(String::from)
        .collect()
}

#[test]
fn sys62_the_repositorys_own_policy_parses_and_every_glob_matches() {
    let toml = std::fs::read_to_string(root().join("bureau42.toml")).unwrap();
    let p = Policy::from_toml(Some(&toml)).unwrap();
    assert_eq!(p.checks, ["rust"]);
    assert_eq!(p.story_cap, 2);
    assert!(p.never.is_empty());
    let files = files();
    for glob in p.ask.iter().chain(&p.test_paths) {
        let m = Glob::new(glob).unwrap().compile_matcher();
        let found = files.iter().any(|f| m.is_match(f));
        // A glob whose files arrived leaves the list.
        assert_eq!(found, !NOT_YET.contains(&glob.as_str()), "{glob}");
    }
    for g in NOT_YET {
        assert!(p.ask.iter().any(|a| a == g), "{g} is not in `ask`");
    }
    for path in [
        ".github/workflows/ci.yml",
        "AGENTS.md",
        "bureau42.toml",
        "crates/b42-store/migrations/0001_initial.sql",
        "crates/b42-queue/src/engine.rs",
        "Cargo.toml",
        "crates/b42/Cargo.toml",
    ] {
        assert!(p.is_ask_path(path), "{path}");
    }
    assert!(!p.is_ask_path("crates/b42-board/src/plan.rs"));
}

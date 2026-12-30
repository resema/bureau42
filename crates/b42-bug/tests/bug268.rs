//! Bug #268: the Test step of a story cannot start a new crate. It refuses the
//! crate's manifest, and `crates/<name>/` without one breaks the workspace.

use b42_bug::policy::{Policy, check_story_test_commit};
use b42_bug::ports::CommitInfo;
use std::collections::BTreeMap;

/// A commit that only adds new files, each with these lines.
fn commit(files: &[(&str, &str)]) -> CommitInfo {
    CommitInfo {
        sha: "c1".into(),
        message: "Test".into(),
        files: files.iter().map(|(f, _)| f.to_string()).collect(),
        added: files
            .iter()
            .map(|(f, text)| (f.to_string(), text.lines().map(String::from).collect()))
            .collect(),
        removed: BTreeMap::new(),
        parents: vec![],
    }
}

/// ASSUMPTION: the Test step itself adds the manifest; the issue leaves open
/// that the lane adds it before Test instead.
#[test]
fn bug268_the_test_step_may_add_the_minimal_manifest_of_a_new_crate() {
    // The keys of this repository's `bureau42.toml` that the check reads.
    let policy =
        Policy::from_toml(Some("tests = [\"crates/*/tests/**\"]\nstubs = \"todo!()\"")).unwrap();
    let manifest = "[package]\n\
                    name = \"b42-auto\"\n\
                    version.workspace = true\n\
                    edition.workspace = true\n\
                    license.workspace = true\n\
                    publish.workspace = true\n";
    let test_commit = commit(&[
        ("crates/b42-auto/Cargo.toml", manifest),
        (
            "crates/b42-auto/src/lib.rs",
            "pub fn switch() {\n    todo!()\n}\n",
        ),
        (
            "crates/b42-auto/tests/switch.rs",
            "#[test]\nfn switches() {\n    b42_auto::switch();\n}\n",
        ),
    ]);

    let red = check_story_test_commit(&policy, &[test_commit])
        .expect("a Test commit that starts a crate is accepted");

    assert_eq!(red.files, ["crates/b42-auto/tests/switch.rs"]);
}

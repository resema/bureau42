//! Story `name-check` of feature #230: only the adapters and the registry name an adapter
//! crate in shipped code, and every adapter crate runs the adapter contract.
//!
//! Adapter crates are the directories `crates/b42-agent-<name>`. Shipped code is `src/` and
//! the dependency tables of `Cargo.toml`, dev-dependencies left out.

use std::path::{Path, PathBuf};

/// The one crate besides the adapters that may name an adapter.
const REGISTRY: &str = "b42-agents";

/// Every file under `dir`, none when there is no such directory.
fn files(dir: &Path) -> Vec<PathBuf> {
    if !dir.is_dir() {
        return Vec::new();
    }
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files(&path));
        } else {
            found.push(path);
        }
    }
    found.sort();
    found
}

/// The names of the crates of the tree at `root`.
fn crates(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(root.join("crates"))
        .unwrap()
        .map(|e| e.unwrap())
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn is_adapter(krate: &str) -> bool {
    krate.starts_with("b42-agent-")
}

/// The lines of a manifest that belong to a dependency table other than dev-dependencies,
/// with their line numbers.
fn shipped_dependency_lines(manifest: &str) -> Vec<(usize, &str)> {
    let mut shipped = false;
    let mut lines = Vec::new();
    for (n, line) in manifest.lines().enumerate() {
        if line.trim_start().starts_with('[') {
            shipped = line.contains("dependencies") && !line.contains("dev-dependencies");
        }
        if shipped {
            lines.push((n + 1, line));
        }
    }
    lines
}

/// `file:line: crate` for each place in shipped code that names an adapter crate and may not.
fn namings(root: &Path) -> Vec<String> {
    let all = crates(root);
    let adapters: Vec<&String> = all.iter().filter(|c| is_adapter(c)).collect();
    let mut found = Vec::new();
    let mut check = |file: &Path, n: usize, line: &str| {
        for adapter in &adapters {
            if line.contains(adapter.as_str()) || line.contains(&adapter.replace('-', "_")) {
                let file = file.strip_prefix(root).unwrap().display();
                found.push(format!("{file}:{n}: {adapter}"));
            }
        }
    };
    for krate in all.iter().filter(|c| *c != REGISTRY && !is_adapter(c)) {
        let dir = root.join("crates").join(krate);
        let path = dir.join("Cargo.toml");
        let manifest = std::fs::read_to_string(&path).unwrap();
        for (n, line) in shipped_dependency_lines(&manifest) {
            check(&path, n, line);
        }
        for path in files(&dir.join("src")) {
            let bytes = std::fs::read(&path).unwrap();
            for (n, line) in String::from_utf8_lossy(&bytes).lines().enumerate() {
                check(&path, n + 1, line);
            }
        }
    }
    found
}

/// The adapter crates of the tree at `root` that no test runs the adapter contract for.
fn without_contract_test(root: &Path) -> Vec<String> {
    crates(root)
        .into_iter()
        .filter(|c| is_adapter(c))
        .filter(|c| {
            !files(&root.join("crates").join(c).join("tests"))
                .iter()
                .filter(|f| f.extension().is_some_and(|e| e == "rs"))
                .any(|f| {
                    std::fs::read_to_string(f)
                        .unwrap()
                        .contains("assert_adapter(")
                })
        })
        .collect()
}

/// A made-up tree in the temporary directory, removed when dropped.
struct Tree(PathBuf);

impl Tree {
    fn new(name: &str, contents: &[(&str, &str)]) -> Tree {
        let root = std::env::temp_dir().join(format!("b42-names-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (file, text) in contents {
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Tree(root)
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_lock_in_check_names_file_and_crate_and_passes_on_the_workspace() {
    // A line in `crates/b42` that names an adapter: file and crate are named.
    let tree = Tree::new(
        "line",
        &[
            ("crates/b42-agent-claude/Cargo.toml", "[package]\n"),
            ("crates/b42/Cargo.toml", "[package]\nname = \"b42\"\n"),
            (
                "crates/b42/src/main.rs",
                "fn main() {\n    b42_agent_claude::run();\n}\n",
            ),
        ],
    );
    assert_eq!(
        namings(&tree.0),
        ["crates/b42/src/main.rs:2: b42-agent-claude"]
    );

    // Comments and every dependency table but dev-dependencies count. The registry, the
    // adapters, tests, `b42-agent` and an image called `b42-agent-rust` do not.
    let tree = Tree::new(
        "tables",
        &[
            (
                "crates/b42-agent-claude/Cargo.toml",
                "[package]\nname = \"b42-agent-claude\"\n",
            ),
            (
                "crates/b42-agent-codex/Cargo.toml",
                "[dependencies]\nb42-agent-claude.workspace = true\n",
            ),
            (
                "crates/b42-agent-codex/src/lib.rs",
                "use b42_agent_claude::X;\n",
            ),
            (
                "crates/b42-agents/Cargo.toml",
                "[dependencies]\nb42-agent-claude.workspace = true\n",
            ),
            ("crates/b42-agents/src/lib.rs", "use b42_agent_claude::X;\n"),
            ("crates/b42-agent/Cargo.toml", "[package]\n"),
            (
                "crates/x/Cargo.toml",
                "[dependencies]\n\
                 b42-agent.workspace = true\n\
                 b42-agent-codex.workspace = true\n\
                 [build-dependencies]\n\
                 b42-agent-claude.workspace = true\n\
                 [target.'cfg(unix)'.dependencies]\n\
                 other = { package = \"b42-agent-claude\" }\n\
                 [dependencies.b42-agent-codex]\n\
                 workspace = true\n\
                 [dev-dependencies]\n\
                 b42-agent-claude.workspace = true\n\
                 [target.'cfg(unix)'.dev-dependencies]\n\
                 b42-agent-codex.workspace = true\n",
            ),
            (
                "crates/x/src/deep/mod.rs",
                "use b42_agent::Usage;\n\
                 // like b42-agent-codex\n\
                 const IMAGE: &str = \"b42-agent-rust:dev\";\n",
            ),
            ("crates/x/tests/t.rs", "use b42_agent_claude::X;\n"),
        ],
    );
    assert_eq!(
        namings(&tree.0),
        [
            "crates/x/Cargo.toml:3: b42-agent-codex",
            "crates/x/Cargo.toml:5: b42-agent-claude",
            "crates/x/Cargo.toml:7: b42-agent-claude",
            "crates/x/Cargo.toml:8: b42-agent-codex",
            "crates/x/src/deep/mod.rs:2: b42-agent-codex",
        ]
    );

    // An adapter crate without a contract test is named.
    let tree = Tree::new(
        "contract",
        &[
            (
                "crates/b42-agent-claude/tests/contract.rs",
                "fn t() { assert_adapter(&A, &f); }\n",
            ),
            ("crates/b42-agent-codex/tests/other.rs", "fn t() {}\n"),
            ("crates/b42-agent-kimi/src/lib.rs", ""),
            ("crates/b42-agent/src/lib.rs", ""),
        ],
    );
    assert_eq!(
        without_contract_test(&tree.0),
        ["b42-agent-codex", "b42-agent-kimi"]
    );

    // The workspace passes both.
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .unwrap();
    assert!(crates(root).iter().any(|c| is_adapter(c)));
    let untested = without_contract_test(root);
    assert!(
        untested.is_empty(),
        "adapter crates without a contract test: {untested:#?}"
    );
    let named = namings(root);
    assert!(
        named.is_empty(),
        "only adapters and {REGISTRY} may name an adapter crate: {named:#?}"
    );
}

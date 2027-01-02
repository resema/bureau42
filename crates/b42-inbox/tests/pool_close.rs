//! Bug #440: `Pool::close` waits for every connection to come back, so a test that still
//! holds one from `pool.acquire()` can wait for ever. sqlx 0.8.6 returns only when it
//! happens to close an idle connection first, which is why the hang comes and goes. This
//! reads the sources of `crates/*/tests/**` instead of racing the pool.

use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The source without comments and the contents of literals, so that every brace and
/// semicolon left is code. Line breaks stay.
fn code(src: &str) -> String {
    let mut out = String::new();
    let mut rest = src;
    while let Some(c) = rest.chars().next() {
        let raw = rest.strip_prefix('r').and_then(|r| {
            let hashes = r.len() - r.trim_start_matches('#').len();
            r[hashes..].starts_with('"').then_some(hashes)
        });
        let len = if rest.starts_with("//") {
            rest.find('\n').unwrap_or(rest.len())
        } else if let Some(hashes) = raw {
            let end = format!("\"{}", "#".repeat(hashes));
            let body = hashes + 2;
            body + rest[body..].find(&end).unwrap() + end.len()
        } else if c == '"' {
            let mut escaped = false;
            let close = rest[1..].find(|c| {
                let closes = c == '"' && !escaped;
                escaped = c == '\\' && !escaped;
                closes
            });
            close.unwrap() + 2
        } else if let Some(lit) = ["'{'", "'}'", "';'", "'\"'"]
            .iter()
            .find(|l| rest.starts_with(**l))
        {
            lit.len()
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
            continue;
        };
        out.extend(rest[..len].chars().filter(|c| *c == '\n'));
        rest = &rest[len..];
    }
    out
}

/// The lines that close a pool (`pool.close()`, or `drop()` of a test database) while a
/// connection bound by `let` from `pool.acquire()` is still in scope.
fn held_across_close(src: &str) -> Vec<usize> {
    let mut held: Vec<(String, usize)> = Vec::new();
    let mut found = Vec::new();
    let (mut depth, mut line, mut statement) = (0usize, 1, String::new());
    for c in code(src).chars() {
        match c {
            '{' | '}' | ';' => {
                if let Some((name, value)) = statement
                    .strip_prefix("let")
                    .and_then(|s| s.split_once('='))
                    && let Some((_, after)) = value.split_once("pool.acquire().await")
                    // Anything else after it uses up a temporary within the statement.
                    && (["", "?", ".unwrap()"].contains(&after) || after.starts_with(".expect("))
                {
                    let name = name.strip_prefix("mut").unwrap_or(name);
                    held.push((name.to_owned(), depth));
                }
                // Dropped, or detached: the pool no longer waits for a detached connection.
                held.retain(|(name, _)| {
                    statement != format!("drop({name})")
                        && !statement.contains(&format!("{name}.detach()"))
                });
                let closes = statement.ends_with("pool.close().await")
                    || statement.ends_with(".drop().await");
                if closes && !held.is_empty() {
                    found.push(line);
                }
                if c == '{' {
                    depth += 1;
                } else if c == '}' {
                    depth = depth.saturating_sub(1);
                    held.retain(|(_, at)| *at <= depth);
                }
                statement.clear();
            }
            '\n' => line += 1,
            c if c.is_whitespace() => {}
            c => statement.push(c),
        }
    }
    found
}

#[test]
fn bug440_no_test_closes_a_pool_while_it_holds_a_connection() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    for entry in std::fs::read_dir(crates).unwrap() {
        let tests = entry.unwrap().path().join("tests");
        if tests.is_dir() {
            rust_files(&tests, &mut files);
        }
    }
    files.sort();

    let mut hangs = Vec::new();
    for file in files {
        let src = std::fs::read_to_string(&file).unwrap();
        for line in held_across_close(&src) {
            let name = file.strip_prefix(crates).unwrap().display();
            hangs.push(format!("crates/{name}:{line}"));
        }
    }
    assert!(
        hangs.is_empty(),
        "drop the connection before the pool is closed:\n{}",
        hangs.join("\n")
    );
}

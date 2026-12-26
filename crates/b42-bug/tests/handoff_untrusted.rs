//! SYS-61: the handoff is a file of the agent's clone: the host reads nothing outside it.

use b42_bug::handoff::read;
use std::os::unix::fs::symlink;
use std::path::PathBuf;

const OUTSIDE: &str =
    "## State\nMARKER\n\n## Assumptions\nnone\n\n## Owner answers\nnone\n\n## Next\ny\n";

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("b42-bug-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("outside")).unwrap();
    std::fs::create_dir_all(d.join("clone/docs")).unwrap();
    std::fs::write(d.join("outside/h.md"), OUTSIDE).unwrap();
    d
}

fn refused(root: &std::path::Path, path: &str) {
    let res = read(&root.join("clone"), &[], path);
    assert!(res.is_err(), "{res:?}");
    assert!(!res.unwrap_err().contains("MARKER"));
}

#[test]
fn sys61_a_symlinked_handoff_is_not_read() {
    let root = tmp("link");
    symlink(root.join("outside/h.md"), root.join("clone/docs/h.md")).unwrap();
    refused(&root, "docs/h.md");
}

#[test]
fn sys61_a_handoff_in_a_symlinked_folder_is_not_read() {
    let root = tmp("parent");
    symlink(root.join("outside"), root.join("clone/docs/sub")).unwrap();
    refused(&root, "docs/sub/h.md");
    // Relative, and out of the clone by the path itself.
    symlink("../../outside", root.join("clone/docs/rel")).unwrap();
    refused(&root, "docs/rel/h.md");
    refused(&root, "../outside/h.md");
}

#[test]
fn sys61_a_pipe_in_place_of_the_handoff_does_not_block() {
    let root = tmp("fifo");
    let made = std::process::Command::new("mkfifo")
        .arg(root.join("clone/docs/h.md"))
        .status()
        .unwrap();
    assert!(made.success());
    let (tx, rx) = std::sync::mpsc::channel();
    let clone = root.join("clone");
    std::thread::spawn(move || tx.send(read(&clone, &[], "docs/h.md")));
    let res = rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("the read blocked");
    assert!(res.is_err());
}

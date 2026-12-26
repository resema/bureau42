//! SYS-61: agents write what reaches `main`: a symlink there leads the host nowhere.

use b42::git::Remote;
use std::path::Path;
use std::process::Command;

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@localhost"])
        .args(args)
        .status()
        .unwrap()
        .success();
    assert!(ok, "git {args:?}");
}

#[test]
fn sys61_append_to_main_does_not_follow_a_symlink_out_of_its_clone() {
    let t = tempfile::tempdir().unwrap();
    let outside = t.path().join("outside");
    std::fs::write(&outside, "def render(\n").unwrap();
    let work = t.path().join("work");
    std::fs::create_dir(&work).unwrap();
    git(&work, &["init", "-q", "-b", "main"]);
    std::os::unix::fs::symlink(&outside, work.join("app.py")).unwrap();
    git(&work, &["add", "-A"]);
    git(&work, &["commit", "-qm", "c"]);
    git(t.path(), &["clone", "-q", "--bare", "work", "bare.git"]);
    let mut remote = Remote::new(t.path().join("bare.git").display().to_string());
    for who in ["AUTHOR", "COMMITTER"] {
        remote.env.push((format!("GIT_{who}_NAME"), "t".into()));
        remote
            .env
            .push((format!("GIT_{who}_EMAIL"), "t@localhost".into()));
    }
    let res = remote.append_to_main("app.py", "def render(", "x\n", "m");
    assert!(res.is_err(), "{res:?}");
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "def render(\n");
}

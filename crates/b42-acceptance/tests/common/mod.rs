//! How a scenario drives the built `b42`.

#![allow(dead_code)]

use std::path::PathBuf;
use std::process::{Command, Output};

/// The `b42` of this build: in the profile folder above the test binary. Cargo builds it for
/// `cargo test --workspace` and `cargo nextest run --workspace`, not for this package alone
/// (`cargo build -p b42` then).
fn binary() -> PathBuf {
    let exe = std::env::current_exe().expect("the path of the test binary");
    let name = format!("b42{}", std::env::consts::EXE_SUFFIX);
    exe.ancestors()
        .map(|dir| dir.join(&name))
        .find(|path| path.is_file())
        .unwrap_or_else(|| panic!("no b42 above {exe:?}: run `cargo build -p b42`"))
}

/// `b42 <args>` against the test database `url`, with `home` as `B42_HOME`. It never sees the
/// live database, its Keychain item or the owner's `B42_HOME`.
pub fn b42(args: &[&str], url: &str, home: &std::path::Path) -> Output {
    Command::new(binary())
        .args(args)
        .env("B42_DATABASE_URL", url)
        .env("B42_DB_KEYCHAIN_ITEM", "bureau42-test-absent")
        .env("B42_HOME", home)
        .env_remove("B42_CONFIG")
        .output()
        .expect("b42 runs")
}

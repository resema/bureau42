//! Rebuild this crate when a migration changes. `sqlx::migrate!` embeds the
//! migrations at compile time, and cargo does not watch that folder by itself:
//! without this, a build after a pull could ship an old migration list.
fn main() {
    println!("cargo:rerun-if-changed=migrations");
}

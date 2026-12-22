//! The variables of the owner's herdr never reach the instance's herdr, even
//! when this process runs inside it. Its own test binary: it sets variables.

mod common;

use common::*;

#[test]
fn inherited_herdr_variables_do_not_reach_the_herdr_process() {
    // SAFETY: the only test of this binary, so no other thread reads the environment.
    unsafe {
        std::env::set_var("HERDR_SOCKET_PATH", "/owner/herdr.sock");
        std::env::set_var("HERDR_PANE_ID", "w9:p9");
    }
    let root = tmp("env");
    let f = fake(&root, WORKSPACES, PANES, true);
    f.herdr.run(&["workspace", "list"]).unwrap();
    let calls = f.calls();
    assert_eq!(calls.len(), 1);
    assert!(calls[0].contains("SOCK=unset PANE=unset"), "{}", calls[0]);
    assert!(calls[0].contains(&format!("XDG={}", f.herdr.dir().display())));
}

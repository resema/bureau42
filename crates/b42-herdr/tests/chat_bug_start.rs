//! Feature #188, story chat-command (SYS-86): the plan chat is told
//! `b42 bug start <issue>`, as one of the commands that change something.

use b42_herdr::layout;

#[test]
fn f188_the_plan_chat_is_told_b42_bug_start_and_runs_it_only_after_a_yes() {
    let cmd = layout::plan_chat_command();

    let named = cmd
        .find("b42 bug start <issue>")
        .unwrap_or_else(|| panic!("`b42 bug start <issue>` is not named: {cmd}"));
    // The rule closes the list of commands: what it covers is named before it.
    let rule = cmd
        .find("only after the owner says yes")
        .unwrap_or_else(|| panic!("the rule to wait for a yes is missing: {cmd}"));
    assert!(
        named < rule,
        "`b42 bug start` is not among the commands that wait for a yes: {cmd}"
    );
}

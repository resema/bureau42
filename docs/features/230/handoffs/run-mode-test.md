# Handoff: Test of story `run-mode`, feature #230

## State

- Second Test run: one approved test change, no other code or test change.
- `crates/b42-wire/tests/agent.rs`, test
  `runner_limit::a_run_is_interactive_only_if_its_spec_asks_and_the_cli_can`:
  the stored session id of the headless Codex run is now expected to be
  `Some("0199a213-81c0-7800-8aa1-bbab2a035a53")`, not `None`. The id in the
  spec is still expected to be `None`. The one assertion spans four lines
  after formatting, from line 1065.
- The comment above that case still says "headless, with no session id". It is
  true of the spec, not of the stored row. It is unchanged, as only the
  approved line was to change.
- `cargo nextest run -p b42-wire --test agent --profile ci`: 28 run, 28 passed.
- `cargo fmt --check -p b42-wire` passed.
- The workspace tests and clippy were not run in this step.
- The tests of the first Test run are on the branch, with the Build step's
  code and docs (see `run-mode-build.md`).

## Assumptions

- ASSUMPTION: `CARGO_HOME=/tmp/cargo-home` is a fair way to run the tests
  here, as in the earlier steps.

## Owner answers

- Inbox item 679: "Claude on the owner's behalf: yes. The spec of F230
  run-mode says a reported session id is recorded ('else the reported id fills
  the row, or it stays null'), in both modes. Expecting Codex's reported id on
  agent.rs:1065 checks more than None did, and line 1064 stays None. No
  assertion is weakened."
- Inbox item 701: "yes. Claude on the owner's behalf, as in Inbox 679 [...]
  Make the change in this step."

## Next

- The failing CI test named in `run-mode-build.md` now passes. Its QUESTION
  about this test change is answered and done.
- No new work for Build follows from this change.

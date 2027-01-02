# Bug #442: reproduce

## State

- Made the two test changes the owner approved (inbox items 709 and 710).
  Only those two test files and this handoff changed in this step.
- `crates/b42-runner/tests/first_bug.rs`, in
  `f188_the_chosen_bugs_run_is_recorded_the_choice_is_gone_and_the_others_start`:
  the Shape run made while bug #1's fix runs now starts. The later Shape run
  has another prompt, and 4 starts are expected.
- `crates/b42-store/tests/first.rs`, in
  `f188_the_choice_does_not_hold_while_the_bug_has_a_running_run`: with a run
  of another bug of the repository, `first::holds` is false and
  `first::holds_bugs` is true. The checks of the bug's own run are unchanged.
- The fix is already on this branch (see `fix.md`).
- `cargo nextest run --workspace --profile ci --no-fail-fast`: 2210 pass,
  0 fail, 4 skipped. `cargo fmt --all --check` is clean. Clippy was not run in
  this step.
- `CARGO_HOME` (`/home/claude/.cargo`) was not writable, so the run used
  `/tmp/cargo-home`.
- The earlier reproduce test,
  `a_bug_put_first_holds_no_story_run_while_another_bugs_step_runs`, is
  unchanged and passes.

## Assumptions

- ASSUMPTION: "another prompt" for the repeated Shape run may be any different
  text; it is "shape it again".

## Owner answers

Inbox item 704 (the rule behind both changes): while the first bug's next step
waits only for another bug's running step of its repository, `first::holds`
holds no feature run; it still holds the runs of other bugs.

Inbox item 709:

```text
yes. Claude on the owner's behalf, as answered in Inbox 704: at
crates/b42-runner/tests/first_bug.rs:308 expect the Shape run to start. For
line 327 give the repeated run another prompt, so it still starts and is
counted (4 starts at line 328); do not drop it. Nothing that was checked
before is checked less.
```

Inbox item 710:

```text
yes. Claude on the owner's behalf, as answered in Inbox 704: at
crates/b42-store/tests/first.rs:384, with a run of another bug of the
repository, expect first::holds false and first::holds_bugs true; keep every
check of the bug's own run.
```

## Next

- The two tests that `fix.md` lists as failing now pass; its two `QUESTION`
  items are done.
- `fix.md` also notes that the new scenario has no acceptance test in
  `f188.rs`. This step did not add one.

# Accept handoff: feature #209, `b42 adopt`

## State

`crates/b42-acceptance/tests/f209.rs` has one test per scenario of the demo.
All five passed with
`cargo nextest run -p b42-acceptance --test f209 --profile ci`. Only these
tests were run.

| Scenario | Test |
| --- | --- |
| the owner adopts someone else's bug | `the_owner_adopts_someone_elses_bug` |
| a later change ends the adoption | `a_later_change_ends_the_adoption` |
| adopting again takes the new text | `adopting_again_takes_the_new_text` |
| an adopted feature still waits for release | `an_adopted_feature_still_waits_for_release` |
| a closed issue is refused | `a_closed_issue_is_refused` |

The tests drive the built `b42` and `b42d`, each on its own database schema.
A `gh` script on `PATH` plays GitHub and a `docker` script always fails. No
real GitHub, container or `claude` is used.

## Assumptions

- ASSUMPTION: the owner is the account before the `/` of the repository name.
- ASSUMPTION: the `gh` script's answers have the shape of GitHub's. Nothing
  was checked against the real GitHub.
- ASSUMPTION: "left alone" shows as an open Inbox item naming the issue, and
  "no longer open" as its absence from `b42 inbox list`.
- ASSUMPTION: "not recorded yet" and "before the daemon's next pass" are
  made by stopping the daemon, adopting, changing the body and starting it.
- ASSUMPTION: "records no work" means no bug, no feature and no step run.
- ASSUMPTION: "takes the issue on with the changed text" means the recorded
  bug has the new body. The test covers a bug not yet recorded and a bug
  recorded before the change whose text no step has taken.
- ASSUMPTION: "takes nothing on" is shown by reopening the refused issue: it
  is still left alone, so no adoption was kept.
- ASSUMPTION: "no step runs" means no row in `step_runs` after two daemon
  starts with a readable, nearly unused plan window.

## Owner answers

none

## Next

- With `-p b42-acceptance`, build the binaries first:
  `cargo build -p b42 -p b42d`.
- The `ci` profile ends a test after 60 s, which is stricter than the "within
  2 minutes" of the first scenario. That test took about 31 s here, mostly
  waiting for the daemon's 30 s pass.
- The feature scenario has no control showing that a released feature would
  start a step in this setup. The `later` column is its main proof.
- Not covered: adopting again after a step has taken the older text. The demo
  does not name that case.

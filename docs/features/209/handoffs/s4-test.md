# Handoff: Test 209/s4

## State

- New tests: `crates/b42/tests/adopt.rs`, 20 tests. All 20 fail today, each
  because `b42 adopt` is an unrecognized subcommand. No stub was needed and no
  existing file was changed. Clippy on the test is clean.
- Only the new test binary was run. No other code changed.
- The five scenarios of `feature.md`: `f209_the_owner_adopts_someone_elses_bug`,
  `f209_a_later_change_ends_the_adoption`,
  `f209_adopting_again_takes_the_new_text`,
  `f209_an_adopted_feature_still_waits_for_release` and
  `f209_a_closed_issue_is_refused`.
- The other tests cover the further refusals, the choice of repository,
  `changed_at`, which recorded work gets the new text, one transaction, the
  printed text and the missing labels.
- `b42` does not depend on `b42-wire`, so the daemon's intake is not run. The
  helper `World::intake` does the same for one issue: `b42_gh::issue::read`,
  `b42_bug::adoption::accepted`, then `insert_new` of the lane.
- No new test in `crates/b42-store/tests/adoptions.rs`. New store functions,
  if any, are tested through the command.
- No test for "the plan chat's start command stays silent": it holds today.

## Assumptions

- ASSUMPTION: `gh` is found on the `PATH`. The issue is read with
  `b42_gh::issue::read`, and the command makes no other `gh` call that must
  succeed. It writes nothing to GitHub.
- ASSUMPTION: the printed text and the messages of a success are on stdout. A
  refusal may use stdout or stderr. Its exit code is only checked as not zero.
- ASSUMPTION: a refusal says why with these words: `closed`; `pull request`
  (any case); GitHub's `502` or `404` for a failed read; `complete` or
  `history` for a cut-off history; the name given to `--repo` for an
  unregistered one; `--repo` when several are registered; `--repo` or `regist`
  when none is.
- ASSUMPTION: "keeps its older text" is one output line that holds `keep` and
  `text`. No line of a success without such work holds both.
- ASSUMPTION: "neither label" is one line that holds `bug` and `feature`. No
  line holds both when the issue has one of them.
- ASSUMPTION: an escape names the code point in hex, in either case, as in
  `\u{202e}` or `\u{1b}`. A CR before a line feed may stay or be dropped. A
  lone CR is not a line break.
- ASSUMPTION: a bug whose state is not `recorded`, or a feature whose state is
  not `idea`, has had its text taken for the message, also without a mark.
- ASSUMPTION: an item the owner answered `ok` keeps that answer; adopting only
  forgets that they were told.

## Owner answers

none

## Next

- Add the subcommand `adopt` to `main.rs` and the module `adopt` in the lib.
  `b42-gh`, `b42-store`, `b42-bug` and `sqlx` are already dependencies.
- `adoptions::save`, `close_left_alone` and `forget_left_alone` take a
  connection, so all writes fit one transaction. Pass `owner` to the close.
- `f209_a_text_taken_while_adopting_is_not_replaced` holds the row lock for
  three seconds. A check read before the `update` fails it.
- `f209_a_failed_write_leaves_nothing_of_the_adoption` makes the close of the
  item fail with a trigger and expects the error text in the output.
- `changed_at` is the largest `at` of `read.changes`, else `created_at`.

# Fix #183: only the owner's issues, and no fork pull requests

## State

- Issues: `open_issues` (`crates/b42-wire/src/github.rs`) drops an issue
  whose author is not the owner part of `owner/name`. This covers the bug
  lane, the feature intake, Accept and the monitor.
- Body edits: for each remaining issue a GraphQL query reads its
  `userContentEdits`, `lastEditedAt`, `editor` and `LABELED_EVENT` times.
  The issue is skipped when another account edited the body at or after the
  latest setting of the label. A later edit by the owner does not undo this;
  removing the label and setting it again does. A failed query fails the
  whole listing, and the next pass tries again.
- Inbox: a skipped issue raises one `exception` item (option `ok`) per issue
  and reason. It holds the link and the author, never the issue's text.
- Forks: decision sync and the merge queue compare `head.repo.full_name` with
  `base.repo.full_name`. A null `head.repo` (deleted fork) counts as a fork.
  The queue entry of a fork ends `failed`. An answer to a decision item raised
  earlier for a fork is logged and not committed.
- New tests for body edits and the single Inbox item are unit tests at the
  end of `github.rs`. No test file changed.
- The GraphQL query has only run against a fake `gh`, never real GitHub.
- The merge queue ended `Failed: conflict with main`. This step did **not**
  resolve or check that conflict: the clone holds one grafted commit
  (`ced9715`) and no `main`, and `git fetch origin main` failed for lack of
  GitHub credentials. Only this handoff changed now.
- No conflict markers are in the tracked files.
- On `ced9715`: `cargo nextest run --workspace --profile ci` ran 1130 tests,
  1129 passed, 1 failed, 1 skipped. The three `outsiders` tests passed.
- The failure was `f141 the_observer_shows_that_it_is_alive`. Its lines came
  60 s apart, but their printed times were 18:25, 18:27 and 18:30. Run alone
  right after, it passed.
- `cargo fmt --all -- --check` and
  `cargo clippy --workspace --all-targets -- -D warnings` pass.

## Assumptions

- ASSUMPTION: the observer test failed because the machine's wall clock jumped
  during the run. This was inferred from the printed times, not measured.
- ASSUMPTION: bureau42 runs as the account that owns `owner/name`. In a
  repository owned by an organisation every issue would be skipped.
- ASSUMPTION: GitHub's GraphQL schema has the fields named above, records
  body edits in `userContentEdits`, and records a `LabeledEvent` for a label
  set when the issue is created. Without such an event every edit by another
  account counts.
- ASSUMPTION: GitHub always sends `user`, `node_id` and `head.repo`. Where a
  field is missing altogether the check is skipped, because older test
  fixtures leave them out and test files may not change. A strict version
  needs those fixtures updated.
- ASSUMPTION: only the body is checked for edits. A title renamed by a
  collaborator is still read.

## Owner answers

none

## Next

- Before queueing again, merge the latest `main` into `bug/183` from a clone
  that has it, or give this step a clone with `main` and its history. If the
  conflict is still there, queueing as is will fail the same way.
- Before the repository goes public, try the query on one real issue: edit
  its body from a second account after setting the label, and see that it is
  skipped.
- Bugs and features already recorded before this fix keep running, outsiders'
  too. Check the board once and drop any that are not the owner's.
- An issue skipped for a body edit also leaves `open_bugs`, so the monitor and
  Accept treat it like a closed issue.
- One query per labelled issue per pass is added to the GitHub rate use.

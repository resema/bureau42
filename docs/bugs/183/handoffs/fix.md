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
- After the merge queue ended `Failed: conflict with main`, this step started
  on a branch whose head is `Merge branch 'main' into bug/183`. The fix was
  already there and no code changed now.
- On that head: `cargo nextest run --workspace --profile ci` ran 1130 tests,
  all passed, 1 skipped, the three `outsiders` tests among them.
  `cargo fmt --all -- --check` and
  `cargo clippy --workspace --all-targets -- -D warnings` pass.

## Assumptions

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

- The clone has no local or remote-tracking `main`, so whether the branch now
  merges cleanly with the latest `main` was not checked. Queue it again.
- Before the repository goes public, try the query on one real issue: edit
  its body from a second account after setting the label, and see that it is
  skipped.
- Bugs and features already recorded before this fix keep running, outsiders'
  too. Check the board once and drop any that are not the owner's.
- An issue skipped for a body edit also leaves `open_bugs`, so the monitor and
  Accept treat it like a closed issue.
- One query per labelled issue per pass is added to the GitHub rate use.

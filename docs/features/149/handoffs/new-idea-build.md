# Handoff: Build 149/new-idea

## State

- `b42 feature "<text>" --milestone M<n>` works. `new_idea` in
  `crates/b42/src/feature.rs` checks the milestone and the repository, opens
  the issue, records the feature and puts it into the milestone.
- Without the option the command opens the issue as before.
- `--milestone` with a feature number (`b42 feature 4 --milestone M1`) is
  refused.
- `b42-postgres`, then `cargo nextest run -p b42 --profile ci`: 157 passed.
  The whole workspace was not run (owner's note).
- `cargo fmt --all` was applied. `cargo clippy -p b42 --all-targets` with
  `-D warnings` is clean.

## Assumptions

- ASSUMPTION: with `--milestone`, a repository that is not registered is
  refused before an issue is opened, because the feature cannot be recorded.
- ASSUMPTION: a closed milestone counts as existing, as for
  `b42 milestone add`.
- ASSUMPTION: if intake records the issue first, the command still puts that
  feature into the milestone.
- ASSUMPTION: after a failed write the message also names the issue URL and
  the full `b42 milestone add` command. It says "intake records the feature
  without a milestone" even when only the milestone write failed.
- ASSUMPTION: the test handoff's assumptions hold (signature, `M1` or `1`,
  wording for an unknown milestone).

## Owner answers

- Run only the tests of the crates you change, not the whole workspace, and
  commit the handoff as soon as the build is green.

## Next

- The pane's `i` calls `b42::feature::new_idea(forge, repo, text, milestone)`,
  with `Some((&pool, n))` for a milestone or `None`. It blocks on `gh`.

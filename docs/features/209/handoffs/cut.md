# Handoff: Cut #209

## State

- Revised `docs/features/209/stories.toml` after the owner's note of
  2026-12-28. Same five stories, numbers, links, paths and requirements.
- **The check against feature 179's plan is not done.** The checkout has no
  `docs/features/179/`, and `git fetch origin main` failed for lack of GitHub
  credentials. The order and the 179 rules below rest on the note alone.
- The note names a finding Check left open, but its text was not given to this
  step. It may still be open.
- Fixed a gap found on rereading: the database refuses an Inbox answer that is
  not among the item's options, and no story said `adopted` must be one. `s1`
  now does, also for an item #207 raised without it.
- `s1`, `s3`, `s4` and `s5` now say what must hold after 179.
- ADR-0063, ADR-0064, arc42, requirements and code are unchanged. Nothing was
  run.

## Assumptions

- ASSUMPTION: 179 goes first in every shared file, because its plan is already
  on `main` and 209 is still being cut.
- ASSUMPTION: "undo tick" means the bug lane takes a tick back when it does not
  get through. `s5` states its mark rule by `step_runs` rows, so that it holds
  however the undo is built.
- ASSUMPTION: "inbox answer author" means an answered item records who answered.
  The close by `b42 adopt` is the owner's, the close by intake bureau42's own.
- ASSUMPTION: neither change of 179 alters a decision of ADR-0064, so both ADRs
  stay.
- ASSUMPTION: 179 needs no path beyond those the stories already have.
- ASSUMPTION: #207 is merged before `s3` is built. If it is not, `s3` adds the
  author check and the "told once" Inbox item itself.
- ASSUMPTION: without #207, the owner is the owner part of `owner/name`. This
  does not fit a repository of an organisation.
- ASSUMPTION: the filter sits in `crates/b42-wire/src/github.rs`, as the design
  says, so the `open_features` test in `forge.rs` changes with `s3`.
- ASSUMPTION: `b42d` can hand the GitHub adapter the database from
  `b42-wire/src/lib.rs`, `daemon.rs` or `b42d/src/main.rs`.
- ASSUMPTION: the `gh` output used in the tests of `s2` may be written by hand
  from GitHub's API documentation; nobody has recorded a real answer.
- ASSUMPTION: the migration's mark on older bugs can be tested inside the
  paths of `s1`.
- ASSUMPTION: no new crate dependency is needed, so no `Cargo.toml` changes.

## Owner answers

- Owner, 2026-12-28: fix the finding Check left open; check the stories against
  179's plan; say which feature goes first in each shared file; make sure the
  specs hold after 179's undo tick and inbox answer author; keep ADR-0063 and
  ADR-0064 unless the order changes them.

## Next

Order per shared file (ASSUMPTION, see above):

| Shared file | First | Then in #209 |
| --- | --- | --- |
| `b42-bug/src/lane.rs` | 179 | `s5`, `s3` |
| `b42-bug/src/ports.rs` | 179 | `s3` |
| `b42-bug/src/fakes.rs` | 179 | `s5`, `s3` |
| `b42-bug/src/store.rs` | 179 | `s5` |
| `b42-wire/src/github.rs` | 179 | `s3` |
| `b42-wire/src/lib.rs` | 179 | `s3` |
| `b42d/src/main.rs` | 179 | `s3` |
| `b42/src/main.rs` | 179 | `s4` |
| `b42/src/lib.rs` | 179 | `s4` |
| `b42-store/tests/schema.rs` | 179 | `s1` |

- `after` cannot name another feature. Whoever starts the builds must hold
  `s1` (and so `s5`, `s3`, `s4`) until 179 is merged. `s2` need not wait.
- Before approving, compare the plan with
  `docs/features/179/stories.toml`: shared files missing from the table, paths,
  `changes_tests`, new implementors of `IssueForge`, and what the undo tick and
  the answer author really are.
- Before building `s3`, check that #207 is on the default branch. If it came
  in, it may have changed the test named in `s3`, added tests with fake issues
  that have no author history, filtered the listing behind `open_bugs`, or
  touched files outside the paths of `s3`.
- `s1` adds a migration and `s3` changes `github.rs`. Both are protected paths
  and merge only on the owner's word.
- `s2`: compare the fake answers with one real `gh` answer before trusting
  them.

# Handoff: Cut #209

## State

- Updated `docs/features/209/stories.toml` to the second Design pass. Same five
  stories, numbers, links, paths, requirements and `changes_tests`.
- The specs cite ADR-0065, which replaces ADR-0064; decisions 1 to 7 keep
  their numbers.
- `s1`: its migration also holds the mark of a told issue.
- `s3`: recorded work keeps its stored text when someone else edits the issue,
  the item says so, and there is a test for it.
- `s1`, `s3`, `s4` and `s5` start after features 179, 188 and 201.
- Order of building: `s1` and `s2` side by side, then `s5`, `s3`, `s4`.
- The plans of 179, 188 and 201 are not in this checkout, so the stories were
  not compared with them.
- Nothing was run.

## Assumptions

- ASSUMPTION: 179, 188 and 201 go first in every shared file, also in
  `b42/src/lib.rs` and `b42-store/tests/schema.rs`.
- ASSUMPTION: 188 and 201 are planned and unbuilt, as the Design handoff says.
- ASSUMPTION: what 179, 188 and 201 add needs no path beyond those the stories
  have, for example no further implementor of `IssueForge` elsewhere.
- ASSUMPTION: #207 is still not on the default branch when `s1` and `s3` are
  built. The specs say what to reuse if it is.
- ASSUMPTION: the owner is the owner part of `owner/name`. This does not fit a
  repository of an organisation.
- ASSUMPTION: the "left alone" item has the options `leave` and `adopted`, and
  is not raised again after the owner answers it, until an adoption or an
  accepted intake makes bureau42 forget it.
- ASSUMPTION: 179's `undo-bug` is as an earlier Check finding quotes it: the bug
  lane "carries out an open undo of its bug in place of its tick", and that
  leaves a bug's title, body and text mark alone.
- ASSUMPTION: "inbox answer author" means an answered item records who answered.
- ASSUMPTION: the filter sits in `crates/b42-wire/src/github.rs`, so the
  `open_features` test in `forge.rs` changes with `s3`.
- ASSUMPTION: `b42d` can hand the GitHub adapter the database from
  `b42-wire/src/lib.rs`, `daemon.rs` or `b42d/src/main.rs`.
- ASSUMPTION: the `gh` output in the tests of `s2` may be written by hand from
  GitHub's API documentation.
- ASSUMPTION: the migration's mark on older bugs can be tested inside the paths
  of `s1`.
- ASSUMPTION: no new crate dependency is needed, so no `Cargo.toml` changes.
- ASSUMPTION: the Accept step writes `b42-acceptance/tests/f209.rs` itself, so
  no story holds that file.

## Owner answers

- Owner, 2026-12-28 (first Cut pass): PR #207 is not on `main`; describe the
  "left alone" item as this design's own rule.
- Owner, 2026-12-28 (first Cut pass): check the stories against 179's plan; say
  which feature goes first in each shared file; make the specs hold after 179's
  undo tick and inbox answer author.
- The owner's note to the Design rerun, as its handoff reports it: order the
  shared files against features 188 and 201.

## Next

Order per shared file (ASSUMPTION):

| Shared file | First | Then in #209 |
| --- | --- | --- |
| `b42-store/tests/schema.rs` | 179, 188, 201 | `s1` |
| `b42-bug/src/lane.rs` | 179, 188, 201 | `s5`, `s3` |
| `b42-bug/src/store.rs` | 179, 188, 201 | `s5` |
| `b42-bug/src/ports.rs` | 179, 188, 201 | `s3` |
| `b42-bug/src/fakes.rs` | 179, 188, 201 | `s5`, `s3` |
| `b42-wire/src/github.rs` | 179, 188, 201 | `s3` |
| `b42-wire/src/lib.rs` | 179, 188, 201 | `s3` |
| `b42-wire/src/daemon.rs` | 179, 188, 201 | `s3` |
| `b42d/src/main.rs` | 179, 188, 201 | `s3` |
| `b42/src/main.rs` | 179, 188, 201 | `s4` |
| `b42/src/lib.rs` | 179, 188, 201 | `s4` |

- `after` cannot name another feature. Hold `s1`, `s5`, `s3` and `s4` until
  179, 188 and 201 are merged. `s2` need not wait.
- The order between 179, 188 and 201 is not set here. If #209 is to go before
  188 or 201, their plans must take this order the other way round.
- Before approving, compare the plan with the plans of 179, 188 and 201.
- `feature.md` still says that #207 is merged before this is built. ADR-0065
  does not rely on that.
- `s1` adds a migration, `s5` and `s3` change `lane.rs`, and `s3` changes
  `github.rs`. These are protected paths and merge only on the owner's word.
- `s2`: compare the fake answers with one real `gh` answer before trusting
  them.

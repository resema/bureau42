# Handoff: Cut #209

## State

- Changed `s1` and `s3` in `docs/features/209/stories.toml`, and its header
  comment: the author check (PR #207, issue #183) is not on the default branch,
  so this feature adds it, and the "left alone" Inbox item is its own rule.
  Same five stories, numbers, links, paths, requirements and `changes_tests`.
- `crates/b42-wire/src/github.rs` in this checkout has no author check.
- **The owner's correction to ADR-0064 and arc42 is not made.** Cut may change
  only the plan and this handoff; an attempt that edited them was rejected. The
  wording is under Next.
- **The full check against feature 179's plan is not done.** The checkout has no
  `docs/features/179/`. Of that plan only an earlier finding's quote of its
  story `undo-bug` was read.
- Nothing was run.

## Assumptions

- ASSUMPTION: #207 is still not on the default branch when `s1` and `s3` are
  built. The specs say what to reuse if it is.
- ASSUMPTION: the owner is the owner part of `owner/name`. This does not fit a
  repository of an organisation.
- ASSUMPTION: the "left alone" item has the options `leave` and `adopted`, and
  is not raised again after the owner answers it, until an adoption or an
  accepted intake makes bureau42 forget it.
- ASSUMPTION: 179 goes first in every shared file.
- ASSUMPTION: 179's `undo-bug` is as the earlier finding quotes it: the bug lane
  "carries out an open undo of its bug in place of its tick".
- ASSUMPTION: that undo leaves a bug's title, body and text mark alone.
- ASSUMPTION: "inbox answer author" means an answered item records who answered.
- ASSUMPTION: neither change of 179 alters a decision of ADR-0064.
- ASSUMPTION: 179 needs no path beyond those the stories already have.
- ASSUMPTION: the filter sits in `crates/b42-wire/src/github.rs`, so the
  `open_features` test in `forge.rs` changes with `s3`.
- ASSUMPTION: `b42d` can hand the GitHub adapter the database from
  `b42-wire/src/lib.rs`, `daemon.rs` or `b42d/src/main.rs`.
- ASSUMPTION: the `gh` output in the tests of `s2` may be written by hand from
  GitHub's API documentation.
- ASSUMPTION: the migration's mark on older bugs can be tested inside the paths
  of `s1`.
- ASSUMPTION: no new crate dependency is needed, so no `Cargo.toml` changes.

## Owner answers

- Owner, 2026-12-28: PR #207 is not on `main`; say so in ADR-0064 and the arc42
  text, and describe the "left alone" item as this design's own rule. Done in
  the plan only, see State.
- Owner, 2026-12-28: check the stories against 179's plan; say which feature
  goes first in each shared file; make the specs hold after 179's undo tick and
  inbox answer author; keep ADR-0063 and ADR-0064 unless the order changes them.

## Next

Text still to correct, by a step or person allowed to edit it:

- `ADR-0064`, Context: replace "Since PR #207 (issue #183) the label starts
  nothing on an issue someone else wrote, or one that others edited." with "PR
  #207 (issue #183), an author check, is not on the default branch
  (ASSUMPTION), so this feature adds the check."
- `ADR-0064`, Context: replace the paragraph on "the code of #207" with "The
  'left alone' Inbox item is this design's own rule: one item per issue, told
  once, naming `b42 adopt <issue>`."
- `ADR-0064`, decision 6: drop "If #207 filters the shared listing, the filter
  moves to intake."
- arc42 5, "Adopting an issue": replace "This builds on the author check of PR
  #207, whose code was not read." with "The author check of PR #207 is not on
  the default branch (ASSUMPTION); this feature adds it." Drop "If #207
  filters ..." and say "what keeps the item told once" for "whatever #207
  keeps".
- arc42 6, "Intake of an issue": drop "(#207)" in step 2 and ", as #207 does"
  in step 5.
- `feature.md` also says that #207 is merged before this is built, and that the
  label rule holds since #207.

Order per shared file (ASSUMPTION):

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

- `after` cannot name another feature. Hold `s1`, `s5`, `s3` and `s4` until 179
  is merged. `s2` need not wait.
- Before approving, compare the plan with `docs/features/179/stories.toml`.
- `s1` adds a migration, `s5` changes `lane.rs` and `s3` changes `github.rs`.
  These are protected paths and merge only on the owner's word.
- `s2`: compare the fake answers with one real `gh` answer before trusting
  them.

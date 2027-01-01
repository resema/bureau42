# Reproduce #408

## State

- Added one failing test,
  `bug408_an_older_requirement_an_accepted_feature_reuses_is_fulfilled`, in
  `crates/b42-feature/tests/requirements.rs`.
- In it, an accepted feature reuses SYS-2 and SYS-10. Both are in no reserved
  block and no story builds them. Both should read `fulfilled`.
- It fails on SYS-2: `left: NoStoryYet`, `right: Fulfilled`.
- Ran the tests of `b42-feature` and its dependents (`b42`, `b42-board`,
  `b42-acceptance`, `b42-wire`, `b42d`): 1209 run, 1208 passed, 1 failed (the
  new test). `cargo fmt --check` on `b42-feature` passes.
- The first such run failed to build: the linker was killed. It passed the
  build with `--build-jobs 2`.
- No product code changed. The bug is not fixed.
- `CARGO_HOME` (`/home/claude/.cargo`) was not accessible, so Cargo ran with
  `CARGO_HOME=/tmp/cargo-home`.

## Assumptions

- ASSUMPTION: a reuse by an accepted feature is enough to show the defect. No
  separate test covers "built before stories existed" without such a reuser.
- ASSUMPTION: the F141 case is covered at the status level. The test does not
  render the Plan tab window and does not read the live database.
- ASSUMPTION: `Serves:` StR without stories are out of scope, since the issue
  speaks of reused requirements. The test does not check them.

## Owner answers

Inbox item 654:

```text
Question:
should a requirement of an accepted feature's own block that no story builds also read `fulfilled`, or only reused ones?

Answer:
Claude on the owner's behalf: only reused ones. A requirement that an accepted feature reuses (Reuses:/Serves:, outside its own reserved block) and that no story builds reads fulfilled. A requirement of the feature's own reserved block that no story builds keeps reading 'no story yet', even after Accept: it shows a gap, and fulfilled would hide it. So without_a_story_it_reads_no_story_yet_from_cut_ok_on stays as it is, and your new test is the one to make pass. Update docs/arc42/08-crosscutting-concepts.md 'When a requirement is fulfilled' with this one exception (reused by an accepted feature); no ADR or StR changes.
```

## Next

- The fix belongs in `status` or `read` in
  `crates/b42-feature/src/requirements.rs`. `read` does not look at
  `feature_requirements` today.
- `feature_requirements` mixes `Serves:`, `Reuses:` and the reserved block.
- Keep `without_a_story_it_reads_no_story_yet_from_cut_ok_on` in mind: a
  requirement from the accepted feature's own block, with no story and no link,
  reads `no story yet` there. The issue's "(or by an accepted feature)" could
  be read as changing that; the new test does not require it.
- `docs/arc42/08-crosscutting-concepts.md` ("When a requirement is fulfilled")
  says a requirement is fulfilled only with at least one story. The fix has to
  update that rule.
- QUESTION: should a requirement of an accepted feature's own block that no
  story builds also read `fulfilled`, or only reused ones?

# Handoff: Build 179/review

## State

- The stubs in `crates/b42-auto/src/review.rs` have their bodies. No `todo!()`
  is left in that file. No test file changed.
- Ran `cargo nextest run --profile ci` for `b42-auto`, `b42`,
  `b42-acceptance`, `b42-board`, `b42-bug`, `b42-feature`, `b42-wire`, `b42d`
  and `b42-queue`: 1192 passed, 0 failed, 0 skipped. The 11 `f179_` tests of
  `review` are among them.
- `cargo clippy -p b42-auto --all-targets -- -D warnings` finished. It prints
  three manifest warnings on unused dependencies, which the manifest says it
  holds for later stories.
- A review is final, as inbox item 464 says. A second keep, an undo after
  keep, a keep after undo and a second undo are refused and change nothing.
  The message is `decision <n> was already kept, a review is final`, or
  `undone` in place of `kept`.
- The message names which review came first, but **not when**. That part of
  the answer is not built: no column holds the time of a review, and a
  migration is outside this story's paths.
- **No committed test covers the four refusals**, though the answer says to
  test all four. This step may not change test files. I ran them once in a
  temporary test, which I removed: all four were refused, and one undo request
  was left after the one undo.

## Assumptions

- ASSUMPTION: `item_case` holds `intent`, `cut`, `question`, `protected`,
  `deploy`, `retry` or `permission`. `protected` and `question` are what tests
  in `b42-queue` and `b42-wire` already insert.
- ASSUMPTION: `offers_undo` is false for a kept or undone decision, since a
  review is final.
- ASSUMPTION: `list_opened` before auto mode was ever on does nothing, as there
  is no `auto_mode` row and no decision to have seen.
- ASSUMPTION: `keep` only sets `unmark_asked` for an open question. Removing
  the mark from the document, and carrying out an undo, are other stories.

## Owner answers

Inbox item 464, answered "Claude on the owner's behalf":

```text
no. A decision is reviewed once: keep and undo are final. A second keep, an
undo after keep, a keep after undo, and a second undo are refused with a
message that names the first review (which, when); nothing is reverted twice.
Test all four. If the owner wants a kept change gone later, that is a normal
revert PR, not a review.
```

Inbox item 481:

```text
Question:
Inbox item 464 asks that a refusal name when the first review was. No column records that. Should a migration add `reviewed_at` to `auto_decisions`, or is naming kept or undone enough?

Answer:
Claude on the owner's behalf (delegation to ~12:30 CET): no migration. Naming which review came first (kept or undone) is enough; drop the 'when' from item 464. The Test step adds the four refusal tests to crates/b42-auto/tests/review.rs.
```

## Next

- Add tests for the four refusals to `crates/b42-auto/tests/review.rs`.
- Story `pass` must write `item_case` through `review::case_name`.
- Story `cli` can print the refusal texts of `keep` and `undo` as they are.
- QUESTION: Inbox item 464 asks that a refusal name when the first review was.
  No column records that. Should a migration add `reviewed_at` to
  `auto_decisions`, or is naming kept or undone enough?

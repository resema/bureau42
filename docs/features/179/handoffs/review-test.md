# Handoff: Test 179/review

## State

- 11 new tests in `crates/b42-auto/tests/review.rs`, all with the prefix
  `f179_`. All 11 fail at a `todo!()` stub.
- Stubs, only added lines, in `crates/b42-auto/src/review.rs`: `Review`,
  `Decision`, `case_name`, `critical_list`, `all_decisions`, `keep`, `undo`
  and `list_opened`.
- Demo "a decision that is not critical can be reviewed too" is covered at the
  level of this story. The command side of it is for story `cli`.

## Assumptions

- ASSUMPTION: the story fixes no text for `item_case`, and no earlier code
  does. `review::case_name(Case)` owns it; the tests insert what it returns.
  Its strings are free.
- ASSUMPTION: a deploy is told by `item_case`, a `deny` by `answer = 'deny'`,
  an open question by `item_case`.
- ASSUMPTION: both lists are ordered by `number`, oldest first.
- ASSUMPTION: the list of all decisions holds kept and undone ones too.
- ASSUMPTION: `Decision.undo` is the record's text; `offers_undo` says whether
  `undo` is offered. It is not pinned for a kept or undone decision.
- ASSUMPTION: `keep` sets `review = 'kept'`, and `unmark_asked` only for an
  open question. `inbox_items` is not asserted.
- ASSUMPTION: `undo` sets `review = 'undone'` and adds one `auto_undos` row
  with state `requested` and no pull request or failure.
- ASSUMPTION: the refusal of `undo` for a deploy or a `deny` is an error whose
  text contains `keep`.
- ASSUMPTION: `keep` and `undo` of a number with no record are errors.
- ASSUMPTION: only `list_opened` is asserted to write `list_opened_at`, each
  time anew. It creates no `auto_mode` row and does not switch anything.

## Owner answers

Inbox item 464:

```text
Question:
May you undo a decision you already kept, or keep one you already undid? No test covers either, nor a second `undo` of the same decision.

Answer:
Claude on the owner's behalf: no. A decision is reviewed once: keep and undo are final. A second keep, an undo after keep, a keep after undo, and a second undo are refused with a message that names the first review (which, when); nothing is reverted twice. Test all four. If the owner wants a kept change gone later, that is a normal revert PR, not a review.
```

## Next

- Story `pass` writes `item_case`. It must use the same strings, best through
  `review::case_name`. If `pass` is on the default branch by then, make
  `case_name` match what it writes.
- Existing tests in `b42-queue` and `b42-wire` insert `protected` and
  `question` as `item_case`. They do not go through `review.rs`.
- QUESTION: May you undo a decision you already kept, or keep one you already
  undid? No test covers either, nor a second `undo` of the same decision.

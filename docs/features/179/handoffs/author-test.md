# Handoff: Test 179/author

## State

- 12 new tests, all failing at a `todo!()` stub:
  - `crates/b42-inbox/tests/author.rs` (5): wording, first answer wins, same
    rules as the owner, the item view, the diff fingerprint.
  - `crates/b42-queue/tests/author.rs` (4): refusal text, changed unprotected
    file asks again, earlier approval, approval with no judged diff.
  - `crates/b42-wire/tests/author_queue.rs` (1): what a lane reads of a
    `send back`.
  - `crates/b42-wire/tests/decisions.rs` (2 added): commit message and the line
    under the table, also with no note.
- Stubs, only added lines:
  - `crates/b42-inbox/src/author.rs` (new): `Author`, `author_words`,
    `diff_fingerprint`.
  - `crates/b42-inbox/src/lib.rs`: the module and its `pub use`.
  - `crates/b42-inbox/src/store.rs`: `answer_as_bureau42` and a `use`.
- `cargo nextest run --workspace --profile ci`: 1544 tests, 12 failed, all of
  them new. After that only the view test in `b42-inbox` changed; `b42-inbox`
  was run again and its 5 new tests fail at the stubs.

## Assumptions

- ASSUMPTION: the owner's wording from `author_words` is exactly `the owner`.
- ASSUMPTION: `answer_as_bureau42` takes a `&mut PgConnection`, so that the
  `pass` story can answer and record in one transaction.
- ASSUMPTION: the record of an item is the `auto_decisions` row with its
  `item_id`; `review = 'kept'` means the owner kept it. The number in the text
  is that row's `number`.
- ASSUMPTION: the diff fingerprint is made in `b42-inbox`, because the queue
  and `b42-auto` (the `pass` story, which writes the record) can both use it.
  It takes every changed path with its blob, `None` for a removed path and for
  the old name of a rename. Its text format is free.
- ASSUMPTION: a bureau42 approval with no fingerprint or no record does not
  count.
- ASSUMPTION: the queue's refusal keeps its form, `sent back by <author>:
  <note>`.
- ASSUMPTION: for bureau42 the `SentBack` detail of `DbQueue` holds the author
  words and the note, because `QueueEntryState` has no author field and the
  lanes cannot learn it otherwise. For the owner and a kept decision it stays
  the note alone.
- ASSUMPTION: bureau42's decision on a question puts an `ASSUMPTION` line under
  the table also when there is no note (`feature.md`: its answer is named as
  unconfirmed in a document).
- ASSUMPTION: the item view that says who answered is the line of
  `b42 inbox list --all`: it holds the author words (without a number, at least
  `bureau42 in auto mode`) or `the owner`.

## Owner answers

none

## Next

- `crates/b42/tests/inbox.rs::sys10_list_json_has_the_documented_keys` pins the
  keys of `list --json` and is outside this story. A new field of `Item` must
  not show there for the owner's answers (`serde(skip)` or
  `skip_serializing_if`).
- Not tested: a kept bureau42 approval of a protected path (does it then count
  like the owner's?), a cut diff, and a renumbering of migrations. After a
  renumbering the whole diff differs from the judged one, so a bureau42
  approval should ask again; `protect::carry` must not carry it over.
- The earlier-approval lookup (`protect::approved`) must apply the rule too,
  not only the entry's own item.

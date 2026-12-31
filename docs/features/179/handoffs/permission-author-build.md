# Handoff: Build 179/permission-author

## State

- `PermissionWatch::poll` reads who answered with
  `b42_inbox::store::answered_by`, after it has read the answer.
- For an unconfirmed bureau42 deny, the answer file is `deny`, then
  `<author words>: <note>`, or the words alone without a note.
- The owner's answer, and a decision the owner kept, are written as before.
- Tests of `b42-runner`, `b42`, `b42-agents`, `b42-wire`, `b42d` and
  `b42-acceptance`: 506 passed, 1 skipped. `cargo fmt --check` and `clippy`
  on `b42-runner` are clean.

## Assumptions

- ASSUMPTION: an `allow` of bureau42 is written without the author. The spec
  names the deny message only, and the hook drops the message of an `allow`.
- ASSUMPTION: the separator between the author words and the note, a colon and
  a space, is free to choose. It is one line, as the hook joins the message
  lines with spaces.
- ASSUMPTION: if reading the author fails, `poll` returns the error and writes
  no answer file, so a bureau42 note never goes out unnamed.

## Owner answers

none

## Next

- The record must be written in the same transaction as
  `answer_as_bureau42`. Without that, the runner can read the answer before
  the record, and the words then lack the decision number.

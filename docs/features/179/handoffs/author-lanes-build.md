# Handoff: Build 179/author-lanes

## State

- The bug lane reads option, note and author. The new port method is
  `Inbox::answer_with_author`; `answer` stays, so existing Inboxes compile.
- A bug's `retry` puts the note and the author words into the rerun's input.
  bureau42 is named with its decision number even without a note.
- A send-back that the queue names as bureau42's goes to Fix without "The
  owner sent", in the pack file `auto-note.txt`.
- `DbInbox` passes note and author to the bug lane. The feature lane's `Answer`
  has no author, so `DbInbox` puts bureau42's words in front of the note.
- `b42_pack::BUREAU42_MARKER` exists; a note that holds it is packed as
  `30-auto-note.md`.
- `b42-bug` tests `author` and `b42-wire` tests `adapters` pass (8 of 8).
  Clippy on `b42-bug`, `b42-wire` and `b42-pack` with all targets reports one
  warning: unused dependency `b42-auto` in `b42-bug/Cargo.toml`, a file this
  story does not touch.
- Not run here, on the owner's note: the other tests of the changed crates and
  of the crates that depend on them. CI runs them.

## Assumptions

- ASSUMPTION: the rerun after a `retry` reads `Retry answered by <words>.` for
  bureau42 and `Owner's note:` for the owner's note.
- ASSUMPTION: the bug lane's "you asked for a test" texts (exception body, pull
  request description, issue comment) do not say "you" or "the owner" for
  bureau42's send-back, though arc42 08 does not list them.
- ASSUMPTION: a send-back is bureau42's when its detail starts with the words
  of `author_words` up to the decision number. The queue writes it that way.
- ASSUMPTION: the bug lane's pack file for bureau42 is `auto-note.txt`.

## Owner answers

- Owner, 2026-12-31: author-lanes is split in 3. This Build covers only the bug
  lane, the Inbox and the pack; build only the changed crates and run only
  `b42-bug/tests/author.rs` and `b42-wire/tests/adapters.rs`.

## Next

- `author-feature`: if `b42_feature::Answer` gets an author, remove the prefix
  in `DbInbox`'s `FeatureInbox::answer`, or the words appear twice. Until then a
  feature `retry` with bureau42's note reads "Owner's note:" above those words,
  and one without a note does not name bureau42.
- No test holds `author_words` to `b42_pack::BUREAU42_MARKER` yet: `b42-pack`
  does not depend on `b42-inbox`, and the test that did moved to
  `author-feature` (`b42-feature/tests/author.rs`).
- The build prompt named stubs in `crates/b42-feature/src/fakes.rs`. None is
  there, and the file is outside this story.

# Handoff: Build 179/author-feature

## State

- The feature, story and Accept lanes read option, note and author as
  `AuthoredAnswer`, from the new port method
  `FeatureInbox::answer_with_author`. It has a default, so `answer` and the
  existing Inboxes stay as they are.
- bureau42's note goes into the rerun's input with its words and decision
  number: T1 approve and send back, send-back of the cut, `retry`, and a
  send-back from the merge queue. A `retry` without a note names bureau42 too.
- The story lane adds the Resolve retry section for a note of either author.
- T2 raises the `cut` item when the pull request changes
  `docs/requirements/stakeholder.md` and bureau42 approved a T1 of the feature.
- `crates/b42-pack/src/lib.rs` needed no change: `author-lanes` did it.
- `crates/b42-wire/src/inbox.rs` is not changed. The last attempt was rejected
  for touching it, as it is outside the story's paths.
- In the daemon the author therefore comes from the item's row: the lanes call
  `b42_inbox::store::answered_by` and take off the words that `DbInbox` puts in
  front of bureau42's note.
- No test runs a lane against `DbInbox`, so that daemon path is untested.

## Assumptions

- ASSUMPTION: bureau42's note reads `<words>: <note>` as input, and a `retry`
  reads `Retry answered by <words>. Note:` as in the bug lane.
- ASSUMPTION: a send-back from the queue that is bureau42's reads `The pull
  request was sent back. <detail>`.
- ASSUMPTION: every unkept bureau42 approval of an `intent` item of the feature
  raises the `cut` item, also one before a later T1. An item's subject names no
  repository, so a feature with the same issue number in another repository
  counts too. Both err towards asking.
- ASSUMPTION: an item without a row in `inbox_items` is answered by the Inbox
  port's author.

## Owner answers

- Owner, 2026-12-31 (story text): the Test step starts from `author.rs` and
  `author_lanes.rs` of commit b6d6ec1.
- Inbox item 600 (Claude on the owner's behalf): yes, this story may change
  `crates/b42-wire/src/inbox.rs` to pass the author on. Not used: the step's
  path check rejects that file. `FeatureInbox::answer` still returns
  `Option<Answer>`.

## Next

- A later story that may touch `crates/b42-wire/src/inbox.rs` can override
  `answer_with_author` in `DbInbox` and drop the prefix there. The row lookup in
  `read_answer` (`crates/b42-feature/src/ports.rs`) can then go.
- The playbooks still say "the owner's note": story `author-playbooks`.

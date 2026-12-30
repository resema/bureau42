# Handoff: question-items, Test step (feature #201)

## State

Tests written; nothing is built.

- `crates/b42-bug/tests/question.rs`: parser cases, `record` (items, rows,
  body, subjects, Shape, no question, caller's transaction), `refs::of_item`
  and the default toast.
- `crates/b42-inbox/tests/question.rs`: `answer` on a `question` item, in the
  store and in `b42 inbox answer`.
- `crates/b42-store/tests/schema.rs`: `sys12_migrations_create_all_tables`
  now lists `questions`.

Stubs, all with `todo!()` bodies:

- `crates/b42-bug/src/question.rs` (new): `Work`, `parse`, `record`.
- `crates/b42-bug/src/lib.rs`: `pub mod question;`.
- `crates/b42-bug/src/ports.rs`: `Inbox::toast`.

Of the acceptance demo, this story covers the parts it can without a lane:
the item in `b42 inbox list`, Shape asks nothing and no question. The waiting,
the answer in the handoff and the held story belong to later stories.

## Assumptions

- ASSUMPTION: the toast method is `toast(&self, item: i64) -> Result<()>`,
  with the same name on `Inbox` and `FeatureInbox`.
- ASSUMPTION: `question::Work` has `Bug(i64)`, `Feature(i64)`,
  `Story { feature, story }` and `Acceptance(i64)`; the numbers are row ids.
- ASSUMPTION: `record` returns `anyhow::Result<Vec<i64>>`, the item ids in the
  order of the questions, so a lane can toast them. `branch` is
  `Option<&str>`.
- ASSUMPTION: `parse` returns each question without `QUESTION:` and trimmed.
- ASSUMPTION: the item title holds a short question word for word, because the
  demo wants it in `b42 inbox list`, which prints no body.
- ASSUMPTION: `questions.step` holds `Step::as_str()`, `question` the parsed
  text, and `seq` rises in the order of the handoff (its base is not tested).
- ASSUMPTION: an acceptance row has `feature_id`, no `story_id` and step
  `accept`.
- ASSUMPTION: "its title" in the body is the story's title for a story, else
  the bug's or feature's.

## Owner answers

none

## Next

- `record`, `parse` and `Work` are what the later lane stories build on; they
  may not all edit `question.rs`.
- Add `toast` to `b42_feature::FeatureInbox` too, default `Ok(())`, and
  implement both in `DbInbox` (`crates/b42-wire/src/inbox.rs`).
- Not covered by a test, because no story path allows one: the `DbInbox`
  toast and the `FeatureInbox` default.
- Not covered by a test: the wording of the refusal. The CLI and the inbox
  pane print it directly; it must not say `send back`.
- The board pane's note hint says `needed for send back`
  (`crates/b42-board/src/inbox_render.rs`). It is a hint, not the refusal,
  and outside this story's paths.
- `b42-bug` has `b42-inbox` only as a dev dependency;
  `crates/b42-bug/Cargo.toml` is in the story paths if `record` needs it.

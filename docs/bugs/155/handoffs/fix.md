# Fix #155: a dropped story no longer blocks its feature for ever

## State

- The item that offers `drop` for a story names the unfinished stories that
  depend on it, directly or through others, and says the feature cannot be
  accepted as planned without it. This is in the story lane's exception and in
  the merge queue's protected-paths item for a `story/` branch. The text is in
  `crates/b42-store/src/dependants.rs`.
- When a story is `dropped` and every unfinished story is `waiting`, the
  scheduler raises one item on the feature. The feature stays `building`.
- `go on without` sets every story that is not `shipped` or `satisfied` to
  `dropped` with `left_out = true` (new migration `0040_story_left_out.sql`).
  The feature is then `built` once CI on the default branch is green.
- `drop` moves the feature to `exception` with the same item, so the feature
  lane drops it and closes the pull request and issue as before.
- SYS-41's ASSUMPTION text in `docs/requirements/system.md` is updated. No ID
  changed. No test file changed.
- After `b42-postgres`, `cargo nextest run --workspace --profile ci
  --no-fail-fast` had 949 tests passed and 1 skipped, including both `bug155_`
  tests. `cargo clippy --workspace --all-targets -- -D warnings` was clean.
- After that run `cargo fmt --all` rewrapped one signature in `sched.rs`.

## Assumptions

- ASSUMPTION: the answers are `go on without` and `drop`, as in the issue.
- ASSUMPTION: "no story shipped" means no story in state `shipped`. A
  `satisfied` story alone does not get `go on without` offered.
- ASSUMPTION: a story in `exception` can still move on, so the feature item
  waits until the owner has answered it.
- ASSUMPTION: a dropped story that nothing waits for also raises the item,
  since it too kept the feature from `built`.
- ASSUMPTION: the merge queue's protected-paths item counts as an item that
  offers `drop` for a story.

## Owner answers

none

## Next

- No test covers: the `drop` answer on the feature item, the item with no
  story shipped, or the new text in the merge queue's item.
- Accept may still hold tests for behaviour of a dropped story. They would be
  red, and the Accept lane would treat that as it does any red run.
- `drop` closes the design pull request, which is already merged by then. The
  red-main exception does the same today. It was not tried against GitHub.
- The change was tested with fakes only, not against a running daemon.

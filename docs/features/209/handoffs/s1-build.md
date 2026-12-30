# Handoff: Build 209/s1

## State

- The rule is built in `crates/b42-bug/src/adoption.rs`.
- The store functions are built in `crates/b42-store/src/adoptions.rs`.
- New migration `0052_adoptions.sql`: table `adoptions`,
  `bugs.text_taken_at` and `inbox_items.told_forgotten`.
- PR #207's item is used: kind `exception`, subject `issue #<n>`. A newly
  raised item has the options `ok` and `adopted`. Closing adds `adopted` to
  an item that lacks it.
- The mark of a told issue is that item. Forgetting sets `told_forgotten`, so
  the item stays in the Inbox's history.
- `b42-postgres`, then the workspace tests: 1355 passed, 4 skipped.
  `cargo fmt --all --check` and clippy with `-D warnings` are clean.
- No stub is left.

## Assumptions

- ASSUMPTION: `ok` stands in for the spec's `leave`, as the tests ask.
- ASSUMPTION: every `exception` item of a repository with subject
  `issue #<n>` is a "left alone" item, whatever its title. Only PR #207's
  code raises that subject today.
- ASSUMPTION: forgetting leaves an open item told. Only an answered item is
  forgotten, so there is never a second open item from these functions.
- ASSUMPTION: the text mark set by the migration is the time of the
  migration.
- ASSUMPTION: an incomplete history is refused also when the owner wrote the
  issue and it was adopted.

## Owner answers

none

## Next

- `s3`: `crates/b42-wire/src/github.rs` still raises its own item with only
  `ok`, once per reason, and ignores `told_forgotten`. Until it calls
  `raise_left_alone`, a forgotten issue is not raised again by the daemon.
- `s3`: the caller of `raise_left_alone` gives the title and body. The body
  must name the options `ok` and `adopted`, what each does (SYS-30), and
  `b42 adopt <issue>`.
- `s3` and `s4`: call `close_left_alone` before `forget_left_alone`, because
  forgetting does nothing to an open item.
- QUESTION: the spec gives the item the options `leave` and `adopted`, and
  also says to use PR #207's item, whose one option is `ok`. It is built with
  `ok` and `adopted`. Should `ok` be replaced by `leave`?

# Bug #408: fix handoff

## State

- `requirements::read` in `crates/b42-feature/src/requirements.rs` now gives
  `fulfilled` to a requirement with no story that an `accepted` feature of the
  same repository reuses, outside that feature's own reserved block.
- Unchanged: a requirement with stories is counted by its stories, and one of
  the feature's own block with no story keeps reading `no story yet`.
- `docs/arc42/08-crosscutting-concepts.md`, "When a requirement is
  fulfilled", states this one exception. No ADR or StR changed.
- No test file changed.
- Tests pass: `b42-feature` (374), and `b42`, `b42-board`, `b42-acceptance`,
  `b42-wire` and `b42d` together (835). Clippy on `b42-feature` and
  `cargo fmt --check` are clean.
- Cargo ran with `CARGO_HOME=/tmp/cargo-home`, as the default one is not
  accessible here.

## Assumptions

- ASSUMPTION: "accepted" means the feature's state is `accepted` now. An
  `exception` raised in that state does not count.
- ASSUMPTION: the exception also applies when the feature the requirement is
  from is not yet approved; it then reads `fulfilled`, not `proposed`.

## Owner answers

- Inbox item 654, answered by "Claude on the owner's behalf": "only reused
  ones. A requirement that an accepted feature reuses (Reuses:/Serves:,
  outside its own reserved block) and that no story builds reads fulfilled."
  A requirement of the feature's own block that no story builds "keeps reading
  'no story yet', even after Accept". Update arc42 08 with this one exception;
  "no ADR or StR changes".

## Next

- Not checked against the live database or the Plan tab. To see it, open F141
  there: SYS-10, SYS-11, SYS-30 and SYS-60 should read `fulfilled` if F141 is
  `accepted` and no story builds them.
- F149, F188, F199, F201 and F209 get the same result only if they are
  `accepted`; their states were not checked.

# Handoff: Test of 179/replay

## State

- Wrote `crates/b42-auto/tests/replay.rs` (14 tests) and
  `crates/b42-wire/tests/replay.rs` (1 test, live ports, fake runtime and
  fake `gh`).
- All 15 compile and fail on `not yet implemented` from the stubs.
- Stubs (added lines only): `crates/b42-auto/src/replay.rs` (new),
  `crates/b42-auto/src/lib.rs` (`pub mod replay;`),
  `crates/b42-wire/src/auto.rs` (`pub async fn replay`).
- Ran only the two new test files, as the owner's note says:
  `cargo test -p b42-auto -p b42-wire --test replay`. `cargo fmt --check`
  and clippy on these two targets are clean. No other test was run.
- `CARGO_HOME` of the step is not writable; I used `/tmp/cargo-home`.
- Committed, not pushed: the step rules forbid a push.

## Assumptions

- ASSUMPTION: `--since` and `--until` are texts that Postgres reads as
  `timestamptz`; both bounds are on `answered_at`. No test sits on a bound.
- ASSUMPTION: `--item` narrows the span to the named items. Items named
  outside the span are not tested.
- ASSUMPTION: a free-text answer is the note of a `question` item answered
  with `answer` (SYS-141). The replay runs the deciding run for it, although
  the pass leaves `question` items today; otherwise it could never be "same".
- ASSUMPTION: for such an item the run proposes `answer` with the text in
  `note`. The judge gets the recorded note and the proposed note.
- ASSUMPTION: "the judge of the pass" is a port of its own, `Judge`, called
  only for free-text answers.
- ASSUMPTION: a `stuck` item changes nothing when its answer is `ok`. One
  with another answer (invented, none exists today) is reported as safer.
- ASSUMPTION: `stuck` items that are counted are not part of the share.
- ASSUMPTION: the share is (same + safer) / lines, in percent, and meets the
  bar when it is equal to it. With one different line and no other it is 0.
- ASSUMPTION: `render` names each item as `#<id>` on one line, with the
  verdict and the recorded answer; different lines come first; the counts and
  the share with `%` follow the last item line.
- ASSUMPTION: "approved" for a critical item means the option `approve`.

## Owner answers

- Note (Claude on the owner's behalf): retry once; write the tests of the
  Done-when first, in the two replay test files; run only those two; if it
  times out again, propose to split the story.

## Next

- API the tests fix: `b42_auto::replay::{Span, Verdict, Line, Report, Judge,
  replay}` and `b42_wire::auto::replay(run, github, build, span)`. The wire
  side needs its own `Judge` for the live run; no test covers that judge.
- `crates/b42-auto/src/decide.rs` is not in the story paths, and its `judge`
  and `gate` are private. Build has to reach the pass without editing it.
- `classify` reads the record that holds an item. For old answered items a
  lane may no longer hold it; such an item would read as safer without a run
  and raise the share. Build should look at this before the real replay.
- A run refused by the usage guard is no judgement. Do not count it as safer;
  no test pins what it reads as.
- The run must get the item as open: no answer, note, time or author.
- No test covers the CLI: `crates/b42/tests/**` is not in the story paths.
  `main.rs` already routes `Auto`; add `Replay` to `AutoCommand` in
  `crates/b42/src/auto.rs`, print `render()` and return `exit_code(bar,
  critical)`.

# Bug #224: fix handoff

## State

The error text for red CI now quotes the lines that name a cause, not the end of
the log. The new code is `crates/b42-wire/src/excerpt.rs`; the GitHub adapter
(`crates/b42-wire/src/github.rs`) calls it on the `--log-failed` output.

- A cause is a line starting with `error:`, `error[E`, `##[error]` or
  `failures:`, or holding `panicked at`, `FAILED` or `FAIL [`.
- Each comes with 2 lines before and 6 after. Indented names under `failures:`
  are all kept. `[...]` stands for lines left out.
- At most 150 lines are kept, the first ones, so that `tail` (200 lines) in the
  lanes does not cut the first errors after a note is put in front.
- Without any cause line the text is the last 200 lines, as before.
- ANSI color codes are removed.

The excerpt is made where the log is read, so the bug lane, the feature lane and
the retry runs all get it. The feature lane's item was not tested on its own.

No test file is changed. No test covers the 150-line limit or a long
`failures:` list.

Retry on 2026-12-30, after "The merge queue ended Failed: conflict with main":

- The conflict is NOT resolved. This clone has no `main` ref, and
  `git fetch origin main` failed for lack of GitHub credentials.
- No product code changed in this retry, only this handoff.
- On this branch `cargo nextest run --workspace --profile ci` passed (1159
  passed, 1 skipped), including the three #224 tests. `cargo fmt --all --check`
  and `cargo clippy --workspace --all-targets -- -D warnings` are clean.

## Assumptions

- ASSUMPTION: 2 lines before and 6 after are the "few lines of context".
- ASSUMPTION: with too many cause lines, the first errors matter most.
- ASSUMPTION: a `##[error]` line counts as found, as the issue says. A job that
  fails with only `##[error]Process completed with exit code 1.` is then quoted
  with 2 lines before it, not with the last 200 lines.
- ASSUMPTION: the reproduce step's stored logs match real `gh` output closely
  enough; the log of CI run 52306478815 was not fetched.

## Owner answers

none

## Next

- `bug/224` still has to be rebased onto the current `main` by a step or person
  that can read it, then tested again. The conflicting files are not known here.
- The playbooks `fix.md`, `build.md` and `resolve.md` still say "last 200 lines
  at most". The text can now be an excerpt. They are unchanged, because a test
  in `crates/b42-bug/src/prompts.rs` pins that wording.
- QUESTION: A failure that prints none of the cause lines above (a shell script,
  say) now shows only the 2 lines before `##[error]`. Should such a log, where
  `##[error]` is the only match, show the last 200 lines instead?

# Handoff: answer-gate, Test step (feature #201)

## State

Wrote 22 tests for the story; all fail on `todo!()`, none passes.

- `crates/b42-bug/tests/question_gate.rs`: 18 tests (gate, answers, the
  written block, the port's default, the fake's guarded commit).
- `crates/b42-wire/tests/question_commit.rs`: 4 tests (GitHub commit).

Stubs (added lines only, bodies `todo!()`):

- `crates/b42-bug/src/question.rs`: `Gate`, `gate`, `answers`.
- `crates/b42-bug/src/ports.rs`: `CodeHost::commit_file` with a default.
- `crates/b42-bug/src/fakes.rs`: `Fake::commit_file`.
- `crates/b42-wire/src/github.rs`: `GitHub::commit_file`.

The tests of `b42-bug` and `b42-wire` ran: 193 passed, the 22 new ones
failed. The other crates were not run. `cargo fmt --all --check` passes.
Clippy's only lints left are unused arguments of the stubs.

## Assumptions

- ASSUMPTION: the API is `gate(pool, code, repo, work) -> Result<Gate>` with
  `Gate { held, wrote }`, not arc42 05's `Held | Free`: a call can write one
  handoff and still hold the work for another.
- ASSUMPTION: `answers(pool, work) -> Result<Option<String>>`.
- ASSUMPTION: `wrote` is true when the call wrote answers, also when only the
  stored copy was written.
- ASSUMPTION: `commit_file(repo, branch, path, read, text, message)` returns
  `Result<()>`; a file that differs from `read`, or is gone, is an `Err`.
- ASSUMPTION: on a failed commit `gate` may return an `Err` or `held`.
- ASSUMPTION: the fake's `commit_file` changes `files[path]` and adds a
  `BranchCommit` with the message to `branch_commits`; the tests count
  commits there.
- ASSUMPTION: GitHub uses the contents API: `GET` the file at the branch,
  compare, then `PUT` with `content`, `sha`, `branch` and `message`.
- ASSUMPTION: a feature's questions are its rows with no story and a step
  other than `accept`; an acceptance's are the `accept` rows.
- ASSUMPTION: each block is a backtick fence with the info word `text`,
  holding question then note; the last text line before it holds the item id.
  Lines outside the fences are at most 80 characters.
- ASSUMPTION: text already under `## Owner answers` stays; only a lone `none`
  is replaced.

## Owner answers

none

## Next

- Settle per handoff (one `path`), in one commit each.
- The stored copy is `handoff` on `bugs`, `features`, `stories` or `accepts`.
  Write it after the commit, then set `settled_at`.
- A lane's stored copy holds its newest handoff only (`handoff_step`; not on
  `accepts`). Do not overwrite a newer step's copy with an older handoff; no
  test checks this.
- The file may already name the item (crash after the commit): add nothing,
  but still update the stored copy and settle.
- With `branch` null, do not read or commit any file.
- Only the answer `answer` settles; `cleared` keeps the work held.
- The lane tests of later stories need no more of the fake than
  `files` and `branch_commits`.

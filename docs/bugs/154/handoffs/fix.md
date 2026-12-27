# Bug #154: fix handoff

## State

- New `crates/b42-gh/src/limit.rs` holds both limits and the one way to run a
  call under them. `b42-runner` now depends on `b42-gh`.
- Under a limit: every `gh` call made through `Gh`; `git` in
  `b42-runner` (`workspace.rs`, `trusted.rs`), the push in
  `b42-wire/src/github.rs`, `b42/src/git.rs` and the deploy's fetch in
  `b42/src/deploy.rs`. The last three were not listed in the issue.
- At the limit the call's process group gets SIGTERM, 2 s later SIGKILL.
  SIGTERM first lets `git` remove its lock files.
- A killed `workspace::prepare` also clears its destination, if that was
  missing or empty before.
- Nothing repeats a killed call. The next pass tries again as for any failure.
- `cargo nextest run --workspace --profile ci`: 973 passed, 1 skipped,
  the three `bug154` tests included. Clippy with `-D warnings` is clean.
- Not tried against real GitHub. No test covers the push, the deploy fetch or
  `b42/src/git.rs` hanging.
- Behaviour change: each such call has its own process group, so Ctrl-C in a
  terminal no longer reaches a running `gh` or `git`. It runs on; if `b42`
  has exited, nothing enforces its limit.
- For the same reason a `git` or `ssh` prompt on the terminal cannot be
  answered; such a call would end at its limit.

## Assumptions

- ASSUMPTION: 2 minutes for `gh` and 10 minutes for `git`, as the issue says.
- ASSUMPTION: the 10 minutes also apply to `ls-remote` and to the local `git`
  calls in `workspace.rs` and `trusted.rs`.
- ASSUMPTION: `B42_GH_TIMEOUT_S` and `B42_GIT_TIMEOUT_S` (whole seconds, above
  0) may override the limits; the tests rely on them.
- ASSUMPTION: the local `git` calls in `b42-wire/src/agent.rs` and the deploy's
  checkout and clean need no limit, as they talk to no remote.

## Owner answers

none

## Next

- The owner may want Ctrl-C passed on to running calls; that needs signal
  handling in the `b42` and `b42d` binaries.
- `docker`, `security` and `herdr` calls still have no limit from this fix.

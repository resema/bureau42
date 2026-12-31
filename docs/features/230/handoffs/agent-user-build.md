# Handoff: Build of story `agent-user`, feature #230

## State

- `AGENT_HOME` is `/home/agent`.
- Claude's hook and status line commands, both scripts and their comments use
  `/home/agent`.
- `images/agent` and `images/agent-rust` create `agent` (uid 1000), run as
  `agent` and set `HOME=/home/agent`. `CARGO_HOME` in `images/agent-rust` is
  `/home/agent/.cargo`. CLI pins and install steps are unchanged.
- No test or fixture file was touched. `launch.rs` needed no change.
- `cargo nextest run --profile ci` for `b42-agent`, `b42-agent-claude` and the
  crates that depend on them: 667 passed, 1 skipped.
- `cargo fmt --all --check` passed. Clippy on `b42-agent` and
  `b42-agent-claude` with `-D warnings` passed.

## Assumptions

- ASSUMPTION: the new user needs no other change in the images. No image was
  built or started; the tests only read the Dockerfiles.

## Owner answers

none

## Next

- Rebuild both agent images together with deploying this change (not tried
  here). An old `b42-agent-rust` image still sets `CARGO_HOME` to
  `/home/claude/.cargo`, while a new runner mounts the run's home at
  `/home/agent`, so Cargo would not use the mounted home.
- `docs/arc42/09-decisions/ADR-0010-run-permissions-in-the-inbox.md` still
  names `/home/claude`, according to the Test handoff. It is outside the
  story's paths.

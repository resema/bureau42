# Handoff: Cut #184

## State

- Wrote `docs/features/184/stories.toml`: 10 stories, F184.1 to F184.10.
- `scanner`, `agent-facts` and `settings-and-kind` can start at once. The scan
  chain (`push-gate`, `bug-stop`, `feature-stop`) and the proxy (`proxy`) run
  side by side; `limit-wiring`, `refusal-report` and `limit-proof` follow.
- SYS-100 to SYS-106 are each built by at least one story.
- Decided from reading only. Nothing was run or tried.

## Assumptions

- ASSUMPTION: `proxy` waits for `scanner` only because both change
  `Cargo.lock`. These two stories also add the dependency edges that later
  stories need.
- ASSUMPTION: `limit-wiring` waits for `push-gate` because both change
  `runner.rs`.
- ASSUMPTION: until `bug-stop` and `feature-stop` are built, a stopped push is
  an ordinary error of the lane. Nothing is pushed, but no item names it.
- ASSUMPTION: the existing push tests fail only for the new argument, and are
  listed in `changes_tests` for that. New `ContainerSpec` fields only add lines
  to existing tests.
- ASSUMPTION: the Docker test may use a small public image with an HTTP client
  as the step container, since CI builds no agent image.
- ASSUMPTION: the demo scenario with `b42-postgres` in a real Rust step
  container is not covered by CI; the owner or Accept sees it on the host.

## Owner answers

none

## Next

- Test steps may need empty stubs for the new signature of `push_branch`, the
  new struct fields and the new crates.
- The owner builds `b42-egress:dev` on the host after the deploy. Once
  `limit-wiring` is deployed, no step starts without it. The README note comes
  only with `limit-proof`, so build the image when `limit-wiring` ships.
- Several stories touch protected paths, so their merges wait for the owner.
- That Claude Code and the build tools work through the proxy is first seen on
  a real host. `limit-proof` checks the limit, not the tools.

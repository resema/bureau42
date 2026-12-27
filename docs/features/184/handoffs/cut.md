# Handoff: Cut #184

## State

- Wrote `docs/features/184/stories.toml`: 10 stories, F184.1 to F184.10.
- `scanner`, `agent-facts` and `settings-and-kind` can start at once. The scan
  chain (`push-gate`, `bug-stop`, `feature-stop`) and the proxy (`proxy`) run
  side by side; `limit-wiring`, `refusal-report` and `limit-proof` follow.
- SYS-100 to SYS-106 are each built by at least one story.
- Rerun after the Check step, both findings fixed. `scanner`, `proxy` and
  `limit-wiring` add their isolation files to `ask` in `bureau42.toml`
  (ADR-0021). The Docker tests of `limit-proof` fail, not skip, in CI without
  `B42_DOCKER_TESTS`.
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
- ASSUMPTION: files that hold part of the list count as isolation, so
  `settings.rs`, the Claude adapter's `lib.rs` and the Codex adapter's sources
  go into `ask` along with the new `egress.rs`. The owner has not confirmed
  this; it means more merges wait for the owner.
- ASSUMPTION: CI is recognised by `GITHUB_ACTIONS`, which is not set inside a
  step container.

## Owner answers

none

## Next

- Risk, from reading `check_story_test_commit` and not tried: a Test commit may
  only add lines of `.rs` stubs outside the test paths. So it cannot create the
  `Cargo.toml` of a new crate (`scanner`, `proxy`; members are `crates/*`), and
  may be unable to change the signature of `push_branch` (`push-gate`) or to
  fill new struct fields in code that already builds them (`agent-facts`,
  `push-gate`, `limit-wiring`). Tests that then do not compile give no red
  report, and the story would stop at its Test step. A new cut of the stories
  alone does not obviously avoid this; it may need the owner.
- The owner builds `b42-egress:dev` on the host after the deploy. Once
  `limit-wiring` is deployed, no step starts without it. The README note comes
  only with `limit-proof`, so build the image when `limit-wiring` ships.
- Several stories touch protected paths, so their merges wait for the owner.
- That Claude Code and the build tools work through the proxy is first seen on
  a real host. `limit-proof` checks the limit, not the tools.

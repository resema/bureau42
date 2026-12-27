# Handoff: Cut #184

## State

- `docs/features/184/stories.toml` holds 11 stories. F184.1 to F184.10 keep
  their ids and numbers; `base` is new as F184.11 and is built first.
- The Check finding is fixed: there is no preparation change outside the plan.
  What it held is now in `base`, or in the story that uses it. Every story that
  needs `base` comes after it through `after`.
- `base` and `settings-and-kind` can start at once. After `base`: `scanner`,
  `agent-facts` and `proxy` side by side.
- A Build step may not change tests, so two points are cut around existing
  tests:
  - `push_branch` gets its new argument on the port, and GitHub keeps an
    inherent method with the old four arguments for the tests that call it.
  - `ContainerSpec` gets no new field. The list and env go to the runtime
    beside it.
- Code and docs will disagree on the second point: arc42 05 says
  "`ContainerSpec` gains the run's allowed hosts". `limit-proof` corrects that
  line. ADR-0038 and ADR-0039 are unchanged.
- SYS-105 does not state the cap of 10 yet; `refusal-report` adds it.
- SYS-100 to SYS-106 are each built by at least one story.
- Decided from reading only. Nothing was built, run or tried.

## Assumptions

- ASSUMPTION: the inherent four-argument `push_branch` keeps ADR-0039's "a
  caller cannot push without it", because lanes push only through the port. It
  still scans for token patterns, but knows no login.
- ASSUMPTION: a Test step can make `base`'s new tests red with a test that
  reads the manifests and stubs for `Logins` (SYS-68).
- ASSUMPTION: the dependencies listed in `base` cover what later stories and
  their tests need. Later stories cannot add one outside their own crate
  without touching `Cargo.lock`, which their `paths` do not hold.
- ASSUMPTION: later Test steps can write their other new things as SYS-68
  stubs, judged from `stubs.rs` and not tried.
- ASSUMPTION: "counted and summarised in the last item" means the tenth item
  of the run states how many further hosts were refused.
- ASSUMPTION: `limit-wiring` waits for `push-gate` because both change
  `runner.rs`.
- ASSUMPTION: until `bug-stop` and `feature-stop` are built, a stopped push is
  an ordinary error of the lane. Nothing is pushed, but no item names it.
- ASSUMPTION: the Docker test may use a small public image with an HTTP client
  as the step container, since CI builds no agent image.
- ASSUMPTION: the demo scenario with `b42-postgres` in a real Rust step
  container is not covered by CI; the owner or Accept sees it on the host.
- ASSUMPTION: files that hold part of the list count as isolation, so they go
  into `ask`. This means more merges wait for the owner.
- ASSUMPTION: CI is recognised by `GITHUB_ACTIONS`, which is not set inside a
  step container.

## Owner answers

- Owner, 2026-12-27: keep ADR-0038 and ADR-0039 as designed and fix the three
  findings of the earlier Check: the new crates, the `push_branch` signature,
  and the cap of 10 new refused-host items per run in SYS-105, with further
  hosts only counted and summarised in the last item.

## Next

Owner:

- Nothing has to be merged by hand before the stories start.
- Build `b42-egress:dev` on the host after the deploy. Once `limit-wiring` is
  deployed, no step starts without it. The README note comes only with
  `limit-proof`, so build the image when `limit-wiring` ships.
- Several stories touch protected paths, so their merges wait for you.
- That Claude Code and the build tools work through the proxy is first seen on
  a real host. `limit-proof` checks the limit, not the tools.

# Handoff: Cut #184

## State

- `docs/features/184/stories.toml` holds 10 stories, F184.1 to F184.10, with
  the same ids and numbers as before. ADR-0038 and ADR-0039 are unchanged.
- The owner's three findings:
  1. New crates: moved to a preparation change on main (see `## Next`).
  2. New `push_branch` argument: moved to the same change. So are the new
     struct fields that existing code builds, which had the same problem.
     `push-gate` needs no `changes_tests` any more.
  3. Cap of 10 items: SYS-105 is **not yet changed**. Cut may commit only the
     plan and this handoff. `refusal-report` adds the sentence to SYS-105, and
     its spec quotes the text.
- The preparation change does not exist yet. Cut did not write it.
- `scanner`, `agent-facts` and `settings-and-kind` can start at once after it.
  `push-gate` now waits only for `scanner`.
- SYS-100 to SYS-106 are each built by at least one story.
- Decided from reading only. Nothing was built, run or tried.

## Assumptions

- ASSUMPTION: the preparation change is an ordinary pull request outside the
  plan, opened by someone the owner asks, and merged by the owner.
- ASSUMPTION: its list of dependencies covers what the tests need. A missing
  dev-dependency would stop a Test step, as a Test commit cannot add it. A
  Build step can add other dependencies inside its `paths`.
- ASSUMPTION: the other new things can be written as SYS-68 stubs (trait
  methods, types, functions), judged from `stubs.rs` and not tried.
- ASSUMPTION: "counted and summarised in the last item" means the tenth item
  of the run states how many further hosts were refused.
- ASSUMPTION: `proxy` waits for `scanner` because both change `bureau42.toml`,
  `repo_policy.rs` and may change `Cargo.lock`.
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
  findings of the Check step: the new crates, the `push_branch` signature, and
  the cap of 10 new refused-host items per run in SYS-105, with further hosts
  only counted and summarised in the last item.

## Next

Owner: have the preparation change made and merge it into main **before any
story starts** (safest: before you approve this plan). Without it the Test
steps cannot pass. It changes no behaviour, and CI must be green on it.

Crates and dependencies:

- New `crates/b42-scan`: `Cargo.toml` and a `src/lib.rs` with only a doc
  comment. Dependencies `anyhow`, `base64`, `thiserror`; dev `tempfile`.
- New `crates/b42-egress`: the same two files. Dependencies `anyhow`, `serde`,
  `serde_json`, `tokio` with `net`, `io-util`, `time`, `macros`, `process` and
  `rt-multi-thread`.
- Root `Cargo.toml`: both in `[workspace.dependencies]`; `Cargo.lock` updated.
- `b42-wire` depends on `b42-scan`; `b42-bug` on `b42-scan` and `b42-agent`;
  `b42-runner` on `b42-egress`, and as dev-dependency on `b42-agent-codex`;
  `b42-acceptance` on `b42-scan` and `b42-egress`.

Types and signatures:

- `b42_agent::Logins`: the secret values a run got. `Default`, `Clone`,
  `new(Vec<String>)`, `values()`, and a `Debug` that prints no value, with its
  test.
- `CodeHost::push_branch` takes `logins: &Logins` as a further argument.
  `GitHub` and the fake ignore it.
- `StepOutcome` and `StepResult` get `logins: Logins`, empty wherever they are
  built. Every `push_branch` caller in `b42-bug` and `b42-feature` passes
  `&res.logins`.
- Existing calls in `b42-wire/tests/push.rs` and `untrusted.rs` pass
  `&Logins::default()`.
- `Launch.env` and `ContainerSpec.env`: `Vec<(String, String)>`, extra
  variables for the container. Adapters leave it empty; the runner copies
  `Launch.env` into the spec; `DockerCli` ignores it.
- `ContainerSpec.allowed_hosts`: `Vec<String>`, empty and unused.
- The `ContainerSpec` literals in the runner's tests get the two new fields.

Also for the owner:

- Build `b42-egress:dev` on the host after the deploy. Once `limit-wiring` is
  deployed, no step starts without it. The README note comes only with
  `limit-proof`, so build the image when `limit-wiring` ships.
- Several stories and the preparation change touch protected paths, so their
  merges wait for the owner.
- That Claude Code and the build tools work through the proxy is first seen on
  a real host. `limit-proof` checks the limit, not the tools.

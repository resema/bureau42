# Handoff: Shape #230

## State

- Wrote `docs/features/230/feature.md` (vision, assumptions, four demo
  scenarios).
- Added StR-91, StR-92 and SYS-160 to SYS-169.
- Reused StR-31, StR-32, SYS-15, SYS-29, SYS-38, SYS-44, SYS-45, SYS-101 and
  SYS-103.
- Rerun after Check: all three findings fixed. The intent now names what it
  narrows (SYS-15, SYS-38, SYS-44, SYS-45, SYS-101), says it amends ADR-0009,
  and names both chat panes.
- Docs only. No code, test or ADR changed, and the guide and the template
  adapter are not written. Nothing was run or tested.
- Seen in the code at `7878d5d`:
  - `crates/b42/src/main.rs` follows a run with Claude's adapter, and
    `crates/b42` is the only crate outside the registry and the adapters that
    names an adapter in shipped code. `b42-runner`, `b42-wire` and
    `b42-acceptance` name one as a dev-dependency.
  - `step_runs` is written with no agent (`crates/b42-runner/src/runner.rs`).
  - `plan_agent()` always returns Claude, so Claude's window holds every run.
  - `b42-agent` holds `AGENT_HOME = "/home/claude"`.
  - The Codex adapter has all four capabilities off and refuses an interactive
    run.
  - In `crates/b42-herdr`, `layout.rs` starts `claude` in two panes, `chat`
    and `plan-chat`; no run pane title naming Claude was found, although the
    issue says pane titles are Claude's.
  - The Codex adapter records a `plan_usage` of 0 per run
    (`b42-agent-codex/src/decode.rs`); SYS-166 asks for none.
- Disagreements between documents and code:
  - `docs/design/codex-cli-adapter.md` puts `[agent]` in `bureau42.toml`; the
    code reads the host's settings file only. The feature follows the code.
  - The same design says the guard falls back to an estimate for a CLI without
    plan readings; SYS-38 (owner, 2026-12-26) forbids estimates. The feature
    follows SYS-38 and gives such a CLI no window.
- Not in the clone: `b899f41`, #229, F190, ADR-0053, ADR-0054, the Codex spike.

## Assumptions

- ASSUMPTION: #229 and F190 land first and are used as they are.
- ASSUMPTION: a CLI without usage readings runs with no plan window and counts
  in no other window; no pu or dollars are estimated for it.
- ASSUMPTION: a CLI without interactive mode runs headless instead of failing.
- ASSUMPTION: a CLI without permission prompts has every tool allowed inside
  its container.
- ASSUMPTION: the adapter declares the CLI's hosts and login forms.
- ASSUMPTION: the fake's registry arm exists in test builds only.
- ASSUMPTION: the container user becomes `agent`.
- ASSUMPTION: both chat panes, `chat` and `plan-chat`, stay Claude Code.
- ASSUMPTION: SYS-164 amends ADR-0009; SYS-166 narrows SYS-15, SYS-38 and
  SYS-45.
- ASSUMPTION: the CI check leaves tests and dev-dependencies alone.

The full list is in `feature.md`.

## Owner answers

The issue's words, owner, 2026-12-28: "I also want to be able to extend with a
third or forth cli like codex, claude. There shall be an easy way to expand
b42." And: "I also do not want a vendor lock in!" Proof with a fake CLI (owner,
2026-12-28).

## Next

For the owner, at T1:

- The main guess: a CLI without usage readings is held by no plan window. It
  can then spend without limit until the CLI itself reports one. SYS-166
  narrows SYS-38, your decision. Its runs are also missing from the pu, dollar
  and budget figures (SYS-15, SYS-45 narrowed). This covers Codex too, as far
  as its adapter has no usage readings.
- The second: a CLI without permission prompts never asks you (SYS-165).
- A CLI without interactive mode runs headless, which amends ADR-0009
  (SYS-164).
- Both chat panes stay on Claude Code. If "no lock-in" covers them too, that
  needs a requirement of its own.

For Design and Cut:

- Check what #229 and F190 built before cutting stories; parts of SYS-161,
  SYS-162 and SYS-166 may already hold.
- The demo needs two things that conflict at first sight: the fake is not
  shipped, yet needs a registry arm. A test-only Cargo feature is one way.
- A test build's daemon is needed for the live demo; CI needs a way to run the
  fake without Docker, or a job that has it.
- Today the run pane manager picks attach or follow by whether the run has a
  session id (`runner.rs`); SYS-164 and SYS-167 touch that.
- Renaming the container user touches both images and `AGENT_HOME`.
- Expect `ask` paths: `images/**`, `**/Cargo.toml`, `.github/**`,
  `crates/b42-runner/src/runtime.rs`, and the Claude adapter's `launch.rs`.

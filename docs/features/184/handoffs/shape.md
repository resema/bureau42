# Handoff: Shape #184

## State

- Wrote `docs/features/184/feature.md` (vision, assumptions, eight demo
  scenarios).
- Rerun after the Check step: SYS-101 now gives a Codex step, and no other, the
  API of Codex's vendor as a built-in entry (ADR-0016). It had named only
  Anthropic, GitHub and the registries, so a Codex step would have been
  refused. The feature text and one new scenario say the same.
- Added StR-31 to StR-33 and SYS-100 to SYS-106.
- Reused SYS-9, SYS-10, SYS-30, SYS-61 and SYS-67.
- Read the issue, the requirements and parts of the code and documents. No
  code, test or ADR changed. No tests were run.
- Today `DockerCli::run_args` (`crates/b42-runner/src/runtime.rs`) sets no
  network option, and the login goes into the container as an environment
  variable.
- The lanes push a step's result from the daemon through `push_branch`
  (`crates/b42-wire/src/github.rs`). I found no token scan there.
- `b42-postgres` runs the test database inside the step container, according to
  `images/agent-rust/Dockerfile` and `bureau42.toml`.

## Assumptions

- ASSUMPTION: an allowed place can still receive data, for example with a
  token that an injected prompt brings along. A host list does not stop that.
- ASSUMPTION: a Docker network with no route out and a proxy, not a firewall.
- ASSUMPTION: the list is in the host's `~/.config/bureau42/config.toml`, one
  for all repositories, widened only by editing it.
- ASSUMPTION: the built-in list includes PyPI, besides what the issue names.
- ASSUMPTION: the demo repository gets the same list.
- ASSUMPTION: the host for a Codex step is `api.openai.com`, with the API key
  login. No real Codex run has confirmed it.
- ASSUMPTION: the test database is the one inside the container; the host is
  closed.
- ASSUMPTION: attempts that bypass the proxy are refused but not reported.
- ASSUMPTION: a stopped push has no override.
- ASSUMPTION: GitHub text sent without a push (comments) is not scanned.

The full list is in `feature.md`.

## Owner answers

none

## Next

For the owner, at T1:

- The list does not close every way out. GitHub, the registries and Anthropic's
  API accept uploads from whoever holds a token for them. Closing that needs
  more than host names, for example a proxy that reads the traffic, or keeping
  the login out of the container. Say if you want either.
- You asked that a refused connection be reported. With this design only
  attempts that go to the proxy are.
- CI on GitHub runs code that agents wrote, with open network. This feature
  does not limit it. Check what secrets CI can see before the repository goes
  public.
- The steps hold no GitHub token as far as `runtime.rs` shows. A step may then
  need less of GitHub than the list allows; you asked for GitHub, so it is on.

For Design and Cut:

- `runtime.rs`, `github.rs`, `images/**` and `compose.yaml` are `ask` paths.
- Acceptance tests run in a step container and in CI (SYS-47). A step
  container has no Docker, so the three network scenarios and the test database
  one need a fake there, or a test that runs where Docker is. A fake does not
  show that a real container is shut in.
- The scan must cover every caller of `push_branch`; putting it inside the
  GitHub `push_branch` does that. The step's clone starts at depth 1, so the
  range of new commits needs care (a Rebase step merges history).
- The login can change between a run's start and its push; scan for the value
  the run got.
- Claude Code, cargo, uv, npm and git must take the proxy settings, and
  `localhost` must stay outside them. Not tried.
- Claude Code may call hosts for telemetry or updates. Refusing them must not
  break a run or fill the Inbox; turn them off where it can be done.
- `b42 run` (`crates/b42-runner/src/cli.rs`) also starts containers and needs
  the same limit.
- The list now differs between a Codex step and any other, so the proxy has to
  know which container asks, or each list needs its own proxy.

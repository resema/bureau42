# Handoff: Design #184

## State

- Wrote ADR-0038 (a network and a proxy per run) and ADR-0039 (the daemon's
  own scan as part of the push), both proposed.
- New arc42 files `03-context.md` and `07-deployment-view.md`; added to
  sections 5, 6 and 8. Section 4 is unchanged.
- Decided from reading only. No code, test or requirement changed; nothing
  was run or tried.
- Today `DockerCli::run_args` sets no network option, and all pushes of steps
  go through `GitHub::push_branch`.

## Assumptions

- ASSUMPTION: one internal network and one proxy container per run, not a
  firewall and not a shared proxy.
- ASSUMPTION: the proxy and the scanner are our own code (`b42-egress`,
  `b42-scan`), not Squid or gitleaks.
- ASSUMPTION: the list is `allowed_hosts` in the host's settings file, exact
  names only, port 443 only.
- ASSUMPTION: the demo repository's tests run in its step containers and get
  the same list.
- ASSUMPTION: Docker Engine 26 or later forwards no name lookups from an
  internal network, and such a network reaches no service of the host.
- ASSUMPTION: Claude Code, cargo, uv, npm and git take the proxy settings, and
  Claude Code's other traffic can be turned off
  (`CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC`).
- ASSUMPTION: CI can run Docker tests and sets `B42_DOCKER_TESTS`.
- ASSUMPTION: a step refused for want of the limit says why in the error and
  the log, with no Inbox item (SYS-102).
- ASSUMPTION: naming the settings line in a `refused` item does not break
  SYS-30 ("shall not refer the owner to a file").

## Owner answers

none

## Next

For the owner:

- After the deploy, build the new image `b42-egress:dev` (section 7). Until
  then no step starts.
- SYS-30 and SYS-105 pull apart: the only way to allow a host is to edit a
  file, and the item has to say so. Say if you want a command instead.
- A retry after a stopped push runs the whole step again, also when the scan
  only failed to reach GitHub.
- An allowed place can still receive data; see section 8.

For Cut and Build:

- Code and docs disagree today: `b42-agents` reads an `[agent]` table from
  `$B42_CONFIG`, but `b42-store/src/settings.rs` refuses unknown fields, so
  one file with both is invalid for the usage limit. The slice that adds
  `allowed_hosts` must let `Settings` accept `agent`.
- `push_branch` changes its signature; each caller in `b42-bug` and
  `b42-feature` must turn `PushStopped` into its exception. A caller that
  only passes the error on would rerun into SYS-9's refusal.
- Protected (`ask`) paths touched: `runtime.rs`, `trusted.rs`, `github.rs`,
  `lane.rs`, `story.rs`, `accept.rs`, `rebase.rs`, `images/**`, `Cargo.toml`,
  migrations, `.github/**`.
- Check early that a real container is shut in and that the tools work through
  the proxy; neither was tried.

# ADR-0068: An adapter declares its CLI's facts and is found by name

- Status: proposed (design of feature #230); extends
  [ADR-0016](ADR-0016-agent-cli-adapter-seam.md). Everything here is
  `ASSUMPTION` until the owner approves the design.
- Requirements: SYS-160 to SYS-163, SYS-168, SYS-169

## Context

ADR-0016 says a third CLI is "one new crate and one registry line". The code
is not there yet. The binary `b42` renders every run with Claude's adapter,
the runner holds Claude's default model, the daemon reads only Claude's plan
usage, and the registry can only build the adapters the settings name. The
owner wants a further CLI added by a guide, in a few known places (StR-91),
with no lock-in (StR-92).

## Decision

1. **All facts of a CLI are methods of `AgentCli`.** Beyond what ADR-0016
   lists, these are its default model and effort, the hosts it needs, the
   forms its login can take, its capabilities and how its plan usage is read.
   A method whose wrong default would weaken a limit (hosts, login forms) has
   no default.
2. **The registry is one list, one line per adapter.** Names come from
   `AgentCli::id`. It offers a lookup by name that does not depend on the
   settings.
3. **A run is read through the agent in its row**, never through the current
   routing. A row without an agent is from before the column and reads as
   Claude. A name the build does not know shows the raw transcript lines and
   no plan figures.
4. **Adapter crates are `crates/b42-agent-<name>`.** Only the registry may
   name one in shipped code or in a non-dev dependency. A test in the CI job
   `rust` reads the manifests and the sources and fails with file and crate.
5. **A template adapter, `crates/b42-agent-template`**, is a workspace crate
   that passes the contract and is in no registry.
6. **One container user `agent`** with home `/home/agent`, for every CLI.
7. **A test-only adapter is behind a Cargo feature of the registry** (the fake
   CLI). Release builds (`b42 deploy`) enable no feature.

## Rejected

- Adapters loaded at run time, or described by a config file: decoders and
  launch files are code, and a plug-in interface is a second seam.
- One container user per adapter: an image holds several CLIs.
- A `grep` step in the workflow: a Rust test runs for the step agents too,
  before they commit.

## Consequences

- Adding a CLI touches its crate, one registry line with its dependency, one
  install step per agent image, one settings entry and its Keychain item.
- The registry crate names its adapters by path in its own manifest, so the
  root `Cargo.toml` is no further place to edit.
- Images and daemon change the home together; the images are rebuilt with
  this feature.

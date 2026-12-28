# 7. Deployment view

This file so far holds only what feature #184 changes (ADR-0038) and what
feature #230 changes (ADR-0068). All names and values are `ASSUMPTION`.

## One run on the host

```text
host (macOS)
  b42d  --docker CLI-->  Docker
  ~/.config/bureau42/config.toml   (not mounted anywhere)

Docker
  network b42-run-<id>   internal, no route out
    b42-run-<id>          step container, mounts work, context, home
    b42-run-<id>-egress   proxy, alias `egress`, port 3128
  network bridge          route out; only the proxy of the two is on it
```

The proxy container runs as a user without rights, with a read-only file
system, all capabilities dropped, a memory limit and no mount. It gets its
list as arguments. It carries the label `b42.egress` and so does the run's
network, so leftovers can be found.

The step container gets `HTTPS_PROXY`, `HTTP_PROXY` and their lower-case
forms set to `http://egress:3128`, and `NO_PROXY=localhost,127.0.0.1,::1`.

## Image

`b42-egress:dev` is built on the host from the repository root, as the
binary is compiled from the workspace:

```text
docker build -t b42-egress:dev -f images/egress/Dockerfile .
```

It is started with `--pull=never`, like every `b42-` image. `b42 deploy`
builds no image today, so the owner builds this one before the first step
after the deploy, and again when `b42-egress` changes.

## Settings

```toml
# ~/.config/bureau42/config.toml (or $B42_CONFIG)
allowed_hosts = ["example.com"]   # added to the built-in list
```

## Agent images and a further CLI (#230)

All of this is `ASSUMPTION` (ADR-0068).

`images/agent` and `images/agent-rust` hold every shipped CLI, one install
step each, with an exact pin. Both run as the user `agent` (uid 1000) with home
`/home/agent`, which the runner sets and mounts. The owner rebuilds both when
this feature is deployed.

`images/agent-fake` is for tests and the demo only:

```text
docker build -t b42-agent-fake:dev -f images/agent-fake/Dockerfile .
```

It is the agent image plus the fake CLI's script. The demo names it in
`B42_AGENT_IMAGE` and runs a test build of `b42` and `b42d`.

On the host a further CLI needs its settings entry and its Keychain item:

```toml
[agent.steps.reproduce]
agent = "fake"
```

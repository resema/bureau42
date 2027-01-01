# 3. Context and scope

This file so far holds only what features #184 (ADR-0038, ADR-0039) and #209
(ADR-0065) change. All of it is `ASSUMPTION` until the owner approves the
design.

## Who can give bureau42 work (#209)

| Partner | Gives | Acted on when |
| --- | --- | --- |
| Owner | issues, `b42 adopt` | always |
| Anyone else | issues and edits on GitHub | the owner adopted the text |

`b42 adopt` runs on the owner's host and reads GitHub with the owner's `gh`
login. The daemon reads, beside each issue, who wrote it and who changed its
title and body. A step container cannot reach the database, so it cannot adopt.
It can reach GitHub, so an agent can still read any issue there; bureau42
itself hands it only accepted text.

## What a step container can reach

(F184 dropped by the owner, 2026-12-30; not built)

```text
            step container
                 | HTTPS only, through the run's proxy
                 v
   Anthropic API (Claude step)   api.openai.com (Codex step only)
   GitHub hosts                  crates.io, npm and PyPI hosts
   hosts the owner added

   refused: every other host, the host machine, the live database,
            other containers
```

The test database of a step runs inside the step container and is reached on
`localhost`, past the proxy.

| Partner | From a step | From bureau42 |
| --- | --- | --- |
| Agent vendor's API | that run's vendor only | plan usage, as before |
| GitHub | listed hosts | pushes, each scanned first |
| Package registries | listed hosts | none |
| Owner | none | Inbox: refused host, stopped push |
| Owner's settings file | none | read at each run start |

Not limited: image builds, the daemon, the plan chat, the owner's shell and CI
on GitHub.

## A further agent CLI (#230)

`ASSUMPTION` until the owner approves the design (ADR-0068 to ADR-0070).

The agent CLI and its vendor are an exchangeable partner. In the picture above,
the vendor's API is whatever hosts the adapter of that step names; no vendor is
listed outside its adapter. This replaces the two named APIs there.

| Partner | Gives | Gets |
| --- | --- | --- |
| Any agent CLI | output lines, tokens, maybe plan usage | prompt, pack |
| Its vendor | the model | that step's login and requests |
| Whoever adds a CLI | adapter, install step, settings entry | the guide |

The owner's chat panes stay on Claude Code.

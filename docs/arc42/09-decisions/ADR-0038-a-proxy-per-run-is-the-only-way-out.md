# ADR-0038: A proxy per run is a step container's only way out

- Status: rejected: F184 dropped by the owner, 2026-12-30; its requirements are
  deprecated
- Requirements: StR-31, StR-33; SYS-100, SYS-101, SYS-102, SYS-105
- Extends: ADR-0016 (two more facts an adapter owns)
- ASSUMPTION: everything below; the owner asked only for the limit, the list
  and the report (issue #184)

## Context

A step container holds the agent's login and runs with Docker's default
network: it may connect anywhere (`DockerCli::run_args`). The allowed places
are known by host name, their addresses change, and a step run by Codex has
one entry more than any other step (SYS-101). A refusal must name the
repository, step and run (SYS-105), so whatever refuses must know who asks.

## Decision

1. **Each run gets its own internal Docker network** (`--internal`, no route
   out) with two containers on it: the step container and a proxy. The proxy
   is also on a network with a route out. No step container shares a network
   with another.
2. **The proxy is bureau42's own**, a small program in the crate `b42-egress`,
   in the image `b42-egress:dev`. It does one thing: HTTP `CONNECT` to port
   443 of a host name that is on its list. Everything else it refuses.
3. **It judges the name before it resolves it**, so a refused name causes no
   name lookup. It refuses IP addresses as targets. It resolves a listed name
   once, refuses loopback, private, link-local, shared (100.64/10), multicast
   and unspecified addresses, and connects to the address it checked. So a
   listed name cannot lead to the host machine or the live database.
4. **The list is fixed when the proxy starts**: the runner's built-in entries
   (GitHub and the registries), the adapter's API hosts
   (`AgentCli::api_hosts`, ADR-0016) and the owner's `allowed_hosts` of the
   host's settings file. Entries are exact host names, without wildcards.
5. **The proxy reports on its standard output**, one JSON line per refusal.
   The runner, which knows the repository and run, reads these lines and
   raises the Inbox items. The proxy has no database, no mount and no secret.
6. **`DockerCli` owns the network and the proxy**, so every way of starting a
   step container (headless, interactive, `b42 step run`) is limited. If any
   part fails to come up, no step container starts.

## Alternatives

- **Firewall rules on addresses**: the addresses behind the names change, and
  on macOS the rules would live in Docker's VM. Rejected.
- **One shared proxy**: it must tell the callers apart to give Codex its entry
  and to name the run, which needs a credential per run or a table of
  addresses, and step containers would share a network. Rejected.
- **An off-the-shelf proxy** (Squid, tinyproxy): the rules of point 3 and the
  report format become configuration and log parsing, and the refusal rules
  cannot be tested without Docker. Rejected. The price is our own network
  code on the security boundary.
- **A proxy that reads the traffic** (own certificate authority): it could
  also stop uploads to allowed places, but it holds every secret in clear and
  needs rules per service. Not now.

## Consequences

- A limit on hosts is not a limit on data: an allowed place can receive it.
  TLS passes through unread, so a host behind a shared front (CDN) may also
  lead to another site of that front.
- A program that ignores the proxy settings finds no route. Nothing sees the
  attempt, so no item is raised.
- One more container and network per run, both removed with the run and, for
  lost runs, at the daemon's start.
- A new image must be built on the host before the first step after the
  deploy. Without it every step is refused (SYS-102).
- It relies on Docker not forwarding name lookups from an internal network
  (ASSUMPTION: Docker Engine 26 or later; not tried).

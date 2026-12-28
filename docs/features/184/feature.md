# Step containers reach only what their step needs

Before bureau42 becomes public, a prompt that an agent reads must not be able
to send the owner's Claude login or other data away. A step container connects
only to the places on an allowed list. bureau42 scans every push of a step for
tokens and keys and stops the push that carries one. The Inbox says what was
refused or stopped, so the owner widens the list only on purpose.

Serves: StR-31, StR-32, StR-33
Reuses: SYS-9, SYS-10, SYS-30, SYS-61, SYS-67

## Assumptions

What the limit does not stop:

- ASSUMPTION: the owner accepts that an allowed place can itself receive data.
  An injected prompt that brings its own token could send data to GitHub, a
  package registry or Anthropic's API. The limit is by host name only; it does
  not read the encrypted traffic, and no scan sees what a container sends.
- ASSUMPTION: the Claude login stays inside the step container, as today. This
  feature limits where it can go and does not take it out of the container.
- ASSUMPTION: the scan finds a secret written as it is, or in base64, hex or
  URL encoding. A secret that is split, encrypted or encoded otherwise passes.

How the limit is built:

- ASSUMPTION: step containers join a Docker network with no route out, and one
  proxy on that network is their only way out. The proxy lets through only
  HTTPS to a listed host name. A firewall on addresses is not used, because the
  addresses behind these names change.
- ASSUMPTION: a program that ignores the proxy settings is refused too, but its
  attempt is not reported, because the proxy never sees it. Name lookups for
  other places are not answered either.
- ASSUMPTION: the limit holds for every step container, headless or
  interactive, from its start to its end. Image builds, the daemon, the plan
  chat, the owner's shell and CI on GitHub are not limited.
- ASSUMPTION: when the network or the proxy cannot be set up, no step starts.

The list:

- ASSUMPTION: the list is kept on the host, in
  `~/.config/bureau42/config.toml`, outside every repository and container. It
  is not in `bureau42.toml`, because on the demo project a change there could
  merge without the owner. A change holds from the next run, with no restart.
- ASSUMPTION: the list starts with `api.anthropic.com`; `github.com`,
  `codeload.github.com`, `raw.githubusercontent.com`,
  `objects.githubusercontent.com`, `release-assets.githubusercontent.com`;
  `crates.io`, `index.crates.io`, `static.crates.io`; `registry.npmjs.org`;
  `pypi.org` and `files.pythonhosted.org` (the demo project is Python). That
  Claude Code needs no other host to run a step is not confirmed.
- ASSUMPTION: the owner's entries are added to this list. They are the same for
  all repositories and all step kinds.
- ASSUMPTION: a step run by Codex (ADR-0016) also reaches its vendor's API,
  `api.openai.com`, and only such a step gets that built-in entry. That a run
  with an API key needs no other host of that vendor is not confirmed.
- ASSUMPTION: the owner widens the list by editing the file. No Inbox answer
  changes it.
- ASSUMPTION: "bureau42's own test database" is the Postgres that
  `b42-postgres` starts inside the step's container. It needs no entry. The
  live database, the host and other containers are refused.
- ASSUMPTION: the test containers of the demo repository get the same list:
  its tests run inside its step containers. Its CI on GitHub is not limited.

The scan:

- ASSUMPTION: it reads everything the remote does not have yet: each new
  commit's changes, not only the last state, with file names, commit messages,
  author names and the branch name.
- ASSUMPTION: it looks for the run's login first (and Codex's, for a Codex
  run), then for known forms: Anthropic, OpenAI, GitHub, npm, crates.io, PyPI
  and AWS tokens, and private key blocks.
- ASSUMPTION: there is no way to let a stopped push through, and no list of
  exceptions. A made-up key in a test that has a known form is stopped too.
- ASSUMPTION: a pull request's description is built from commits and handoffs
  (SYS-32), so scanning them covers it. Comments and other text that bureau42
  sends to GitHub without a push are not scanned.

The Inbox:

- ASSUMPTION: one item per repository and refused host, with no second one
  while it is open. It does not stop the run, which fails or goes on by itself.
  Its only answer is `ok`.
- ASSUMPTION: a stopped push is an exception of that step. It names the kind
  of secret, the commit, the file and the line, and never the value. It offers
  to run the step again or to drop the work.

## Acceptance demo

Scenario: a place on the list and one that is not

- Given the daemon runs with the default list and a step container has started
- When it requests `https://index.crates.io` and `https://example.com`
- Then the first is answered and the second is refused
- And the Inbox has one item that names `example.com`, the repository and run

Scenario: only a Codex step reaches Codex's vendor

- Given the default list, one step run by Codex and one run by Claude Code
- When each step container requests `https://api.openai.com`
- Then the Codex step is answered and the Claude Code step is refused

Scenario: the owner widens the list

- Given `example.com` was refused and reported
- When the owner adds it to the list and the next step container requests it
- Then the request is answered and no new item is raised

Scenario: no way around the proxy

- Given a step container has started
- When it connects without the proxy to an address and to the live database
- Then both connections fail

Scenario: the test database still works

- Given a step container of a Rust repository
- When it runs `b42-postgres` and then the repository's tests
- Then the tests reach the database and pass

Scenario: the Claude login is not pushed

- Given a step whose commit writes the run's Claude login into a file
- When bureau42 is about to push the step's commits
- Then the remote gets no new commit and no new branch
- And the Inbox names the Claude login, the file and line, not its value

Scenario: a token removed in a later commit

- Given a step that adds a GitHub token in one commit and removes it in another
- When bureau42 is about to push the step's commits
- Then the push is stopped and the Inbox names the first commit

Scenario: a clean push goes through

- Given a step whose commits hold no token or key
- When bureau42 pushes them
- Then the branch is on the remote and no item is raised

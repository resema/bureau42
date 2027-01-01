# Kimi 3 runs bureau42's steps as a third agent CLI

The owner routes any step they choose to Kimi 3, in the `[agent]` table of
`config.toml`, beside Claude and Codex. Kimi 3 comes in as one more adapter
under the contract of F230. It has a limit and a cost of its own, so its
spending stops only Kimi runs, and the owner sees it beside the other two.

Serves: StR-31, StR-32, StR-51, StR-91, StR-92, StR-121, StR-122, StR-123
Reuses: StR-31, StR-32, StR-51, StR-91, StR-92, SYS-101, SYS-103, SYS-104,
SYS-121, SYS-123, SYS-160, SYS-161, SYS-164, SYS-165, SYS-166, SYS-167,
SYS-168, SYS-169

## Assumptions

The CLI (Design finds these out and records them):

- ASSUMPTION: Kimi 3 (Moonshot AI) has a command-line agent that runs headless
  in the step container, installs at an exact version in the agent images and
  takes an API key from an environment variable. If it does not, the feature
  cannot be built as described and goes back to the owner.
- ASSUMPTION: from general knowledge, not checked against any source: Moonshot
  publishes a CLI called `kimi` (Kimi CLI or Kimi Code). Its name, version,
  model name, run modes, session id, transcript, usage output, login and API
  hosts are all unconfirmed.
- ASSUMPTION: the agent's id in `config.toml` and in a run's record is `kimi`.
- ASSUMPTION: a run of it reports its tokens. F230 assumes every adapter does,
  or the step budget cannot hold.

Billing and limit:

- ASSUMPTION: Kimi 3 is billed per token on the owner's API key. Its limit is
  then a money budget per month and per day, as for Codex (ADR-0070).
- ASSUMPTION: if it is sold as a plan instead, the limit is its own plan window
  where the CLI reports usage, and SYS-193 to SYS-195 are rewritten.
- ASSUMPTION: without a monthly budget in the settings file the monthly budget
  is $10, as for Codex, and without a daily one there is no daily limit.
- ASSUMPTION: the owner enters Kimi's prices in the settings file. bureau42
  ships no price list. Design names the keys.
- ASSUMPTION: the expected spend of a step, a run that reports no tokens, and
  the calendar day and month follow the rules of F190 for Codex.
- ASSUMPTION: a rate limit, an empty account or an account limit that Moonshot
  reports is handled as for Codex today: the step fails. A usage limit that the
  CLI reports as one makes Kimi runs wait (ADR-0070).

The key:

- ASSUMPTION: "account: the owner's login" means the item is stored with
  `security add-generic-password -s bureau42-kimi-api-key -a "$USER" -w`,
  which asks for the value, and is found by its service name as Codex's is.

What it builds on:

- ASSUMPTION: F230's story `seam` is merged. The clone has its adapter methods
  (`defaults`, `api_hosts`, `login_forms`, `billed_per_token`).
- ASSUMPTION: the rest of F230 is not all in the clone. The registry is still a
  `match` with one arm per CLI, and the budget, its settings keys and its spend
  query name Codex only. F230's story `limits` keys the budget by agent id.
  This feature needs that story first, or else builds that part itself, once.
- ASSUMPTION: the step containers' proxy (SYS-100 to SYS-102) is not built: no
  code outside the adapters reads `api_hosts`. The adapter declares Kimi's
  hosts and login forms all the same, and this feature builds no proxy.

Scope:

- ASSUMPTION: only the `[agent]` routing picks Kimi. No step falls back to or
  from it when a limit is full.
- ASSUMPTION: the `decide` step stays on Claude, and so do the owner's two chat
  panes.
- ASSUMPTION: where the CLI has a chat that bureau42 can follow, a Kimi run is
  a live chat in its run pane when interactive runs are asked for, as the owner
  wants for every agent (2026-12-28). Otherwise it runs headless (SYS-164).
- ASSUMPTION: "codex milestone" in the owner's words is the milestone that
  holds the Codex features. The owner puts the feature into it.

## Acceptance demo

Before the scenarios: a demo repository is registered, the Kimi key is in the
Keychain, the settings file has a price for the Kimi model and routes
`reproduce` to `kimi`.

Scenario: Kimi runs a step

- Given the settings above and room in the Kimi budget
- When a bug is filed on the demo repository
- Then its reproduce run goes on Kimi and pushes `bug/<issue>` with a red test
- And the run names `kimi` and marks its dollar estimate when tokens are absent

Scenario: the Kimi budget is used up

- Given a daily Kimi budget of $0 and room in Claude's window
- When a reproduce step and a Shape step are due
- Then Shape starts, reproduce waits, and the log names the Kimi budget

Scenario: a full Claude window does not hold Kimi

- Given Claude's window is full
- When a bug is filed
- Then its reproduce run starts on Kimi

Scenario: no key, no run

- Given no Keychain item `bureau42-kimi-api-key`
- When a reproduce step is due
- Then no container starts, and the owner is told which item is missing

Scenario: the key stays out

- Given a finished Kimi run
- When the owner searches its run folder, pushed branch and log for the key
- Then the search finds nothing

Scenario: the cost on screen

- Given a finished Kimi run today
- When the owner opens the board and the cost pane and runs `b42 cost --line`
- Then all three show Kimi's spend against its budgets, beside Claude and Codex

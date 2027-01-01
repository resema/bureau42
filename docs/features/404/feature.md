# Plan login for agent CLIs

The owner chooses a subscription or API billing for each supported CLI.
Codex uses the ChatGPT login on the host. Kimi membership requires a
separate login implementation and a verified billing route.

Serves: StR-131, StR-132, StR-133
Reuses: StR-51, StR-52, StR-92, SYS-122, SYS-168

## Assumptions

- ASSUMPTION. Existing Codex setups keep API billing until changed.
- ASSUMPTION. A local limit counts starts over a rolling number of hours
  when the step stream reports no plan share. This narrows SYS-166.
- ASSUMPTION. The owner refreshes a file-backed login on the host.
  Work in the container can read the short-lived access token.
- The Kimi membership billing route is verified: the Kimi Code managed
  service on `https://api.kimi.ai/coding/v1`, billed by the membership,
  authorized by the OAuth access token of the host's file-backed login
  passed as the provider's `api_key_env` — a real `kimi -p` prompt ran
  this way on the owner's machine and in the agent image, 2027-01-01.
  The Kimi plan route lives in `b42-agent-kimi` (`KimiAgent::plan`), like
  Codex's (design `docs/design/kimi-cli-adapter.md` §4). ASSUMPTION: the
  access token lives as long as a run; nothing refreshes it inside the
  container.

## Acceptance demo

Scenario: Parallel starts

- Given Codex plan login with two starts per five hours and no API key
- When three independent Codex steps request a start together
- Then two start with private logins and one waits
- And the host sign-in file is unchanged

Scenario: Limits on the board

- Given both starts have been taken
- When the owner opens the board, cost pane and cost line
- Then each shows two of two starts and a wait
- And Claude can start if its own window has room

Scenario: Login failure

- Given plan mode and an API-only login
- When a Codex step tries to start
- Then no container starts and no API spend is reserved

# Plan login for agent CLIs

The owner chooses a subscription or API billing for each supported CLI.
Codex uses the ChatGPT login on the host. Kimi membership requires a
separate login implementation and a verified billing route.

Serves: StR-131, StR-132, StR-133
Reuses: StR-32, StR-51, StR-52, StR-92, SYS-122, SYS-168

## Assumptions

- ASSUMPTION. Existing Codex setups keep API billing until changed.
- ASSUMPTION. A local limit counts starts over a rolling number of hours
  when the step stream reports no plan share. This narrows SYS-166.
- ASSUMPTION. The owner refreshes a file-backed login on the host.
  Work in the container can read the short-lived access token.
- ASSUMPTION. Kimi membership billing needs verification before enabling
  a plan route. A Moonshot API budget alone cannot establish membership.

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

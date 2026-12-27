# Claude and Codex runs in parallel, each with its own limit

The owner routes some steps to Claude and others to Codex, and both run at the
same time. Claude runs wait for Claude's plan window. Codex runs wait for a
money budget of their own. A full limit on one side stops no run of the other,
within the caps on work at once, and the board and the cost pane show both.

Serves: StR-51, StR-52, StR-53
Reuses: SYS-15, SYS-28, SYS-29, SYS-37, SYS-38, SYS-45, SYS-83

## Assumptions

The Codex limit:

- ASSUMPTION: it is a money budget per calendar day, in the host's time zone,
  not a number of runs at once and not a budget per month.
- ASSUMPTION: it is `codex_daily_budget_usd` in the file that holds
  `usage_limit_percent` (`~/.config/bureau42/config.toml`, or `$B42_CONFIG`).
  Without the key it is $10. At 0 no Codex run starts. A change counts from the
  next pass on, without a restart.
- ASSUMPTION: Codex reports tokens and no price, so the owner enters the prices
  in the same file, per model, in dollars per million tokens. bureau42 ships no
  price list:

  ```toml
  codex_daily_budget_usd = 10

  [codex_price."<model>"]
  input = 0.0         # the owner's figures, not real prices
  cached_input = 0.0
  output = 0.0
  ```

- ASSUMPTION: a step routed to Codex must name its `model`. Today it may name
  none, and Codex then picks one that bureau42 cannot price. A Codex run whose
  model has no price does not start, and bureau42 says why.
- ASSUMPTION: a new Codex run starts only if today's spend, the spend expected
  of the Codex runs in flight and that of the new run stay under the budget.
  With none in flight, today's spend alone decides. A run is never stopped for
  the budget, so a day can end above it.
- ASSUMPTION: the expected spend of a step is the 0.75 quantile of its last 20
  Codex runs with usage, and $1 when there is none, as SYS-38 does for Claude.
- ASSUMPTION: a Codex run that ended without reporting its tokens (killed by a
  timeout, crashed) counts at the expected spend, not at $0.
- ASSUMPTION: the spend is that of bureau42's own runs, computed from their
  tokens. It is not OpenAI's bill, and other use of the key is not in it.
- ASSUMPTION: a run belongs to the day it started on.
- ASSUMPTION: an error from OpenAI for a rate limit or an empty account stays a
  failed step, as today. Only bureau42's budget makes a Codex run wait.

Routing and fallback:

- ASSUMPTION: only the routing in `[agent]` decides which CLI runs a step. A
  Claude step never falls back to Codex while Claude's window is full, and a
  Codex step never falls back to Claude while the budget is used up. The
  design's later chooser (Q3) is not part of this.
- ASSUMPTION: routing stays per step name, for every repository, and is read
  when the daemon starts, as today.
- ASSUMPTION: #189 is merged first, so that one file can hold `[agent]`, the
  limit of Claude and the keys above.

Runs at once (the bug lane and the feature lane are decided, see below):

- ASSUMPTION: `story_cap` and the rule of Accept stay, and `story_cap` counts
  the runs of both CLIs together. So "in parallel" means across lanes, stories
  and repositories.
- ASSUMPTION: a story that only waits for a full limit takes no place of
  `story_cap` from a run of the other CLI. More than 3 stories can then be
  begun, but no more than 3 runs go on at once. This narrows SYS-37.
- ASSUMPTION: the feature cap (SYS-83, 2 features in `now`) stays as it is, and
  a feature that only waits for a full limit counts against it. So with two
  such features in `now`, no feature of `next` starts, also one whose Shape is
  routed to the CLI with room. Not counting them would let a full window empty
  `next` into `now`.

Interactive and headless runs:

- ASSUMPTION: `B42_RUN_MODE` acts on Claude runs only. With `interactive`,
  Claude runs keep their interactive panes (ADR-0009), and Codex runs run
  headless. Today the variable sets the mode of every step, and the Codex
  adapter refuses `interactive`, so every Codex step fails then.
- ASSUMPTION: a Codex run therefore takes no typing, asks for no permission and
  raises no permission item. Codex headless first is the owner's decision
  (2026-12-24, Q6 A of `docs/design/codex-cli-adapter.md`). ADR-0009 says that
  every agent step is an interactive Claude session and is not amended here.
- ASSUMPTION: the run pane of a Codex run follows it (SYS-29). The follow view
  reads Claude's output format, so it may show little; this feature does not
  change that.

The rest:

- ASSUMPTION: what holds both today still holds both: a deploy's hold (SYS-64),
  the same-input rule (SYS-9) and a settings file that is not valid (SYS-38).
- ASSUMPTION: the pu figures, the $4 per pu and the $200 monthly budget of
  SYS-45 stay Claude's. Codex dollars are shown apart and not added to them.
- ASSUMPTION: "the board" is the `b42 board` pane.
- ASSUMPTION: the cost line shows both limits too.
- ASSUMPTION: a real Codex run works with the API key in the Keychain item
  `bureau42-codex-api-key`. None has been recorded yet; the adapter was built
  from the documentation.

## Decided, and how it is today

The settings file. The `[agent]` table is read from the same file as the
settings, `~/.config/bureau42/config.toml` or the file `$B42_CONFIG` names, as
bug #189 asks (owner, 2026-12-27). Today the code reads `[agent]` from
`$B42_CONFIG` only (`crates/b42-agents/src/lib.rs`); #189 changes that.

Runs at once. Today, per repository: the bug lane runs one agent step at a
time; the feature lane (Shape, Check, Design, Cut) one; stories up to
`story_cap`, 3 by default (Test, Build, Resolve); Accept one per `built`
feature, outside that cap. Nothing limits the runs across repositories. The
bug lane and the feature lane stay at one step at a time for both CLIs (owner,
2026-12-27). So a running Claude step there still makes the next step of that
lane wait, also a Codex one.

The cost line. It is what `b42 cost --line` prints. The `runs` tab has no cost
line; it was removed on 2026-12-24 (`docs/design/UI-board-in-herdr.md`).
SYS-45 still places a one-line cost overview on the `runs` tab. This feature
does not change SYS-45; the disagreement is the owner's to settle.

## Acceptance demo

Before the scenarios: the settings file routes `reproduce` and `test` to Codex
with a priced model, the Codex key is in the Keychain, and a demo repository is
registered. "Claude's window is full" means `usage_limit_percent = 1` with a
current reading above 1 %.

Scenario: Codex starts while Claude's window is full

- Given Claude's window is full, and a bug whose next step is fix
- When a second bug is filed
- Then its reproduce run starts on Codex, and no fix run starts on Claude

Scenario: both run at once

- Given room in both limits, a bug at reproduce and a feature at Shape
- When the daemon makes its next pass
- Then the cost pane shows a Codex run and a Claude run going on together

Scenario: Claude stays interactive beside Codex

- Given `B42_RUN_MODE=interactive`, a bug at reproduce and a feature at Shape
- When the daemon makes its next pass
- Then the Shape pane takes typing, and the reproduce run goes on headless

Scenario: Codex runs take nothing from Claude's window

- Given a Codex run going on, and Claude's window just under its limit
- When a Claude step is due and no Claude run is going on
- Then the Claude run starts

Scenario: the Codex budget is used up

- Given `codex_daily_budget_usd = 0` and room in Claude's window
- When a reproduce step and a Shape step are due
- Then Shape starts, reproduce waits, and the log names the Codex budget

Scenario: waiting stories do not block Codex

- Given three stories waiting to Build on Claude, its window full, and one ready
- When the daemon makes its next pass
- Then the fourth story's Test run starts on Codex

Scenario: both limits on screen

- Given a finished Codex run today and a current reading of Claude's usage
- When the owner opens the board and the cost pane and runs `b42 cost --line`
- Then all three show Claude's window in percent and Codex's spend and budget

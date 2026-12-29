# ADR-0053: A limit per agent CLI

- Status: proposed (`ASSUMPTION`: the owner accepts it with the design). The
  two budget keys and the $10 default are the owner's (2026-12-27, #190).
- Builds on [ADR-0016](ADR-0016-agent-cli-adapter-seam.md); narrows the usage
  guard of
  [ADR-0013](ADR-0013-slice-prs-from-main-and-dag-scheduling.md) to Claude
- Requirements: StR-51 to StR-53, SYS-120 to SYS-128
  ([system.md](../../requirements/system.md))

## Context

Every run passes one guard, Claude's plan window, and every running run counts
as expected usage of it. A Codex run runs on an OpenAI API key billed per
token: it has no plan window, and Codex reports tokens and no price. No step
run records which CLI it ran on.

## Decision

1. **The adapter says how it is limited.** A capability, billed per token or
   not, picks the limit: the plan window, or a money budget. The runner and the
   scheduler do not branch on a CLI's name (ADR-0016).
2. **Every step run records its CLI** from its insert, default `claude`. Each
   limit counts only the runs of its CLI.
3. **The money of a run is on its row.** It is inserted with the expected
   spend and replaced by tokens times the price when the run reports tokens.
   The spend is the sum of these rows; there is no ledger of its own.
4. **Prices and budgets are the owner's**, in the host's settings file.
   bureau42 ships no price list, and a Codex step without a priced model does
   not start (`ASSUMPTION`).
5. **One admission lock** serves both limits and the deploy hold.
6. **The scheduler asks per step** through a gate, not once for the window, so
   a story that only waits takes no slot from the other CLI.
7. **The run mode follows the CLI.** A CLI without interactive sessions runs
   headless whatever `B42_RUN_MODE` says (`ASSUMPTION`). This replaces the
   refusal that the Codex design sketched; the adapter itself still refuses.

## Options considered

| Option | Means |
| --- | --- |
| **A. Money on the run rows (chosen)** | One source; lost runs count |
| B. A ledger table of spend | A second record to keep in step |
| C. Read the spend from OpenAI | Their bill; needs another credential |
| D. A number of Codex runs at once | No prices; does not bound money |
| E. A token budget | No prices; the owner asked for money |

## Consequences

- Good: one provider's full limit stops no work routed to the other; caps on
  work at once still apply.
- Good: old rows need no backfill.
- Bad: the budget can be passed: a run is never stopped for it, the expected
  spend is a guess, and other use of the key is not counted.
- Bad: the owner keeps the prices up to date by hand.
- ADR-0016 expected a `agent` column on the usage tables and a window per
  agent. Only `step_runs` gets the column: Claude alone has a plan window. A
  CLI with a plan window of its own needs a new decision.
- A second CLI billed per token needs budget keys of its own.

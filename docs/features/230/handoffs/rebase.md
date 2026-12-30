# Handoff of the Rebase step, feature #230

## State

- Merged `origin/main` into `feature/230` with one merge commit.
- Six files were in conflict: arc42 05, 06, 07 and 08, and the stakeholder and
  system requirements.
- Both sides are kept: in each conflict `main`'s text comes first, then the
  text of #230. Blank lines separate the two where they meet.
- No ID was changed. The SYS, StR and ADR numbers of #230 do not collide with
  those of `main`.
- No code was changed. No tests or CI checks were run.

## Assumptions

- ASSUMPTION: `main`'s text counts as the older one, so #230 follows it. In
  `system.md` that puts SYS-160 to SYS-169 after SYS-176, because the file
  already lists its features out of number order.

## Owner answers

none

## Next

- The design of #230 was made without F190's documents (ADR-0070, "Context").
  They are now in the tree. Check ADR-0070 and arc42 05 of #230 against them.
- ADR-0070 keys a budget and price by agent id. F190's text in arc42 05 and
  SYS-124 names `codex_monthly_budget_usd`, `codex_daily_budget_usd` and
  `codex_price`. ADR-0070 says #230 re-keys them; the F190 text is unchanged.
- ADR-0070, "Consequences", says SYS-166 has to be narrowed to a CLI that is
  also not billed per token. SYS-166 is not narrowed yet.
- The pause of #234 came in with `main`. The holds listed for #230 in arc42 06
  do not name it.
- In arc42 05, 06 and 08 the intro says that the blocks of #234 are "at the
  end". The sections of #230 now follow them.

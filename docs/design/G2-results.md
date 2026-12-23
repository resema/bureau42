# G2 results: a feature walks Shape → Cut (F7, 2026-12-23)

The end-to-end demo of G2. It ran on the real demo repo
`resema/bureau42-demo`, with the real daemon in bureau42's own herdr instance
and real agent runs (Sonnet 5.5, effort medium), after `b42 demo reset` and
`b42 demo seed-feature 1`.

## Feature 1: a gift wrapping fee on an invoice (demo issue #16)

| Step | Run | Agent time | Tokens | Plan usage | Result |
| --- | --- | --- | --- | --- | --- |
| Shape | 8 | 19 s | 74k | 0.055 pu | intent, 7 assumptions, 3 scenarios, requirements |
| T1 | | | | | approved by the owner (touch 1) |
| Design | 9 | 24 s | 102k | 0.066 pu | arc42 sections 05, 06, 08; no ADR |
| Cut | 10 | 13 s | 59k | 0.048 pu | 2 slices: `fee-model`, then `fee-render` |
| T2 | | | | | passed on its own: no ADR, no `never` path |
| Merge | | | | | design PR #17 merged through the queue |

- Seed to `planned`: 7 minutes, of which about 3.5 minutes waited for T1.
- Agent time 56 s, 235k tokens, 0.17 pu.
- **One touch.** The Demo bar is two touches or fewer.
- No retry, no exception, no send-back.
- The two slices are in Postgres as `waiting`, `fee-render` after
  `fee-model`.
- The three acceptance scenarios were checked by hand: 14.28, 8.33 and
  11.90 are right.

## Found during the run

- **Stale migrations in a release build.** `sqlx::migrate!` embeds the
  migrations at compile time, and cargo did not rebuild `b42-store` when a
  migration changed. The daemon failed with `relation "features" does not
  exist`. Fixed in PR #34 (`build.rs`).
- **T2 passed only because of the ADR rule of PR #33.** Before it, Design
  wrote an ADR for every feature, and T2 would have needed the owner.
- **The Cut log line reads badly.** When nothing is left out, it ends in
  `left out for size:` with nothing after it. Cosmetic.

## Open

- ASSUMPTION: Sonnet at medium effort is enough for writing documents. G2's
  design asked F7 to measure whether high effort is needed. One feature at
  medium gave usable documents; no high-effort run was made to compare.
- Only one of the three seeded ideas ran. Ideas 2 and 3 are not run yet.
- The slices wait for G3, which builds them.

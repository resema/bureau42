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

## Ideas 2 and 3 in parallel

### First attempt, before ID reservation

Ideas 2 and 3 ran together on top of feature 1 (demo #19 and #18).

- Both features shaped from the same `main`, and both numbered their
  requirements SYS-6 to SYS-8.
- #19 reached `planned` with one touch.
- #18's design PR then failed in the merge queue with "conflict with main".
- The exception's `retry` would have re-queued the same PR into the same
  conflict, so #18 was dropped.
- This led to PR #36 (ID blocks reserved per feature in Postgres) and PR #37
  (a Rebase step on a queue conflict). Idea 2 was then reseeded alone as #22:
  - it was `planned` with one touch;
  - it got reserved numbers, StR-6 and SYS-9 on;
  - it had no conflict, because it branched after #19 merged.

### Second attempt, with reservation and Rebase

After `b42 demo reset`, ideas 3 and 2 ran together again (demo #25 and #24),
from the same `main`:

| Feature | Reserved | Used | Steps | Plan usage |
| --- | --- | --- | --- | --- |
| #25, percent discount label | StR-1.., SYS-1.. | StR-1, 2; SYS-1 to 3 | Shape, Design, Cut | 0.134 pu |
| #24, VAT inside a gross price | StR-11.., SYS-11.. | StR-11, 12; SYS-11 to 14 | Shape, Design, Cut, Rebase | 0.169 pu |

- One touch each (T1); T2 passed on its own for both.
- #25's design PR merged first. #24's then failed with "conflict with main".
- Rebase merged `main` into `feature/24` in 10 s for 0.036 pu, the check
  accepted it, and the queue merged the PR one minute after the conflict.
- No exception, and no touch for the conflict.
- On `main` afterwards: SYS-1 to 3 and SYS-11 to 14, StR-1, 2, 11 and 12, no
  number twice and no conflict marker.
- Design for #24 made the empty commit "Design #24: no arc42 change", with a
  three-sentence reason (owner's rule of PR #33).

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
- ADR-0008 does not describe the conflict path (Rebase) yet. Part 6 of the
  plan names a resolve step for code conflicts in G3; Rebase covers only the
  documents of a design pull request.
- The gaps in numbering (SYS-4 to SYS-10 unused) are by design: IDs are
  never reused.
- The slices wait for G3, which builds them.

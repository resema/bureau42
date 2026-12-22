# Merge-queue spike material

Copied from round 2 of the Rust vs Go spike (2026-12-22, local repo
`~/dev/bureau42-spike/round2`). Results: Part 8.1 of the
[proposal](../../docs/proposals/2026-12-22-bureau42-next.md).

- `SPEC.md`: MQ-1..MQ-8 (serial queue, priority, conflicts, regenerated files,
  one run per repo, crash recovery). `SPEC-phase2.md`: MQ-9 batches with
  bisection, MQ-10 prioritize.
- `acceptance/test_mq.py`: 19 black-box tests (14 phase 1, 5 phase 2).
- `acceptance/refimpl/`: a Python reference that passed 19/19 three times in a
  row.

These are spike material: G1's design PR decides what of it becomes the real
merge queue's spec.

Run the tests against the reference (needs Postgres and git):

```sh
MQ_BIN=spike/merge-queue/acceptance/refimpl/mq \
MQ_DATABASE_URL=postgres://user:password@localhost:5432/mq \
  uv run spike/merge-queue/acceptance/test_mq.py
```

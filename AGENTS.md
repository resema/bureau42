# AGENTS.md

Rules for AI agents working in this repository.

## Where things are

- The plan and the owner's decisions:
  `docs/proposals/2026-12-22-bureau42-next.md` (Part 6 plan, Part 7
  decisions). Treat Part 7 as settled.
- `spike/merge-queue/`: the merge-queue spec and acceptance tests from the
  G0 spike. Input for G1, not product code.

## Rules

- Change through a branch and a pull request. Never push to `main` directly.
- The owner approves every merge to `main`. No script or agent merges on its
  own until a merge policy that the owner approved says otherwise.
- IDs are stable. Never renumber; deprecate instead.
- Anything the owner has not confirmed is marked `ASSUMPTION`. Never promote it
  to fact.
- When code and docs disagree, the code is the fact; raise the disagreement, do
  not silently pick one.
- Python runs through `uv` (`uv run <script>`), never `python`, `python3` or
  `pip` directly.
- Live state (status, queues, runs) never goes into git files; git holds docs,
  specs, ADRs and code (owner decision 2).

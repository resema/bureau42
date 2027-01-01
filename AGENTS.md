# AGENTS.md

Rules for AI agents working in this repository.

## Where things are

- The plan and the owner's decisions:
  `docs/proposals/2026-12-22-bureau42-next.md` (Part 6 plan, Part 7
  decisions). Treat Part 7 as settled.
- `spike/merge-queue/`: the merge-queue spec and acceptance tests from the
  G0 spike. Input for G1, not product code.
- `scripts/mergechain.sh <pr>...`: merges PRs in order (rebase, green CI on the
  head, main unmoved, `--match-head-commit`, then cleanup). Merging still
  needs the owner's word; run it only for PRs the owner said to merge.
  A PR in bureau42's own merge queue (`b42 queue status bureau42`) is the
  queue's to merge: the script refuses it, and a PR whose migration number
  main already has (#445).

## Rules

- Change through a branch and a pull request. Never push to `main` directly.
- The owner approves every merge to `main`. No script or agent merges on its
  own until a merge policy that the owner approved says otherwise.
  For bureau42's own lanes that policy is ADR-0021.
- IDs are stable. Never renumber; deprecate instead. One exception: `b42 demo
  reset` restarts the `StR` and `SYS` numbers of the demo repository (owner,
  2026-12-25, ADR-0020).
- Cite a plan block or question with its milestone: `G4.B2`, `G4.Q6`, never
  `B2` alone. New design docs use only `B` for build blocks (owner, 2026-12-25,
  ADR-0020).
- Anything the owner has not confirmed is marked `ASSUMPTION`. Never promote it
  to fact.
- When code and docs disagree, the code is the fact; raise the disagreement, do
  not silently pick one.
- Python runs through `uv` (`uv run <script>`), never `python`, `python3` or
  `pip` directly.
- Owner questions and pull request briefs go through three agents in
  `.claude/agents/`: `author` writes them (30 seconds to read, every claim
  quoted word for word with its source), `reviewer` opens every source and
  reports quotes that do not hold, `checker` confirms or rejects each finding,
  and confirmed findings go back to `author`. A pull request brief covers the
  concept (model, patterns, structure) and the decisions, not code specifics.
  Taken over from v1 (its ADR-0048), owner decision of 2026-12-25.
- Live state (status, queues, runs) never goes into git files; git holds docs,
  specs, ADRs and code (owner decision 2).

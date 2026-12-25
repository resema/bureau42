# ADR-0020: Names, levels and IDs

- Status: accepted (owner, 2026-12-25): decisions 1 to 5, and questions Q1 to
  Q5 answered as recommended (A)
- Requirements: SYS-57 to SYS-60
- Amends when built: ADR-0007 (story fields), ADR-0018 (goal is renamed)
- Number: ADR-0019 stays reserved for the monitor (G4 design, section 6)

## Context

The names grew milestone by milestone and now collide:

- "Goal" means both a plan step (G0 to G5) and the product goal in Postgres.
- "Slice" means both a feature's unit of work and a design's build block.
- The Plan tab says epic and story; the CLI, the database and the docs say
  feature and slice.
- `B7` and `Q6` restart in every design, so on their own they are ambiguous.
- No checked link exists between a feature or slice and the requirement it
  serves. The only structured one is the reserved ID block, which is a range
  and not the list in use.

## Decision

### 1. Three levels: Milestone, Feature, Story

| Level | Replaces | Is |
| --- | --- | --- |
| Milestone | product goal | a named outcome with a demo, still a tag on features (ADR-0018) |
| Feature | feature, "epic" in the Plan tab | one GitHub issue labelled `feature` |
| Story | slice, "story" in the Plan tab | one pull request, built by Test then Build |

There is no epic. G0 to G5 are milestones of the same kind; they can become
real `M` numbers when bureau42 hosts itself (G5).

### 2. Links are checked fields, not prose

| Link | Field | Written by |
| --- | --- | --- |
| Feature to stakeholder requirement | a line `Serves: StR-1, StR-2` in `feature.md` | Shape |
| Story to system requirement | `builds = ["SYS-1", "SYS-2"]` per story in the plan file | Cut |

Cut's check rejects a plan with a story that builds no SYS, and a plan that
leaves a SYS of the feature without a story. A milestone has no field of its
own: it inherits the links of its features.

### 3. Numbers

| What | Form | Rule |
| --- | --- | --- |
| Milestone | `M1` | |
| Feature | `F54` | the issue number |
| Story | `F54.2` | its ordinal in the cut plan, never reused; the slug stays its name |
| Requirement | `StR-12`, `SYS-40` | flat per repository |

Shown together: `M1 › F54 › F54.2 csv-export`.

### 4. Plan IDs are qualified

A build block or question is always cited with its milestone: `G4.B2`,
`G4.Q6`. New design docs use only `B` for build blocks. The old `S`, `U` and
`F` blocks keep their letters and are cited qualified: `G2.F3`.

### 5. The demo reset may restart requirement numbers

`b42 demo reset` clears the reserved blocks and puts `main` back, so `StR` and
`SYS` numbers in the demo repository start again and get new meanings. This is
the one exception to "IDs are stable" (AGENTS.md). It needs no code.

## Questions, answered by the owner

The **bold** option was recommended and chosen (owner, 2026-12-25).

### Q1 - How deep does the rename go?

| Option | Means |
| --- | --- |
| **A. Everywhere, in one step before G4.B3** | Code, tables and columns (`goals` to `milestones`, `slices` to `stories`), CLI, panes, playbooks, requirement text and `slices.toml` to `stories.toml`. One mechanical pull request while nothing else is in flight; G4.B3 to G4.B8 are then written in the new words |
| B. Only what the owner sees | UI, CLI and docs change; code and tables keep `goal` and `slice`. Smaller, but every reader needs the translation, and agents read the code |

Either way requirement IDs stay, and finished design docs, results, ADRs and
old migrations are not rewritten.

### Q2 - Story branches

| Option | Means |
| --- | --- |
| **A. `story/<n>/<slug>`** | Today's `slice/<n>/<id>` with the new word. The number goes into the pull request title: `F54.2 csv-export: ...`. The demo repository's CI must run on `story/**`, so its `baseline` tag moves once |
| B. `story/<n>.<ordinal>-<slug>` | The number is in the branch too, but every place that builds or reads the name changes its form |
| C. Keep `slice/<n>/<id>` | No CI change, and the old word stays in every pull request |

### Q3 - Does `b42 goal` stay as an alias?

| Option | Means |
| --- | --- |
| **A. No, only `b42 milestone`** | One word, one command. The owner is the only user |
| B. A hidden alias | Old habits keep working; the old word stays in the code |

### Q4 - Where is the story's ordinal stored?

| Option | Means |
| --- | --- |
| **A. In the plan file, as `n = 2` per story** | The owner sees the number at T2, and git keeps it. Cut writes it; the check rejects a duplicate, and on a rerun a number that an earlier plan of the feature gave to another slug. The daemon copies it into Postgres on merge |
| B. Given by the daemon on merge | No agent can get it wrong, but the plan the owner reviews has no numbers |
| C. The position in the file | No new field, but a rerun that reorders the file renumbers the stories |

### Q5 - Which SYS are "of the feature"?

The check in decision 2 needs the list. A feature may also reuse requirements
that are already built (the `Reuses:` line in `feature.md`).

| Option | Means |
| --- | --- |
| **A. Every SYS the design pull request adds** | Each needs a story. A story may also name a reused SYS, but a reused SYS needs none |
| B. Added and reused | Stricter, but it forces a story for behaviour that exists |

## Consequences

- Good: one word per level on every screen, and a cited ID has one meaning.
- Good: "which story builds SYS-40?" is a lookup, not a search in prose.
- Good: a requirement that Cut forgot is caught before anything is built.
- Bad: two more ways for Shape and Cut to be rejected and rerun.
- Bad: finished docs keep the old words, so a reader of G1 to G4 needs the
  table in decision 1.
- `builds` shows what a story claims, not that its tests prove it.
- The code, the database and the requirements say milestone, feature and story.

## As built (SYS-57 to SYS-60)

- `Serves:` is checked by Shape's check, `n` and `builds` by Cut's check. Both go
  back to the agent once, then to the owner (SYS-9).
- The numbers given by earlier plans are kept in Postgres (`story_numbers`,
  migration 0032), because the plan file only holds the latest version. A plan
  counts once Cut's check accepted it.
- Stories loaded before the migration take their position as number and build
  nothing. A plan in flight without `n` or `builds` still loads.
- `ASSUMPTION`: `demo F54` where several repositories can appear.
- The panes' reference column is `demo F54`, or `demo F54.2` for a story; bugs
  and pull requests keep `#n` (owner, 2026-12-25). The queries build it from
  `b42_store::refs`, the SQL counterpart of the names module. Stored Inbox
  subjects do not change.

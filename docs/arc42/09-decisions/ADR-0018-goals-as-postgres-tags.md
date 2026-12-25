# ADR-0018: Goals as Postgres tags

- Status: accepted (owner, 2026-12-25: G4 design Q4 to Q6 as recommended)
- Requirements: SYS-50, SYS-51, SYS-52
- Design: [G4: a goal is reached and closes itself](../../design/G4-a-goal-is-reached-and-closes-itself.md)

## Context

Proposal part 4.1 (1) says a goal is a named outcome with a demo, a tag on
features and not a container, regrouped at any time with no pull request.
Decision 2 keeps live state out of git.

## Decision

| Choice | Source |
| --- | --- |
| A goal is a row in `goals` (name, demo sentence, state `open` or `closed`); a feature has at most one goal, the nullable column `features.goal_id`. A feature without a goal never closes anything | G4 Q4 A |
| Goals are made and regrouped with `b42 goal new`, `add`, `move`, `rename`, `list` (and the Plan tab, G4 B6); no GitHub label, no file in git | G4 Q5 A |
| `accepted` is the one feature state after `built`, and is final; `done` is a goal word. Nothing leaves `built` except to `accepted` (`ASSUMPTION`: a built feature is not dropped and raises no exception) | G4 Q3 A |
| A goal closes when it has a feature, every feature is `accepted` or `dropped`, at least one is `accepted`, and `main` is green; it reopens when that stops holding. Built by the goal pass (G4 B4) | G4 Q6 A |
| `ASSUMPTION`: goal names are unique across repositories; `add` refuses a feature that has a goal (use `move`), and `move` refuses one that has none | G4 B1 |

## Consequences

- Good: regrouping is one row update; counting and closing read one column.
- Bad: a goal is invisible in git; `b42 goal list` and the Plan tab are the
  only views.
- Open: whether a dropped feature keeps its `goal_id` or is cleared (the goal
  ignores it either way); B1 only refuses to add a dropped feature.

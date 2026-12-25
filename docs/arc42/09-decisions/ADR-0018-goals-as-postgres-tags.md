# ADR-0018: Goals as Postgres tags

- Status: accepted (owner, 2026-12-25: G4 design Q4 to Q6 as recommended;
  B1 choices 1 to 4 decided 2026-12-25)
- Requirements: SYS-50, SYS-51, SYS-52
- Design: [G4: a goal is reached and closes itself](../../design/G4-a-goal-is-reached-and-closes-itself.md)

Names: see [ADR-0020](ADR-0020-names-levels-and-ids.md)
(slice is now story, product goal is now milestone).

## Context

Proposal part 4.1 (1) says a goal is a named outcome with a demo, a tag on
features and not a container, regrouped at any time with no pull request.
Decision 2 keeps live state out of git.

## Decision

| Choice | Source |
| --- | --- |
| A goal is a row in `goals` (name, demo sentence, state `open` or `closed`); a feature has at most one goal, the nullable column `features.goal_id`. A feature without a goal never closes anything | G4 Q4 A |
| Goals are made and regrouped with `b42 goal new`, `add`, `move`, `rename`, `list` (and the Plan tab, G4 B6); no GitHub label, no file in git | G4 Q5 A |
| `accepted` is the one feature state after `built`, and is final; `done` is a goal word. `built` goes to `accepted` or `dropped`, not to `exception` (owner, 2026-12-25) | G4 Q3 A |
| A goal closes when it has a feature, every feature is `accepted` or `dropped`, at least one is `accepted`, and `main` is green; it reopens when that stops holding. Built by the goal pass (G4 B4) | G4 Q6 A |
| Goal names are unique across all repositories (owner, 2026-12-25) | G4 B1 |
| A goal is addressed by its number, like features and Inbox items: `b42 goal add <goal-number> <issue>`, `move`, `rename <goal-number> <new name>`; the name is a label and `list` shows the number (owner, 2026-12-25) | G4 B1 |
| Dropping a feature clears its `goal_id` in the same write (`store::save`; the column check `features_dropped_has_no_goal` backs it), so a dropped feature no longer counts in its goal; adding a dropped feature is refused (owner, 2026-12-25). The Q6 text in the G4 design is adjusted to say so. `add` refuses a feature that has a goal (use `move`), `move` refuses one that has none (`ASSUMPTION`) | G4 B1 |

## Consequences

- Good: regrouping is one row update; counting and closing read one column.
- Bad: a goal is invisible in git; `b42 goal list` and the Plan tab are the
  only views.
- Good: a dropped idea cannot block a goal; the goal pass (B4) needs no
  special case for it.
- Owner decision 2026-12-25: a goal whose features were all dropped stays open
  (B4 closes only a goal with at least one `accepted` feature).

## As built (G4 B4)

- The goal pass is `b42_feature::goal::pass`, run every 30 s by `b42d`. It
  sets `closed` (and `closed_at`) when the rule above holds, and `open`
  (clears `closed_at`, sets `reopened_at`) when it stops; migration 0027.
- `main` is green as G3 judges it for `built`: the forge's CI status of the
  default branch. A pending CI, or a forge error, leaves the goal as it is
  (owner decision 2026-12-25); a red `main` reopens a closed goal.
- Owner decision 2026-12-25: a goal with features in several repositories
  needs `main` green in all of them.
- Owner decision 2026-12-25: a goal whose features were all dropped stays open
  (and a closed goal that loses its last accepted feature to a drop reopens).
- Hook for B5: `goal::monitor_bug_open` is false until the monitor exists;
  B5 makes it true while a monitor bug is open on a feature of the goal
  (Q6 A).

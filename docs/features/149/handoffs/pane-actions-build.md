# Handoff: Build of story `pane-actions` (#149)

## State

- Both panes of the Plan tab take `K`, `J`, `p`, `m`, `n` and `i` through
  one handler, `PlanApp::key`. `PlanApp::actions` decides what is allowed,
  for the keys and for the dim actions of the selected pane.
- `PlanWriter` in `crates/b42/src/main.rs` calls `roadmap::*`,
  `milestone::*` and, for `i`, `idea_repo` and `b42::feature::new_idea`.
- A refusal stays in the pane until the next key; a refresh does not clear
  it. After a successful write the pane reloads at once.
- `PlanWriter` has no test, and no pane was tried by hand in a terminal.
- `demo.rs` is unchanged.

## Assumptions

- ASSUMPTION: `b42 plan --demo` has no writer. A key that would write says
  `demo data: nothing is written`.
- ASSUMPTION: `i` files on the feature and milestone selected when `i` was
  pressed, also if the other pane selects another one while it asks.
- ASSUMPTION: an empty idea is refused in the pane, so no issue is opened.
  Empty milestone names and demo sentences are refused by
  `milestone::create`.
- ASSUMPTION: `K` on the first and `J` on the last of `next` are not dim,
  unlike the drawing; the story speaks of the column only.
- ASSUMPTION: without any milestone, `m` is dim and reads `move to no
  milestone`.

## Owner answers

none

## Next

- A successful `i` shows no confirmation. An idea on a feature without a
  milestone appears on the roadmap only after intake records it.
- While `i` files an issue, the pane waits for GitHub and does not redraw.
- A long refusal is cut to one line, for example the one `new_idea` gives
  when the issue is open but the database write failed.

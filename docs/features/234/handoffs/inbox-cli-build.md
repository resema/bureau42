# Handoff 234/inbox-cli: Build

## State

- While paused, `b42 inbox list`, `inbox batch` and the pane of `inbox tui`
  show `bureau42 is paused since <time>: <note>`, also with no item. The text
  is `Pause::text()` from `b42-store`.
- `list` prints it as the first line. `batch` puts it between the
  `# Inbox: N open` heading and the first subject. The pane puts it on the row
  under `Inbox — N open`, cut to the pane's width.
- The line is not counted, `list --json` is unchanged, and without a pause the
  output is as before.
- `render::batch` takes the line as a second argument; `tui::State` has a new
  field `pause`.
- The interactive pane reads the pause when it opens and again after an
  answer, the same moments it reads the items.
- In a pane too low to have a row left between the pause and the footer, only
  the heading, the pause and the footer are drawn.

## Assumptions

- ASSUMPTION: the full `Pause::text()` sentence, with `bureau42 is` before
  `paused since`, is the wanted wording.
- ASSUMPTION: in `batch`, "above the items" means below the heading.
- ASSUMPTION: the interactive pane need not notice a pause or resume while it
  is idle, as it does not reload its items then either.

## Owner answers

none

## Next

- A pause or resume made while `inbox tui` is open shows only after an answer
  or a restart of the pane.
- arc42 08 says "both panes". This story covers the pane of `inbox tui` only;
  the pane that plain `b42 inbox` runs (`b42-board`) is outside its paths.

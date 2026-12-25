# Board click dummy

The source of the click dummy for bureau42's herdr screen, from the design
canvas the owner reviewed on 2026-12-23 ("bureau42 board" on claude.ai,
private to the owner).

- `Herdr.dc.html`: the accepted design. Three tabs (board, runs, plan), the
  herdr sidebar, the steps panel, the inbox, chat panes and the roadmap. The
  plan tab is the tree milestone, feature, story and its chat.
- `Roadmap.dc.html`: the roadmap, **not built**, a wanted later idea. It is
  not a tab of the layout and not a look-test reference.
- `Main.dc.html`: the first web-style draft, which the owner did not want.
  Kept for the record.
- `canvas.json`: the canvas layout (pages, frames, notes).

The files are Design Component pages. They render only inside the design
canvas, not in a plain browser. All data in them is fake.

What the design decides, and what is still open:
[UI design: the board in herdr](../../UI-board-in-herdr.md).

When the design changes on the canvas, copy the files here again in the
same pull request as the doc change.

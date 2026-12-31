# Fix handoff, bug #378

## State

- `earlier` and `later` in `crates/b42-feature/src/roadmap.rs` now refuse
  instead of doing nothing: `F<n> is already first in next`, `... last in
  next`, and for a feature in `later`
  `F<n> is in later: only features in next have an order`. The order is
  unchanged. The pane and `b42 feature earlier` / `later` show this text.
- `crates/b42-board/src/plan.rs`: a `K`, `J`, `p` or `m` that the selected
  feature does not allow sets the refusal line with the reason.
- No test file and no UI element changed.

## Assumptions

- ASSUMPTION: the new texts name the feature as `F<n>` without the repository
  in the command and in the `next` refusals, as the issue's example does.
- ASSUMPTION: the wording for `p` (`p works only in next and later`), for `m`
  in `done` (`its milestone stays`) and for `m` without any milestone
  (`there is no milestone`) is fine; the issue gives no text for them.
- ASSUMPTION: on a started or dropped feature, `b42 feature earlier` / `later`
  keep their old texts (`has started`, `is dropped`), which existing tests
  require. The pane says `is in now` or `is in done` for the same card.
- ASSUMPTION: `b42 feature earlier` / `later` on a feature in `later` now exit
  non-zero too (before: exit 0, nothing changed).

## Owner answers

none

## Next

- With a bug selected, or an empty plan, `K`, `J`, `p` and `m` still say
  nothing: the issue speaks of a selected card only.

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
- CI on the first fix commit failed in
  `bug318_closing_a_feature_workspace_closes_the_connections_of_its_panes`
  (`crates/b42/tests/bug318.rs:357`): one extra connection with an empty
  `application_name`. No product code changed for it.
- Run again here: `b42-feature`, `b42-board`, `b42`, `b42-wire`, `b42d` and
  `b42-acceptance`, 1113 tests, all passed. The `bug318` tests also passed 10
  times in a row. The CI failure did not reproduce.
- Clippy on the three changed or directly tested crates (`b42-feature`,
  `b42-board`, `b42`) and the format check are clean.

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
- ASSUMPTION: the CI failure is a flaky test, not caused by this fix. The fix
  touches no connection code. The likely extra connection is a Postgres
  autovacuum worker: the test counts every row of `pg_stat_activity`, while
  `crates/b42-store/src/connections.rs` counts only `client backend` rows. Not
  proven: the CI log does not show the backend type.

## Owner answers

Inbox item 590:

```text
Question:
should the connection query in `crates/b42/tests/bug318.rs` count only `client backend` rows, as the product code does? It is a test file, so this fix did not change it.

Answer:
Yes — the query should count only client backend rows, as the product does. But the test file is not this lane's to change (#366/#382): the identical change is approved on bug #375, which owns the flaky bug318 test, and it lands there in its own commit. Leave crates/b42/tests/bug318.rs untouched on bug/378; if CI here is red only on the unnamed-connection flake, merge main once #375's test change has shipped. Kimi 3 on the owner's behalf.
```

## Next

- With a bug selected, or an empty plan, `K`, `J`, `p` and `m` still say
  nothing: the issue speaks of a selected card only.
- CI can fail on the same `bug318` test again; a new run should pass if the
  assumption above holds.
- QUESTION: should the connection query in `crates/b42/tests/bug318.rs` count
  only `client backend` rows, as the product code does? It is a test file, so
  this fix did not change it.

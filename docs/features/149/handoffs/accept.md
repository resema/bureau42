# Accept #149: Plan tab, a roadmap and planning in it

## State

`crates/b42-acceptance/tests/f149.rs` holds one test per scenario of the demo.
All nine pass. No scenario is red.

The full run (`cargo nextest run --workspace --profile ci`) passed 1277 tests
with 3 skipped. `cargo fmt --check` and clippy on `b42-acceptance` are clean.

| Scenario | Test |
| --- | --- |
| the roadmap | `the_roadmap` |
| a new idea waits | `a_new_idea_waits` |
| a new idea in a milestone | `a_new_idea_in_a_milestone` |
| release | `release` |
| the owner's order, not the issue number | `the_owners_order_not_the_issue_number` |
| park | `park` |
| regroup | `regroup` |
| a requirement's window | `a_requirements_window` |
| the chat plans | `the_chat_plans` |

The tests run the built `b42` and `b42d`. The Plan tab panes run in a pseudo
terminal (`script`), get real key presses and are read from their screen.
`gh`, `claude`, `herdr`, `docker` and `security` are scripts of the test. Git
reaches a bare repository on disk instead of github.com.

"Shape starts" means that a `shape` row appears in `step_runs`. The run itself
then fails, because `docker` is a stand-in.

## Assumptions

- ASSUMPTION: "waits 3 minutes" is six of the daemon's 30 s passes. CI stops a
  test after 60 s and the daemon's interval cannot be shortened, so the test
  starts the daemon anew six times and lets each do its first pass (4 s).
- ASSUMPTION: "does not start" and "stays in `next`" are checked over two such
  passes.
- ASSUMPTION: features that are building, waiting or accepted are set in the
  database, as no agent runs here. "A place in `now` gets free" sets a feature
  to `accepted` there.
- ASSUMPTION: features other than the new ideas are recorded with the store
  function the intake uses, so that their numbers (F24, F25) are fixed.
- ASSUMPTION: in "release" and "the owner's order" the daemon starts after the
  keys are pressed, so `next` can be read before anything is claimed.
- ASSUMPTION: in "a requirement's window" the requirements pass is run once with
  the daemon's GitHub adapter, not by `b42d`, so that no scheduler moves the
  four stories.
- ASSUMPTION: "links and stories" are the linked SYS and all four stories that
  build it, each with its state.
- ASSUMPTION: "names the planning commands" are those of `feature.md`, and "only
  after the owner says yes" is checked by that wording in what `claude` gets.
- ASSUMPTION: the fake `herdr` answers as the code reads it. No real herdr was
  run, so clicks and the look of the tab are not covered.

## Owner answers

none

## Next

- `a_new_idea_waits` takes about 26 s of the 60 s limit of CI, `park` and the
  owner's order about 10 s each. The rest take under 2 s.
- `park` and `a_new_idea_waits` end by releasing the feature and waiting for
  Shape, to show that the same daemon would have started it.
- The tests need `script` and `base64` on the machine, and are written for
  Linux.

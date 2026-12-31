# Handoff: Accept #201

## State

- Added `crates/b42-acceptance/tests/f201.rs`, one test per demo scenario.
  All 7 pass: `cargo nextest run -p b42-acceptance --test f201 --profile ci`
  (after `cargo build -p b42`). `cargo fmt --check` and clippy with
  `-D warnings` are clean on it. The full test command was not run.
- No production code, existing test or configuration changed. The story test
  files were not read. Some source files opened for their interface hold
  older unit tests inline; nothing was taken from them.
- Scenarios and their tests:
  - "a question reaches the Inbox": `a_question_reaches_the_inbox`
  - "the next step waits": `the_next_step_waits`
  - "the answer reaches the next step": `the_answer_reaches_the_next_step`
  - "two questions": `two_questions`
  - "Shape asks nothing": `shape_asks_nothing`
  - "one story asks": `one_story_asks`
  - "no question": `no_question`

## Assumptions

- ASSUMPTION: "the daemon" is its public loops, run in the test process: the
  bug loop (`BugLoop::pass`) for bugs and the story `Scheduler` for stories.
  The `b42d` binary is not started, as it needs live GitHub and agents.
- ASSUMPTION: forge, code host, agent runs, CI and merge queue are the
  in-memory fakes of the crates. The Inbox is the database one, and the owner
  reads and answers it with the built `b42`.
- ASSUMPTION: the Shape scenario ticks the feature lane directly, without the
  daemon's claim of a feature from the roadmap.
- ASSUMPTION: "its Reproduce handoff" is the file on the bug's branch as it
  stands when the Fix run starts.
- ASSUMPTION: "the other story builds" means a Build run for it starts.
- ASSUMPTION: bug, feature and issue numbers, story names, file names and the
  second question's text are made up where the demo names none.

## Owner answers

none

## Next

- All scenarios of the demo hold; there is no finding.
- What the fakes stand in for is not proven here: real commits of the answers
  to GitHub, and agents writing the `QUESTION:` marker.

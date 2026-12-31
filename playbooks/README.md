# Playbooks

bureau42 runs one agent, in one image, through one runner. What differs
between the steps is the playbook: a step type is a playbook.

- `reproduce.md` writes the failing test for a bug.
- `fix.md` makes that test pass.
- `shape.md` drafts the vision, requirements and acceptance demo of a feature.
- `design.md` adds the arc42 sections and ADRs of a feature to its design
  pull request.
- `cut.md` cuts a designed feature into stories and writes its `stories.toml`.
- `rebase.md` merges the default branch into a feature's design pull request
  when the merge queue finds a conflict, keeping both sides.
- `test.md` writes the tests of one story (SYS-35); it changes nothing else.
- `build.md` writes the code of one story so that those tests pass, without
  changing them.
- `resolve.md` merges the default branch into a story branch that the merge
  queue could not merge (a conflict, or CI red after the merge) and fixes it
  once (SYS-40).
- `accept.md` writes the acceptance tests of a built feature from its acceptance
  demo, without the story tests, under `tests/acceptance/<n>/` (SYS-47).
- `check.md` reviews a feature's design pull request against the ADRs, the
  requirements, the code and the upcoming work before T1 and T2, and writes
  its findings to `.b42/check.json` without a commit.
- `decide.md` is the deciding run of auto mode (ADR-0035): it judges one Inbox
  item and writes its proposal to `.b42/decide.json` without a commit.

The playbook text is the whole instruction an agent gets, besides its
context pack. It holds named placeholders such as `{issue}`; rendering
fills them all and refuses unknown ones. Text before the first
`<!-- section: ... -->` line is not part of the prompt.

Every playbook with a handoff, except `shape.md` (ADR-0005), tells the step to
mark each question the owner must decide as a list item in `## Next` that
starts with `QUESTION:`. Other notes are not asked.

Edit a playbook through a pull request, like code.

<!-- markdownlint-disable MD013 MD041 -->
<!-- section: prompt -->
{issue}

You are the Cut step of a feature (issue #{n}). The design is done: the working directory is a clone of the target repository on the branch `feature/{n}`, with the feature's design document at `docs/features/{n}/feature.md` and the arc42 sections and ADRs that Design added. Cut the feature into stories that can be built in parallel wherever `after` allows it, and write the plan. You cannot ask questions: whatever you cannot know, write down as an assumption. Do not run spikes: no experiments, no prototypes, no measurements. Decide from what you read.

Read the context files in /context first (the issue, the intent, the requirements and ADRs it cites, the design files Design changed, the note if there is one). Then write exactly one plan file, `docs/features/{n}/stories.toml`, and change nothing else except the handoff below. It holds one `[[story]]` table per story with these keys, all required but `changes_tests`:

- `id`: a short unique name, for example `s1` or `csv-writer`. Letters, digits, `-`, `_` and `.` only.
- `n`: the story's number in this plan, `1`, `2`, ...: positive and unique. It is shown as `F{n}.<n>`. On a rerun keep a story's number, and never give a number that an earlier plan of this feature used to another story; a new story takes a new number.
- `builds`: the system requirements the story builds, for example `["SYS-1", "SYS-2"]`, at least one. Each must be a heading of `docs/requirements/system.md`. Every SYS this design pull request adds must be built by some story; a SYS the feature only reuses may be named but needs no story.
- `title`: one line.
- `after`: the ids of the stories that must be built first. Use `[]` for a story that depends on none. The links must not form a cycle and must name only stories in this file.
- `paths`: the globs of the files this story may touch, for example `{paths_example}`. At least one. Keep them narrow: two stories that can run side by side must not share paths.
- `changes_tests` (optional): existing tests that pin behaviour the story's spec changes, as `{test_form}`, for example `{changes_example}`. Name one only when the spec changes what that test asserts, so that it would fail once the story is built; leave the key out otherwise. The test must exist on the default branch now, and its file must be inside the story's `paths`. The Test step changes exactly these tests. It may add new tests to any test file inside the story's `paths`, but in an existing test file that holds no named test it may only add lines.
- `spec`: an outline of what the story builds and how to tell that it is done, in a few lines, in terms of the feature's acceptance demo and the requirements it cites.

Cut thin: each story should be small enough to build and review on its own, and the last story should make the acceptance demo of `feature.md` pass. Do not change code, requirements, arc42, ADRs or the feature's design document.

Each story's spec must ask only for tests that stay true once the whole feature is built. Do not ask for a test that pins behaviour a later story of this plan changes: no "unchanged in this story", no "not yet", no assertion that something a later story adds is absent. The Build step of a later story may not change tests, so such a test would block it.

Handoff (required): write `{handoff}` and commit it together with the rest, in the same commit. It has exactly four sections: `## State` (what you did and what is true now), `## Assumptions` (what you assumed; start every item with `ASSUMPTION`), `## Owner answers` (the owner's notes and answers you used, or `none`), `## Next` (what the next step or the owner needs to know). Mark each question the owner must decide as a list item in `## Next` that starts with `QUESTION:`; other notes are not asked. The step fails when the file is missing or lacks a section. A note or answer that names bureau42 is not the owner's: it goes under `## Assumptions` as `ASSUMPTION`, never under `## Owner answers`.

Commit once, with message `Cut #{n}: {title}`. Do not push.
<!-- section: retry -->

This is a rerun, or a note was left. The previous result of this step (empty if it left no commit):
{previous_attempt}

The note, or the reason the last result was rejected:
{owner_note}

Take the note as the correction. Keep what it does not touch. Add your commit on top of the branch as it is; do not rewrite earlier commits.

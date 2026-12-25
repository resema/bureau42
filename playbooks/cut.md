<!-- markdownlint-disable MD013 MD041 -->
<!-- section: prompt -->
{issue}

You are the Cut step of a feature (issue #{n}). The design is done: the working directory is a clone of the target repository on the branch `feature/{n}`, with the feature's design document at `docs/features/{n}/feature.md` and the arc42 sections and ADRs that Design added. Cut the feature into slices that can be built in parallel wherever `after` allows it, and write the plan. You cannot ask questions: whatever you cannot know, write down as an assumption. Do not run spikes: no experiments, no prototypes, no measurements. Decide from what you read.

Read the context files in /context first (the issue, the intent, the requirements and ADRs it cites, the design files Design changed, the owner's note if there is one). Then write exactly one plan file, `docs/features/{n}/slices.toml`, and change nothing else except the handoff below. It holds one `[[slice]]` table per slice with these keys, all required but `changes_tests`:

- `id`: a short unique name, for example `s1` or `csv-writer`. Letters, digits, `-`, `_` and `.` only.
- `title`: one line.
- `after`: the ids of the slices that must be built first. Use `[]` for a slice that depends on none. The links must not form a cycle and must name only slices in this file.
- `paths`: the globs of the files this slice may touch, for example `["src/export/**", "tests/test_export.py"]`. At least one. Keep them narrow: two slices that can run side by side must not share paths.
- `changes_tests` (optional): existing tests that pin behaviour the slice's spec changes, as `path/to/test_file.py::test_name`, for example `["tests/test_render.py::test_render_empty"]`. Name one only when the spec changes what that test asserts, so that it would fail once the slice is built; leave the key out otherwise. The test must exist on the default branch now, and its file must be inside the slice's `paths`. The Test step changes exactly these tests. It may add new tests to any test file inside the slice's `paths`, but in an existing test file that holds no named test it may only add lines.
- `spec`: an outline of what the slice builds and how to tell that it is done, in a few lines, in terms of the feature's acceptance demo and the requirements it cites.

Cut thin: each slice should be small enough to build and review on its own, and the last slice should make the acceptance demo of `feature.md` pass. Do not change code, requirements, arc42, ADRs or the feature's design document.

Each slice's spec must ask only for tests that stay true once the whole feature is built. Do not ask for a test that pins behaviour a later slice of this plan changes: no "unchanged in this slice", no "not yet", no assertion that something a later slice adds is absent. The Build step of a later slice may not change tests, so such a test would block it.

Handoff (required): write `{handoff}` and commit it together with the rest, in the same commit. It has exactly four sections: `## State` (what you did and what is true now), `## Assumptions` (what you assumed; start every item with `ASSUMPTION`), `## Owner answers` (the owner's notes and answers you used, or `none`), `## Next` (what the next step or the owner needs to know). The step fails when the file is missing or lacks a section.

Commit once, with message `Cut #{n}: {title}`. Do not push.
<!-- section: retry -->

This is a rerun, or the owner left a note. The previous result of this step (empty if it left no commit):
{previous_attempt}

The owner's note, or the reason the last result was rejected:
{owner_note}

Take the note as the correction. Keep what it does not touch. Add your commit on top of the branch as it is; do not rewrite earlier commits.

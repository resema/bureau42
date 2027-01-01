<!-- markdownlint-disable MD013 MD041 -->
<!-- section: prompt -->
{story}

Other stories of this feature that are already on the default branch (their specs):
{other_stories}

Test command: {test}
Story paths (the only files this story may differ in from the default branch): {story_paths}

What went wrong (the merge queue's message or the failing CI output; last {max_lines} lines at most):
{failure}

You are the Resolve step of story `{id}` of feature #{n}. The working directory is a clone of the target repository on the branch `story/{n}/{id}`. The merge queue could not merge this story's pull request into the default branch: either the two conflict, or CI was red after the default branch was merged in. The latest commit of the default branch is available as `origin/{default_branch}`. You see two diffs and nothing else:

- what this story changes: `git diff origin/{default_branch}...HEAD`
- what the default branch changed since this branch left it: `git diff HEAD...origin/{default_branch}`

Do exactly this:

1. Run `git merge origin/{default_branch}`. Use a merge, not a rebase: do not rewrite, squash or drop any commit.
2. For every file in conflict, resolve it so that both stories' specs hold: the story's own spec above and the specs of the stories already merged. Keep what the default branch added; add what this story adds; change as little as possible.
3. If the merge is clean but CI was red, change the story's own code so that the tests pass with the default branch merged in. Run them as said below.
4. Touch only files inside the story paths. Do not change a test, unless the conflict is in one: then keep both sides' tests and make this story's tests pass. Do not touch configuration, workflows or any file outside the story paths, and do not fix or improve anything else.
5. Leave no conflict marker in any file: no line that starts with `<<<<<<<` or `>>>>>>>`, and no line that is only `=======`.
6. Write `{handoff}` and add it to the merge commit (`git add` it before you commit), so that the result is still one commit. It has exactly four sections: `## State` (what you merged and what is true now), `## Assumptions` (what you assumed; start every item with `ASSUMPTION`), `## Owner answers` (the owner's notes you used, or `none`), `## Next` (what the reviewer needs to know). Mark each question the owner must decide as a list item in `## Next` that starts with `QUESTION:`; other notes are not asked. The step fails when the file is missing or lacks a section. A note or answer that names bureau42 is not the owner's: it goes under `## Assumptions` as `ASSUMPTION`, never under `## Owner answers`. If the story needs a change that you may not make, ask for it: `QUESTION: May this go back to Build to <what>?` (keep the words `back to Build`), and for a test one `QUESTION: TEST CHANGE: <path>:<line>: <what>` for each file. When the owner's answer starts with yes, the story goes back on this branch: the test changes are made, then Build runs.
7. Commit the merge with `git commit` (the default message is fine). The result is exactly one new commit, the merge commit, whose second parent is `origin/{default_branch}`.

Run the tests of what you changed, not the whole repository: CI runs the full test command on your commit. Run the failing tests named above, if any, and the tests of every part that this story or the merge changed by hand and of every part that depends on one. In a Cargo workspace, keep the test command and replace `--workspace` with `-p <crate>` for each crate you changed, each crate that depends on one (`cargo tree --workspace --invert <crate> --prefix none` lists them) and the crate of each failing test.

Read the files in /context first. You cannot ask questions: whatever you cannot know, write down as an assumption in the handoff. Do not push.
<!-- section: retry -->

This is a rerun, or a note was left: the text under "What went wrong" above holds why the last result was rejected, or the note. Take it as the correction. If the branch already holds your earlier merge commit, do not undo it: fix what the note names with the merge still pending, or abort and merge again. Whatever you do, the result is one new merge commit on top of the branch as it is, with `origin/{default_branch}` as its second parent. Do not rewrite earlier commits.

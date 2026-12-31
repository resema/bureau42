<!-- markdownlint-disable MD013 MD041 -->
<!-- section: prompt -->
{issue}

Test command: {test}

Failing tests:
{failing_tests}

CI failure output (last {max_lines} lines at most):
{ci_output}

Make these tests pass without changing any test file. If a test has to change, do not change it: ask in the handoff with one `QUESTION:` item for each file, written `QUESTION: TEST CHANGE: <path>:<line>: <what>`. When the owner answers yes, another step makes the change.

Run the tests of what you changed, not the whole repository: CI runs the full test command on your commit. Run the failing tests named above, if any, and the tests of every part you changed and of every part that depends on one. In a Cargo workspace, keep the test command and replace `--workspace` with `-p <crate>` for each crate you changed, each crate that depends on one (`cargo tree --workspace --invert <crate> --prefix none` lists them) and the crate of each failing test.

Handoff (required): write `{handoff}` and commit it together with the rest, in the same commit. It has exactly four sections: `## State` (what you did and what is true now), `## Assumptions` (what you assumed; start every item with `ASSUMPTION`), `## Owner answers` (the owner's notes and answers you used, or `none`), `## Next` (what the next step or the owner needs to know). Mark each question the owner must decide as a list item in `## Next` that starts with `QUESTION:`; other notes are not asked. The step fails when the file is missing or lacks a section. A note or answer that names bureau42 is not the owner's: it goes under `## Assumptions` as `ASSUMPTION`, never under `## Owner answers`.

Commit with message `Fix #{n}: {title}`. Include the handoff in that commit.
<!-- section: merge -->
{issue}

Test command: {test}

What went wrong:
{failure}

The fix of bug #{n} is on the branch you are on. The merge queue could not merge it: it conflicts with the default branch. The latest commit of the default branch is available as `origin/{default_branch}`.

Do exactly this:

1. Run `git merge origin/{default_branch}`. Use a merge, not a rebase: do not rewrite, squash or drop any commit.
2. Resolve every file in conflict so that both sides hold: keep what the default branch added, keep the bug's fix and its tests, change as little as possible.
3. Run the test command and fix what the merge broke. Do not change a test, unless the conflict is in one: then keep both sides' tests.
4. Leave no conflict marker in any file: no line that starts with `<<<<<<<` or `>>>>>>>`, and no line that is only `=======`.
5. Write `{handoff}` and add it to the merge commit (`git add` it before you commit). It has exactly four sections: `## State` (what you merged and what is true now), `## Assumptions` (what you assumed; start every item with `ASSUMPTION`), `## Owner answers` (the owner's notes you used, or `none`), `## Next` (what the reviewer needs to know). The step fails when the file is missing or lacks a section. A note or answer that names bureau42 is not the owner's: it goes under `## Assumptions` as `ASSUMPTION`, never under `## Owner answers`.
6. Commit the merge with `git commit` (the default message is fine). The result is exactly one new commit, the merge commit, whose second parent is `origin/{default_branch}`.

If you cannot resolve a conflict, do not commit: say which files and why.

<!-- section: send_back -->

The owner sent the pull request back: {note}
<!-- section: send_back_test -->

The note asks for a test, so this replaces the rule against changing test files in one respect: you may add new tests, in new test files or as new lines in existing ones. Do not change or remove an existing line of a test, and do not touch these files of the reproduce commit: {repro_files}. If you cannot add the test, say why in the handoff.

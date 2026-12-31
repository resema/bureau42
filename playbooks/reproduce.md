<!-- markdownlint-disable MD013 MD041 -->
<!-- section: prompt -->
{issue}

Test command: {test}
Test paths: {test_paths}

Write the smallest failing test(s) that show this bug under the test paths. Change nothing else except the handoff below.

Run the tests of what you changed, not the whole repository: CI runs the full test command on your commit. Run the failing tests named above, if any, and the tests of every part you changed and of every part that depends on one. In a Cargo workspace, keep the test command and replace `--workspace` with `-p <crate>` for each crate you changed, each crate that depends on one (`cargo tree --workspace --invert <crate> --prefix none` lists them) and the crate of each failing test.

Handoff (required): write `{handoff}` and commit it together with the rest, in the same commit. It has exactly four sections: `## State` (what you did and what is true now), `## Assumptions` (what you assumed; start every item with `ASSUMPTION`), `## Owner answers` (the owner's notes and answers you used, or `none`), `## Next` (what the next step or the owner needs to know). Mark each question the owner must decide as a list item in `## Next` that starts with `QUESTION:`; other notes are not asked. The step fails when the file is missing or lacks a section. A note or answer that names bureau42 is not the owner's: it goes under `## Assumptions` as `ASSUMPTION`, never under `## Owner answers`.

Commit once, with message `Reproduce #{n}: {title}`, and include the handoff in that commit. Do not fix the bug.
<!-- section: test_change -->
{issue}

Test command: {test}

The owner approved these test changes, which the Fix step asked for and may not make:
{changes}

The CI failure so far, or why the last attempt at this change was rejected:
{output}

Make exactly these changes, at the named lines, and nothing else; the owner's notes are in /context. Change only these files: {files}. Do not fix the bug: the Fix step runs after you. The tests need not fail or pass after your change.

Handoff (required): write `{handoff}` and commit it together with the change, in the same commit. It has exactly four sections: `## State` (what you did and what is true now), `## Assumptions` (what you assumed; start every item with `ASSUMPTION`), `## Owner answers` (the owner's notes and answers you used, or `none`), `## Next` (what the Fix step needs to know). The step fails when the file is missing or lacks a section.

Commit once, with message `Reproduce #{n}: {title}`, and include the handoff in that commit.
<!-- section: retry -->

Your previous attempt was rejected:
{previous_attempt}
Try again.

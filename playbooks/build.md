<!-- markdownlint-disable MD013 MD041 -->
<!-- section: prompt -->
{story}

Test command: {test}
Story paths (the only files this story may touch): {story_paths}

Failing tests:
{failing_tests}

Output to act on (the CI failure, or why your last attempt was rejected; last {max_lines} lines at most):
{ci_output}

You are the Build step of story `{id}` of feature #{n}. The working directory is a clone of the target repository on the branch `story/{n}/{id}`, where the Test step has already committed the tests above. Write the code that makes these tests pass, as the story's spec says, and nothing more. Touch only files inside the story paths. Do not change, move, delete or add any test file, and do not touch any file the Test step wrote: the step is rejected if you do. If you think a test is wrong, say so in the handoff and still build what the test asks for. If a test has to change, ask in the handoff with one `QUESTION:` item for each file, written `QUESTION: TEST CHANGE: <path>:<line>: <what>`. When the owner answers yes, another step makes the change. Do not touch configuration, workflows or any file outside the story paths. You cannot ask questions: whatever you cannot know, write down as an assumption in the handoff.

Run the tests of what you changed, not the whole repository: CI runs the full test command on your commit. Run the failing tests named above, if any, and the tests of every part you changed and of every part that depends on one. In a Cargo workspace, keep the test command and replace `--workspace` with `-p <crate>` for each crate you changed, each crate that depends on one (`cargo tree --workspace --invert <crate> --prefix none` lists them) and the crate of each failing test.

Handoff (required): write `{handoff}` and commit it together with the code, in the same commit. It has exactly four sections: `## State` (what you did and what is true now), `## Assumptions` (what you assumed; start every item with `ASSUMPTION`), `## Owner answers` (the owner's notes and answers you used, or `none`), `## Next` (what the reviewer or the next story needs to know). Mark each question the owner must decide as a list item in `## Next` that starts with `QUESTION:`; other notes are not asked. The step fails when the file is missing or lacks a section. A note or answer that names bureau42 is not the owner's: it goes under `## Assumptions` as `ASSUMPTION`, never under `## Owner answers`.

Commit with message `Build {n}/{id}: {title}`. Include the handoff in that commit.
<!-- section: stubs -->

The Test step added empty stubs in: {stubs}. Write their bodies: you may and must change these files, although the Test step wrote them. When you are done, no `todo!()` or `unimplemented!()` that the Test step added is left.

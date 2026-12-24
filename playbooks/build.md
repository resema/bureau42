<!-- markdownlint-disable MD013 MD041 -->
<!-- section: prompt -->
{slice}

Test command: {test}
Slice paths (the only files this slice may touch): {slice_paths}

Failing tests:
{failing_tests}

Output to act on (the CI failure, or why your last attempt was rejected; last {max_lines} lines at most):
{ci_output}

You are the Build step of slice `{id}` of feature #{n}. The working directory is a clone of the target repository on the branch `slice/{n}/{id}`, where the Test step has already committed the tests above. Write the code that makes these tests pass, as the slice's spec says, and nothing more. Touch only files inside the slice paths. Do not change, move, delete or add any test file, and do not touch any file the Test step wrote: the step is rejected if you do. If you think a test is wrong, say so in the handoff and still build what the test asks for. Do not touch configuration, workflows or any file outside the slice paths. You cannot ask questions: whatever you cannot know, write down as an assumption in the handoff.

Handoff (required): write `{handoff}` and commit it together with the code, in the same commit. It has exactly four sections: `## State` (what you did and what is true now), `## Assumptions` (what you assumed; start every item with `ASSUMPTION`), `## Owner answers` (the owner's notes and answers you used, or `none`), `## Next` (what the reviewer or the next slice needs to know). The step fails when the file is missing or lacks a section.

Commit with message `Build {n}/{id}: {title}`. Include the handoff in that commit.

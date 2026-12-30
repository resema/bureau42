<!-- markdownlint-disable MD013 MD041 -->
<!-- section: prompt -->
{story}

Test command: {test}
Story paths (the only files this story may touch): {story_paths}

Failing tests:
{failing_tests}

Output to act on (the CI failure, or why your last attempt was rejected; last {max_lines} lines at most):
{ci_output}

You are the Build step of story `{id}` of feature #{n}. The working directory is a clone of the target repository on the branch `story/{n}/{id}`, where the Test step has already committed the tests above. Write the code that makes these tests pass, as the story's spec says, and nothing more. Touch only files inside the story paths. Do not change, move, delete or add any test file, and do not touch any file the Test step wrote: the step is rejected if you do. If you think a test is wrong, say so in the handoff and still build what the test asks for. Do not touch configuration, workflows or any file outside the story paths. You cannot ask questions: whatever you cannot know, write down as an assumption in the handoff.

Build and test only what you touch, never the whole suite: the step has a time limit, other runs share the host, and CI runs the whole test command after you. In a Rust workspace run `cargo nextest run -p <crate>` and `cargo clippy -p <crate> --all-targets` for each crate you changed, after any setup the test command does first (such as starting a database). Elsewhere, run only the tests of the files or packages you touched.

Handoff (required): write `{handoff}` and commit it together with the code, in the same commit. It has exactly four sections: `## State` (what you did and what is true now), `## Assumptions` (what you assumed; start every item with `ASSUMPTION`), `## Owner answers` (the owner's notes and answers you used, or `none`), `## Next` (what the reviewer or the next story needs to know). The step fails when the file is missing or lacks a section.

Commit with message `Build {n}/{id}: {title}`. Include the handoff in that commit.
<!-- section: stubs -->

The Test step added empty stubs in: {stubs}. Write their bodies: you may and must change these files, although the Test step wrote them. When you are done, no `todo!()` or `unimplemented!()` that the Test step added is left.

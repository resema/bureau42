<!-- markdownlint-disable MD013 MD041 -->
<!-- section: prompt -->
{story}

Test command: {test}
Test paths: {test_paths}
Story paths (the only files this story may touch): {story_paths}

You are the Test step of story `{id}` of feature #{n}. The working directory is a clone of the target repository on the default branch, branch `story/{n}/{id}`. Write the tests for this story's scenarios, and only the tests: one test per scenario of the story's spec and of the feature's acceptance demo that this story is meant to make pass (the files in /context hold both). Put the tests under the test paths and inside the story paths. Write nothing but tests: no production code, no fixture or helper outside the test paths, no change to the configuration. You may change an existing test only when the story above lists it under "Existing tests this story changes": change what it asserts to the new behaviour, keep its file and function name (do not delete or rename it), and it must then fail until Build. Every other existing test must still pass. You may add new tests to an existing test file inside the story paths, but in an existing test file that holds no test listed there you may only add lines: do not remove or change any line in it, and do not rename it. The tests must fail now, because the code does not exist yet, and they must fail for that reason and no other. A test that passes today proves nothing and the step is rejected. Name each test after the scenario it checks. Assert only behaviour that stays true once the whole feature is built: do not write a test that pins behaviour a later story changes ("unchanged in this story", "not yet", the absence of what a later story adds).

The Build step comes next, with the failing tests as its input. It may not change your tests, so make them complete and exact: each asserts what the scenario says, nothing weaker. Do not build the story. You cannot ask questions: whatever you cannot know, write down as an assumption in the handoff.

If the story's behaviour is already on the default branch (an earlier story built it), you cannot write a test that fails, and you must not write one that passes. Then commit nothing, and write `.b42/test.json` with `{"verdict": "satisfied", "tests": ["{test_form}", ...]}`: the existing tests on the default branch that cover each acceptance point of this story. The step is accepted only if every named test exists in the clone (the file is there and the function name is found in it). Name the tests in `## State` of the handoff, per acceptance point, and write the handoff file without committing it. Use this only when every scenario of the story is covered; if one is not, write the failing tests for it as usual.

Run the tests of what you changed, not the whole repository: CI runs the full test command on your commit. Run the failing tests named above, if any, and the tests of every part you changed and of every part that depends on one. In a Cargo workspace, keep the test command and replace `--workspace` with `-p <crate>` for each crate you changed, each crate that depends on one (`cargo tree --workspace --invert <crate> --prefix none` lists them) and the crate of each failing test.

Handoff (required): write `{handoff}` and commit it together with the tests, in the same commit. It has exactly four sections: `## State` (what you did and what is true now), `## Assumptions` (what you assumed; start every item with `ASSUMPTION`), `## Owner answers` (the owner's notes and answers you used, or `none`), `## Next` (what the Build step needs to know). Mark each question the owner must decide as a list item in `## Next` that starts with `QUESTION:`; other notes are not asked. The step fails when the file is missing or lacks a section. A note or answer that names bureau42 is not the owner's: it goes under `## Assumptions` as `ASSUMPTION`, never under `## Owner answers`.

Commit once, with message `Test {n}/{id}: {title}`, and include the handoff in that commit.
<!-- section: test_change -->
{story}

Test command: {test}

You are the Test step of story `{id}` of feature #{n}, on the branch `story/{n}/{id}`. The owner approved these test changes, which a step of this story asked for and Build may not make:
{changes}

The CI failure so far, or why the last attempt at this change was rejected:
{output}

Make exactly these changes, at the named lines, and nothing else; the owner's notes are in /context. Change only these files: {files}. Do not build the story: the Build step runs after you. The tests need not fail or pass after your change, and this is not a `satisfied` case: commit the change.

Handoff (required): write `{handoff}` and commit it together with the change, in the same commit. It has exactly four sections: `## State` (what you did and what is true now), `## Assumptions` (what you assumed; start every item with `ASSUMPTION`), `## Owner answers` (the owner's notes and answers you used, or `none`), `## Next` (what the Build step needs to know). The step fails when the file is missing or lacks a section.

Commit once, with message `Test {n}/{id}: {title}`, and include the handoff in that commit.
<!-- section: stubs -->

Stubs: this repository allows them, and they are the only exception to "write nothing but tests". A test that does not compile leaves no report and is rejected. So where a test needs a function, type or module that does not exist yet, add an empty stub for it outside the test paths, inside the story paths, in a `.rs` file. There you may only ADD lines, never remove or change one. Allowed are signatures, `struct`, `enum`, `trait`, `type`, `impl` and `mod` items, `use` lines, `#[derive(...)]`, comments and braces; every function body is exactly `todo!()` or `unimplemented!()`. No other statement, expression, constant, attribute or string, and no change to a manifest or the lock file, with one exception: when the story starts a new Rust crate, also add its manifest `crates/<name>/Cargo.toml` (inside the story paths) and a stub target such as `src/lib.rs`. The manifest holds only `[package]`, `name = "<name>"` and the lines `version.workspace = true`, `edition.workspace = true`, `license.workspace = true` and `publish.workspace = true`: no dependencies, no other table, no comment. Name the path of every file with a stub, and of such a manifest, in `## State` of the handoff. The tests must then compile and fail by name; lint warnings about a stub do not matter.
<!-- section: retry -->

Your previous attempt was rejected:
{previous_attempt}
Try again.

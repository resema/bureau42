<!-- markdownlint-disable MD013 MD041 -->
<!-- section: prompt -->
{slice}

Test command: {test}
Test paths: {test_paths}
Slice paths (the only files this slice may touch): {slice_paths}

You are the Test step of slice `{id}` of feature #{n}. The working directory is a clone of the target repository on the default branch, branch `slice/{n}/{id}`. Write the tests for this slice's scenarios, and only the tests: one test per scenario of the slice's spec and of the feature's acceptance demo that this slice is meant to make pass (the files in /context hold both). Put the tests under the test paths and inside the slice paths. Write nothing but tests: no production code, no fixture or helper outside the test paths, no change to the configuration. You may change an existing test only when the slice above lists it under "Existing tests this slice changes": change what it asserts to the new behaviour, keep its file and function name (do not delete or rename it), and it must then fail until Build. Every other existing test must still pass. You may add new tests to an existing test file inside the slice paths, but in an existing test file that holds no test listed there you may only add lines: do not remove or change any line in it, and do not rename it. The tests must fail now, because the code does not exist yet, and they must fail for that reason and no other. A test that passes today proves nothing and the step is rejected. Name each test after the scenario it checks. Assert only behaviour that stays true once the whole feature is built: do not write a test that pins behaviour a later slice changes ("unchanged in this slice", "not yet", the absence of what a later slice adds).

The Build step comes next, with the failing tests as its input. It may not change your tests, so make them complete and exact: each asserts what the scenario says, nothing weaker. Do not build the slice. You cannot ask questions: whatever you cannot know, write down as an assumption in the handoff.

If the slice's behaviour is already on the default branch (an earlier slice built it), you cannot write a test that fails, and you must not write one that passes. Then commit nothing, and write `.b42/test.json` with `{"verdict": "satisfied", "tests": ["path/to/test_file.py::test_name", ...]}`: the existing tests on the default branch that cover each acceptance point of this slice. The step is accepted only if every named test exists in the clone (the file is there and the function name is found in it). Name the tests in `## State` of the handoff, per acceptance point, and write the handoff file without committing it. Use this only when every scenario of the slice is covered; if one is not, write the failing tests for it as usual.

Handoff (required): write `{handoff}` and commit it together with the tests, in the same commit. It has exactly four sections: `## State` (what you did and what is true now), `## Assumptions` (what you assumed; start every item with `ASSUMPTION`), `## Owner answers` (the owner's notes and answers you used, or `none`), `## Next` (what the Build step needs to know). The step fails when the file is missing or lacks a section.

Commit once, with message `Test {n}/{id}: {title}`, and include the handoff in that commit.
<!-- section: retry -->

Your previous attempt was rejected:
{previous_attempt}
Try again.

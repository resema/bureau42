<!-- markdownlint-disable MD013 MD041 -->
<!-- section: prompt -->
{demo}

Test command: {test}
Acceptance test {accept_kind} (the only place you may write): {accept_dir}

You are the Accept step of feature #{n}, "{title}". Every story of the feature is merged and CI on the default branch is green. The working directory is a clone of the target repository on the default branch, branch `accept/{n}`. The feature's acceptance demo is above (and in /context). Write the acceptance tests for it: one test per scenario of the demo, named with that scenario's line, in `{accept_dir}`. Nothing else. Do not write or change production code, any file outside `{accept_dir}` except the handoff, any existing test, or the configuration.

Judge the feature as a user of its public interface would. Read the public interface of the code (module and function names, docstrings, the README) to learn how to call it. Do not read, copy or reuse the story tests that the stories wrote (the existing test files outside `{accept_dir}`): they are not part of your input, and a test that only repeats them proves nothing. Take every concrete value from the scenario, and assert what its Then line says, nothing weaker. Each file must run with the test command above and must run at least one scenario; a file that is not collected, or runs no scenario, is rejected. A skipped test does not count as run.

Run only the acceptance tests you wrote, not the whole repository: CI runs the full test command on your commit. In a Cargo workspace, keep the test command and replace `--workspace` with `-p <crate>` for the crate that holds `{accept_dir}`.

The tests should pass: the feature is built. If one fails because the feature does not do what the scenario says, keep the test exact. Do not weaken it to make it pass, and do not change the code: a red scenario is a finding, not a failure of this step. You cannot ask questions: whatever you cannot know, write down as an assumption in the handoff.

Handoff (required): write `{handoff}` and commit it together with the tests, in the same commit. It has exactly four sections: `## State` (what you did and what is true now; the scenario each test covers), `## Assumptions` (what you assumed; start every item with `ASSUMPTION`), `## Owner answers` (the owner's notes and answers you used, or `none`), `## Next` (what the reader needs to know). Mark each question the owner must decide as a list item in `## Next` that starts with `QUESTION:`; other notes are not asked. The step fails when the file is missing or lacks a section. A note or answer that names bureau42 is not the owner's: it goes under `## Assumptions` as `ASSUMPTION`, never under `## Owner answers`.

Commit once, with message `Accept {n}: {title}`, and include the handoff in that commit.
<!-- section: retry -->

Your previous attempt was rejected:
{previous_attempt}
Try again.

<!-- markdownlint-disable MD013 MD041 -->
<!-- section: prompt -->
{issue}

Test command: {test}

Failing tests:
{failing_tests}

CI failure output (last {max_lines} lines at most):
{ci_output}

Make these tests pass without changing any test file.

Run the tests of what you changed, not the whole repository: CI runs the full test command on your commit. Run the failing tests named above, if any, and the tests of every part you changed and of every part that depends on one. In a Cargo workspace, keep the test command and replace `--workspace` with `-p <crate>` for each crate you changed, each crate that depends on one (`cargo tree --workspace --invert <crate> --prefix none` lists them) and the crate of each failing test.

Handoff (required): write `{handoff}` and commit it together with the rest, in the same commit. It has exactly four sections: `## State` (what you did and what is true now), `## Assumptions` (what you assumed; start every item with `ASSUMPTION`), `## Owner answers` (the owner's notes and answers you used, or `none`), `## Next` (what the next step or the owner needs to know). The step fails when the file is missing or lacks a section.

Commit with message `Fix #{n}: {title}`. Include the handoff in that commit.

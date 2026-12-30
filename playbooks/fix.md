<!-- markdownlint-disable MD013 MD041 -->
<!-- section: prompt -->
{issue}

Test command: {test}

Failing tests:
{failing_tests}

CI failure output (last {max_lines} lines at most):
{ci_output}

Make these tests pass without changing any test file.

Build and test only what you touch, never the whole suite: the step has a time limit, other runs share the host, and CI runs the whole test command after you. In a Rust workspace run `cargo nextest run -p <crate>` and `cargo clippy -p <crate> --all-targets` for each crate you changed or that holds a failing test, after any setup the test command does first (such as starting a database). Elsewhere, run only the failing tests and the tests of the files or packages you touched.

Handoff (required): write `{handoff}` and commit it together with the rest, in the same commit. It has exactly four sections: `## State` (what you did and what is true now), `## Assumptions` (what you assumed; start every item with `ASSUMPTION`), `## Owner answers` (the owner's notes and answers you used, or `none`), `## Next` (what the next step or the owner needs to know). The step fails when the file is missing or lacks a section.

Commit with message `Fix #{n}: {title}`. Include the handoff in that commit.

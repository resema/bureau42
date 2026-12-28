<!-- markdownlint-disable MD013 MD041 -->
<!-- section: prompt -->
{issue}

Test command: {test}

Failing tests:
{failing_tests}

CI failure output (last {max_lines} lines at most):
{ci_output}

Make these tests pass without changing any test file.

Handoff (required): write `{handoff}` and commit it together with the rest, in the same commit. It has exactly four sections: `## State` (what you did and what is true now), `## Assumptions` (what you assumed; start every item with `ASSUMPTION`), `## Owner answers` (the owner's notes and answers you used, or `none`), `## Next` (what the next step or the owner needs to know). Mark each question the owner must decide as a list item in `## Next` that starts with `QUESTION:`; other notes are not asked. The step fails when the file is missing or lacks a section.

Commit with message `Fix #{n}: {title}`. Include the handoff in that commit.

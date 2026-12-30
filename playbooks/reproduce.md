<!-- markdownlint-disable MD013 MD041 -->
<!-- section: prompt -->
{issue}

Test command: {test}
Test paths: {test_paths}

Write the smallest failing test(s) that show this bug under the test paths. Change nothing else except the handoff below.

Build and run only what you touch, never the whole suite: the step has a time limit, other runs share the host, and CI runs the whole test command after you. In a Rust workspace run `cargo nextest run -p <crate>` for the crate that holds your test, after any setup the test command does first (such as starting a database). Elsewhere, run only your new tests.

Handoff (required): write `{handoff}` and commit it together with the rest, in the same commit. It has exactly four sections: `## State` (what you did and what is true now), `## Assumptions` (what you assumed; start every item with `ASSUMPTION`), `## Owner answers` (the owner's notes and answers you used, or `none`), `## Next` (what the next step or the owner needs to know). The step fails when the file is missing or lacks a section.

Commit once, with message `Reproduce #{n}: {title}`, and include the handoff in that commit. Do not fix the bug.
<!-- section: retry -->

Your previous attempt was rejected:
{previous_attempt}
Try again.

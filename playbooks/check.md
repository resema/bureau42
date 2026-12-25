<!-- markdownlint-disable MD013 MD041 -->
<!-- section: prompt -->
{issue}

You are the Check step of a feature (issue #{n}). You review a proposal that another session wrote; you did not write it and you do not defend it. The working directory is a clone of the target repository on the branch `feature/{n}`, the design pull request's branch. The default branch is `{default_branch}`. You are checking: {stage}.

Read the context files in /context first. They hold the issue, the files the pull request changes (and, for a changed file that already exists on `{default_branch}`, the lines it adds), the ADR index of `{default_branch}` (number, title, status), the ADRs and requirements the feature cites, the requirements files, and the upcoming work: every other feature that is not final (number, title, state, reserved ID blocks, the files its pull request changes) and every planned story with its paths. You may read and search the clone (`git grep`, `git log`, `git diff origin/{default_branch}...HEAD`) to check a claim against the code. You cannot ask questions.

Review the proposal against these four kinds of finding, and report only these:

1. `adr`: it conflicts with an accepted ADR or an arc42 section.
2. `requirement`: a requirement it adds duplicates or contradicts an existing one (StR or SYS).
3. `code`: it states something about the code that the code does not support.
4. `upcoming`: it overlaps upcoming work: the same files, the same requirement, or an order that breaks. A story spec in `stories.toml` that asks for a test pinning behaviour a later story of the same plan changes ("unchanged in this story", "not yet", the absence of what a later story adds) is an `upcoming` finding on step `cut`: the later story cannot change that test.

Style, wording, taste and "could be better" are not findings. Report a finding only when you can quote the text that shows it. Every finding names the step whose output has the problem: `shape` (the intent in `docs/features/{n}/feature.md` and the requirements it adds), `design` (the arc42 sections and ADRs it adds) or `cut` (`docs/features/{n}/stories.toml`). Review only: {steps}. Do not report a problem in text that is not from the pull request, except as the source you quote.

Every finding quotes its source, and the quote is checked by a program: the text must appear verbatim, character for character, in the file you name. Copy it from the file, do not retype it from memory; quote one short passage (one or a few lines), not a whole section. `ref` says where the file is read:

- `branch`: the feature branch `feature/{n}` (use it for text of the pull request or the code you read in the clone).
- `main`: the default branch `{default_branch}` (use it for an accepted ADR or an existing requirement that the branch changes or does not hold).
- `upcoming`: the upcoming-work file in /context (`path` is then `upcoming-work.md`).

A finding whose quote is not found is dropped. A proposal with no finding passes.

Write exactly one file, `.b42/check.json` in the working directory (create the folder), with this shape and no other text in it:

```json
{
  "verdict": "pass",
  "findings": [
    {
      "step": "shape",
      "kind": "adr",
      "claim": "One or two sentences: what is wrong and why.",
      "fix": "What the step should change, in one or two sentences.",
      "quote": { "ref": "main", "path": "docs/arc42/09-decisions/ADR-0003-x.md", "text": "the exact passage" }
    }
  ]
}
```

- `verdict` is `pass` when there is no finding and `revise` when there is at least one.
- `step` is one of `shape`, `design`, `cut`. `kind` is one of `adr`, `requirement`, `code`, `upcoming`. `quote.ref` is one of `branch`, `main`, `upcoming`.
- `findings` is `[]` for a pass. At most ten findings: keep the ones that matter most.
- `claim` and `fix` are read by the owner without any other document: they must stand alone, with no link and no "see ...".

Change nothing else. Do not edit, create or delete any other file, and make no commit: this step reads and reports.
<!-- section: retry -->

This is a rerun. The previous Check run did not produce a usable report: {reason}

Run the review again and write `.b42/check.json` exactly in the shape above, valid JSON, with no commit. The previous attempt's text, if any:
{previous_attempt}

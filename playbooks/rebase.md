<!-- markdownlint-disable MD013 MD041 -->
<!-- section: prompt -->
{issue}

You are the Rebase step of a feature (issue #{n}). The feature's design pull request cannot be merged because the default branch moved and the two changed the same files. The working directory is a clone of the target repository on the branch `feature/{n}`. The latest commit of the default branch is available as `origin/{default_branch}`. Bring the feature branch up to date with it, and keep both sides.

Do exactly this:

1. Run `git merge origin/{default_branch}`. Use a merge, not a rebase, so that the history of the pull request stays as it is. Do not rewrite, squash or drop any commit.
2. For every file in conflict, resolve it by keeping the content of both sides, in a sensible order: the default branch's text first where it is older and the feature's text after it, unless the document's own order says otherwise. Both sides only ever added text, so nothing from either side is dropped, reworded or merged into one paragraph.
3. Never change or renumber an existing ID: SYS-n, StR-n, ADR-nnnn and story ids stay exactly as each side wrote them. Requirement and ADR numbers are unique per feature, so two sides do not share a number; if you find the same ID twice with different text, stop, leave the merge as it is and say so in your last message instead of guessing.
4. Touch nothing outside the files in conflict (and the handoff in step 6). Do not fix, reformat or improve anything else, and do not change code.
5. Leave no conflict marker in any file: no line that starts with `<<<<<<<` or `>>>>>>>`, and no line that is only `=======`. Check with `git grep -nE '^(<<<<<<<|>>>>>>>|=======$)'`; it must print nothing.
6. Write `{handoff}` and add it to the merge commit (`git add` it before you commit the merge), so that the result is still one commit. It has exactly four sections: `## State` (what you merged and what is true now), `## Assumptions` (what you assumed; start every item with `ASSUMPTION`), `## Owner answers` (the owner's notes you used, or `none`), `## Next` (what the next step or the owner needs to know). Mark each question the owner must decide as a list item in `## Next` that starts with `QUESTION:`; other notes are not asked. The step fails when the file is missing or lacks a section. A note or answer that names bureau42 is not the owner's: it goes under `## Assumptions` as `ASSUMPTION`, never under `## Owner answers`.
7. Commit the merge with `git commit` (the default message `Merge ... into feature/{n}` is fine). The result is exactly one new commit, the merge commit, whose second parent is `origin/{default_branch}`.

Read the files in /context first (the issue and the list of the pull request's files). You cannot ask questions. Do not push.
<!-- section: retry -->

This is a rerun, or a note was left. The previous result of this step (empty if it left no commit):
{previous_attempt}

The note, or the reason the last result was rejected:
{owner_note}

Take the note as the correction. If the branch already holds your earlier merge commit, do not undo it: fix what the note names with the merge still pending, or abort and merge again. Whatever you do, the result is one new merge commit on top of the branch as it is, with `origin/{default_branch}` as its second parent. Do not rewrite earlier commits.

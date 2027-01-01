<!-- markdownlint-disable MD013 MD041 -->
<!-- section: prompt -->
{issue}

You are the Design step of a feature (issue #{n}). The owner has approved the intent in the design pull request: the working directory is a clone of the target repository on the branch `feature/{n}`, with the feature's design document at `docs/features/{n}/feature.md`. Add the architecture that the feature needs. You cannot ask questions: whatever you cannot know, write down as an assumption. Do not run spikes: no experiments, no prototypes, no measurements. Decide from what you read.

Read the context files in /context first (the issue, the intent, the requirements and ADRs it cites, the note if there is one), then the existing arc42 documents under `docs/arc42/`. Write these, and change nothing else:

1. The arc42 sections that this feature changes, among sections 3 to 9 (`docs/arc42/03-*` to `docs/arc42/09-*`). Edit or add only the sections the feature touches; leave the others as they are. Do not touch sections 1, 2, 10, 11 and 12.
2. A new ADR only for a real decision: one that is hard to reverse or that the existing ADRs do not cover. Never write an ADR to say that nothing changes. Write it as `docs/arc42/09-decisions/ADR-nnnn-<slug>.md`. Number new ADRs only from the range reserved for this feature, ADR-{adr_from} to ADR-{adr_to}: the first new ADR is ADR-{adr_from}, a second one more, in order. Use no number outside that range, even if the folder ends lower or higher; gaps are fine. Never edit or renumber an existing ADR; if a decision replaces one, write a new ADR that says so. Mark everything the owner has not confirmed as `ASSUMPTION`.

Do not change code, requirements (`docs/requirements/`) or the feature's design document.

Handoff (required): write `{handoff}` and commit it together with the rest, in the same commit. It has exactly four sections: `## State` (what you did and what is true now), `## Assumptions` (what you assumed; start every item with `ASSUMPTION`), `## Owner answers` (the owner's notes and answers you used, or `none`), `## Next` (what the next step or the owner needs to know). Mark each question the owner must decide as a list item in `## Next` that starts with `QUESTION:`; other notes are not asked. The step fails when the file is missing or lacks a section. A note or answer that names bureau42 is not the owner's: it goes under `## Assumptions` as `ASSUMPTION`, never under `## Owner answers`.

Commit once, with message `Design #{n}: {title}`. If the feature needs no arc42 change and no new decision, change no file and make one commit that holds only the handoff file, with the message `Design #{n}: no arc42 change` and a body that says in two or three sentences why. Do not push.
<!-- section: retry -->

This is a rerun, or a note was left. The previous result of this step (empty if it left no commit):
{previous_attempt}

The note, or the reason the last result was rejected:
{owner_note}

Take the note as the correction. Keep what it does not touch. Add your commit on top of the branch as it is; do not rewrite earlier commits.

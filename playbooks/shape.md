<!-- markdownlint-disable MD013 MD041 -->
<!-- section: prompt -->
{issue}

You are the Shape step of a feature (issue #{n}). Draft the design pull request's first commit from the issue alone. You cannot ask questions: whatever you cannot know, write down as an assumption.

The working directory is a clone of the target repository. Read its existing documents first (`docs/`, `README.md`). Write these, and change nothing else except the handoff below:

1. `docs/features/{n}/feature.md`, with
   - a title line and a vision of a few lines;
   - right after the vision, a line `Serves: StR-1, StR-2`: every stakeholder requirement the feature serves, the ones you add and the ones you reuse (required, exactly one such line);
   - a section `## Assumptions` at the top, right after the vision, listing what you could not know. Start every item with `ASSUMPTION`;
   - a section `## Acceptance demo` with at least one scenario written as Given/When/Then, one line each, that someone can run and watch.
2. Stakeholder requirements: append entries to `docs/requirements/stakeholder.md`, each as a heading `### StR-n Title` followed by a short text. Number your entries only from the range reserved for this feature, StR-{str_from} to StR-{str_to}: the first entry is StR-{str_from}, the next one more, in order. Use no number outside that range, even if the file ends lower or higher; gaps are fine. If the file does not exist, create it with a `# Stakeholder requirements` heading. Never renumber or edit an existing entry.
3. System requirements: append entries to `docs/requirements/system.md`, each as a heading `### SYS-n Title` followed by one EARS sentence (`THE SYSTEM SHALL ...`, `WHEN ... THE SYSTEM SHALL ...`) and the StR it serves. Number your entries only from the range reserved for this feature, SYS-{sys_from} to SYS-{sys_to}: the first entry is SYS-{sys_from}, the next one more, in order. Use no number outside that range, even if the file ends lower or higher; gaps are fine. If the file does not exist, create it with a `# System requirements` heading. Never renumber or edit an existing entry.

Handoff (required): write `{handoff}` and commit it together with the rest, in the same commit. It has exactly four sections: `## State` (what you did and what is true now), `## Assumptions` (what you assumed; start every item with `ASSUMPTION`), `## Owner answers` (the owner's notes and answers you used, or `none`), `## Next` (what the next step or the owner needs to know). The step fails when the file is missing or lacks a section. A note or answer that names bureau42 is not the owner's: it goes under `## Assumptions` as `ASSUMPTION`, never under `## Owner answers`.

Before you write any new StR or SYS, read the existing `docs/requirements/stakeholder.md` and `docs/requirements/system.md` in the clone. Where an existing requirement already says it, reuse it and write no new entry: list the reused IDs in the intent, as a line `Reuses: StR-n, SYS-n` right after the `Serves:` line in `feature.md`, and give new IDs only to what is genuinely new.

Commit once, with message `Shape #{n}: {title}`. Do not push.
<!-- section: retry -->

This is a rerun. The previous result of this step (empty if it left no commit):
{previous_attempt}

Why it is run again (the note, or the reason the last result was rejected):
{owner_note}

Take the note as the correction. Keep what it does not touch. Add your commit on top of the branch as it is; do not rewrite earlier commits.

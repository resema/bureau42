# Handoff: Shape #179

## State

- Sixth run, after the Check step's two findings, both fixed:
  - SYS-97: on request the owner lists every recorded decision, critical or
    not, and keeps or undoes it, as StR-22 says. `feature.md` says the same,
    adds `b42 auto review --all` and one demo scenario.
  - SYS-92: covers every `deploy`, `decision` and run `permission` item; "of a
    feature or of a bug" now applies only to `intent`, `cut` and `retry`
    exceptions.
  - No new ID. Nothing was run or tested.
- Fifth run, after the owner's note on two contradictions, both fixed in
  `docs/requirements/system.md`:
  - SYS-93: the pull request test for ADRs and stakeholder requirements now
    applies only to `intent`, `cut` and protected-path items; other items get
    the answer test, so a failed Design or Cut step can still be retried.
  - SYS-97 and SYS-98: a `deny` and a deploy approval offer only `keep`.
  - `feature.md` already said both and is unchanged. No new ID.
- Fourth run, after the Check step's three findings, all fixed:
  - `keep` and `undo` pull requests now go through the merge queue under
    SYS-62; a protected revert needs the owner's approval (SYS-93, SYS-98).
  - SYS-92 now says that bureau42's `retry` and `send back` note count as new
    input, which widens SYS-9.
  - The data-loss rule now names `crates/b42d/src/main.rs` and
    `crates/b42/src/main.rs`, and no longer claims all code that opens the
    database.
  - Changed SYS-92, SYS-93, SYS-98 and the section's intro; no new ID.
- Third run. Worked the owner's answers of 2026-12-27 into
  `docs/features/179/feature.md` (assumptions and seven demo scenarios).
- Changed this feature's own draft entries, keeping their IDs: StR-21, StR-23,
  SYS-90 to SYS-94, SYS-96, SYS-98 and SYS-99. No new ID; the SYS range is
  full.
- Now: a time is required; ADR and stakeholder requirement changes wait;
  `deploy` is approved unless the risk of losing data is high; bug fixes are
  decided within these rules.
- SYS-92 now narrows SYS-66. Added SYS-64 to the reused IDs.
- No code, test or ADR changed. Nothing was run or tested.

## Assumptions

- ASSUMPTION: the risk of losing data is high for any migration that does more
  than add, for changes to deploy, backup and database code, and when the
  deciding agent says so or cannot rate it.
- ASSUMPTION: an item whose pull request changes an ADR or a stakeholder
  requirement gets neither `approve` nor `send back`.
- ASSUMPTION: protected merges are approved only in bureau42's own repository
  and never when they touch the policy, CI, the build, scripts, agent rules,
  playbooks or migrations; bug fixes too.
- ASSUMPTION: a deploy approval is critical and cannot be undone.
- ASSUMPTION: a `deny` and a deploy approval offer only `keep`, no `undo`.
- ASSUMPTION: `drop`, `go on without`, stuck notices, releasing a feature and
  merging a `decision` pull request wait.
- ASSUMPTION: no new money limit; one retry per thing and one send back per
  step each time auto mode is on.
- ASSUMPTION: that one retry or send back counts as new input (widens SYS-9).
- ASSUMPTION: the owner can list every recorded decision on request
  (`b42 auto review --all`) and keep or undo it.
- ASSUMPTION: `keep` and `undo` are no approval of a protected path; `send
  back` or `drop` on a revert ends the `undo` in an exception.

The full list is in `feature.md`.

## Owner answers

Of 2026-12-27:

- Time limit: yes, always set; auto mode ends by itself when it runs out.
- Changing an ADR: waits, also an open question or decision whose answer adds
  or changes one.
- Release for testing: auto mode may approve a deploy, unless it has a high
  risk of losing data.
- High risk of losing data: waits; the draft states how it is rated.
- Adjusting stakeholder requirements: waits, so an intent or cut that adds or
  changes a StR waits.
- Bug fixes: auto mode decides their items, including the protected-path merge,
  within these rules.
- Everything else in the table stays an assumption to confirm.
- Note on the rerun: the ADR and stakeholder requirement pull request test
  applies only to `intent`, `cut` and protected-path items, the answer test to
  the others; a `deny` and a deploy offer only `keep` (still an assumption).
- Note on the sixth run: the Check step's two findings (see State). It holds no
  new owner answer.

## Next

For the owner, at T1:

- Auto mode will rarely pass T1 or T2 for a new feature. Shape mostly adds a
  StR, and a `cut` item is often there because of a new ADR. Features gain
  least; bug fixes, retries and deploys gain most.
- Some bug-fix merges still wait: in other repositories, and those touching a
  `Cargo.toml`, scripts, migrations and the other listed files. Confirm, or say
  which of these bug fixes may merge.
- Auto mode can now approve a protected merge and then deploy it, so protected
  code can go live before you have seen it.

- `crates/b42/src/main.rs` holds the whole CLI, so every deploy that changes
  it now waits for you, also for an unrelated new command.

For Design and Cut:

- This needs a new ADR: it narrows ADR-0021, ADR-0022 (point 6), SYS-62 and
  SYS-66, widens SYS-9, and touches ADR-0006 (who answers T1 and T2).
  ADR-0010 ("no code answers `allow` by itself") still holds.
- The `deploy` item's text names only the titles and migration file names
  (`crates/b42-wire/src/deploy.rs`). Rating the risk needs the changed files
  and the migrations' contents, so the list of files must be complete.
- `b42d` applies migrations at start (`crates/b42d/src/main.rs`) and does not
  ignore missing ones, so removing a migration that has run would stop it.
- A migration is needed for the switch and the record, an `ask` path.
- The daemon is the only writer of this state (SYS-12).
- The deciding run must not itself raise items that it then answers.
- An agent judges text that agents wrote; a misled run can write an item that
  argues for its own approval. The fixed rules must not rest on the item text.
- Merges of `decision` pull requests happen outside the merge queue today
  (`crates/b42-wire/src/decisions.rs`).
- Today's texts name the owner and must not for auto mode's answers: the commit
  message in `decisions.rs`, `Owner's note` in `decision.rs`, "The owner sent
  the pull request back" in `crates/b42-bug/src/lane.rs` and "sent back by the
  owner" in `crates/b42-queue/src/engine.rs`. Design should search for more.
- The lists in SYS-93 and SYS-94 must be kept in step with the `ask` list in
  `bureau42.toml`.
- Undo of an answered question needs the document's `Decided:` mark removed
  again (`crates/b42-inbox/src/decision.rs` has no such rewrite).

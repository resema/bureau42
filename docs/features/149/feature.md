# Plan tab: a roadmap, and planning in it

The owner gets the roadmap back and plans in it. The Plan tab shows one row per
milestone with the columns done, now, next and later. On the selected feature
the owner orders, parks, releases and regroups, and sees which requirements it
fulfils. A new idea starts only when the owner releases it, and bureau42 takes
the next feature in the owner's order. Nothing ahead has a date or an estimate.
The approved drawing: [the tab](../../design/prototypes/plan-roadmap.png),
[a requirement's window][window] and [its source][source].

[window]: ../../design/prototypes/plan-roadmap-requirement.png
[source]: ../../design/prototypes/board/PlanRoadmap.dc.html

Serves: StR-11, StR-12, StR-13
Reuses: SYS-12, SYS-16, SYS-37, SYS-50, SYS-51, SYS-52, SYS-58, SYS-60

## Assumptions

How many features, and in which order:

- ASSUMPTION: at most 2 features of one repository are in `now` at once, set as
  `feature_cap` in `bureau42.toml`. Every feature in `now` counts, also one that
  waits for the owner, is stuck in an exception, or is `built` and not yet
  `accepted`. So two features that wait for the owner hold back `next`.
- ASSUMPTION: the story cap (SYS-37) stays as it is and applies besides.
- ASSUMPTION: features that have started stay in `now`, also above the cap.
- ASSUMPTION: there is one order of `next` across all repositories and
  milestones. A repository with a free place takes its first feature in it.
- ASSUMPTION: a released feature goes to the end of `next`.
- ASSUMPTION: a feature has "started" once its first Shape run began. A send
  back at T1 does not put it back into `next`.
- ASSUMPTION: at the switch, a feature recorded and not yet started goes to
  `later`, so that no feature starts which the owner has not released.
- ASSUMPTION: every new `feature` issue waits in `later`, however it was made:
  the tab, `b42 feature "<text>"`, GitHub or `b42 demo seed-feature`.
- ASSUMPTION: bugs have no order, are not on the roadmap, start at once as
  today and take no place of the cap.

The roadmap:

- ASSUMPTION: the columns follow from the feature: `accepted` is done; started
  and not `accepted` is now; released and not started is next; the rest is
  later. A `dropped` feature is not shown (SYS-55).
- ASSUMPTION: the date in `done` is the day the feature was set `accepted`, in
  the host's time zone. An accepted feature without a recorded day shows none.
- ASSUMPTION: every milestone has a row, also a closed or an empty one. The row
  `no milestone` shows only while it has a feature, although the drawing's
  source always makes it.
- ASSUMPTION: all accepted features stay on the roadmap; the pane scrolls.
- ASSUMPTION: the story level in the build order is no longer printed in the
  Plan tab, because the drawing has none. This replaces that one sentence of
  SYS-60; its naming rules, reused here, hold.

Planning:

- ASSUMPTION: order, park and release act only on a feature that has not
  started. There is no way to stop a started feature, and no drop in the tab.
- ASSUMPTION: an accepted feature cannot be moved, as the drawing's source
  has it. This narrows SYS-51: `b42 milestone add`, `move` and `remove` refuse
  such a feature too.
- ASSUMPTION: `m` moves to the next milestone in number order, then to none,
  then to the first again, as the drawing's source does.
- ASSUMPTION: marking features with `space` and making a milestone with them
  (SYS-55) goes away. A new milestone starts empty.
- ASSUMPTION: `n` asks for the name and the demo sentence before it creates the
  milestone (SYS-50 needs both), not the placeholders of the drawing's source.
- ASSUMPTION: `i` asks for one line of text, opens the issue on the selected
  feature's repository and takes over that feature's milestone, if it has one.
- ASSUMPTION: `b42 feature "<text>"` gets a new option `--milestone M<n>`, and
  `i` does the same as that command. With a milestone, the command checks that
  it exists, opens the issue, records the feature itself without waiting for
  intake (which then finds it known) and puts it into the milestone. If the
  write after the issue fails, it says so: intake records the feature without a
  milestone, and `b42 milestone add` puts it in.
- ASSUMPTION: the other commands are
  `b42 feature earlier|later|park|release F<n>`, `b42 milestone remove F<n>` and
  the existing `b42 milestone new|add|move`. `b42 feature list` prints each
  feature's column and place.
- ASSUMPTION: the plan chat is `claude` as today. It is told the commands and to
  run none that changes something before the owner's yes. Nothing enforces that
  yes. The `y do both` in the drawing is the owner answering in the chat.

Requirements in the tab:

- ASSUMPTION: a feature fulfils the StR of its `Serves:` line and the SYS that
  its design adds or reuses and that its stories build.
- ASSUMPTION: a SYS links to the StR that its own entry names, and a StR to the
  SYS that name it. An older entry that names none shows no link.
- ASSUMPTION: a requirement is fulfilled when at least one story builds it, or
  builds a SYS that serves it, and all of those are `shipped` or `satisfied`.
- ASSUMPTION: with no such story it reads `proposed` while the design is not
  approved, and `no story yet` after that.
- ASSUMPTION: the text is that of the default branch; before the design merges,
  that of the feature's branch. The pane reads it from Postgres (SYS-12).

The pane:

- ASSUMPTION: keys are those of the drawing: `j`/`k` and `h`/`l` select, `K`,
  `J`, `p`, `m`, `n`, `i`, `esc`. To open a requirement without a mouse, `tab`
  goes to the requirement links and `enter` opens one.
- ASSUMPTION: "also works as a click" is wanted, but herdr passing clicks to a
  pane is unconfirmed (G4 design, section 8). Keys must do everything.
- ASSUMPTION: the tab's status bar and sidebar in the drawing are herdr's and
  are not changed by this feature.
- ASSUMPTION: an existing Plan tab is rebuilt into the three panes at the next
  `b42 up`.
- ASSUMPTION: the look test's new reference is rendered from the approved
  drawing as earlier ones were (`docs/design/look-test.md`).

## Acceptance demo

Scenario: the roadmap

- Given features that are accepted, building, released and parked
- When the owner opens the Plan tab
- Then each stands in its milestone's row under done, now, next or later

Scenario: a new idea waits

- Given the daemon runs and a repository is registered
- When the owner runs `b42 feature "export to CSV"` and waits 3 minutes
- Then the feature is in `later` and no Shape run has started

Scenario: a new idea in a milestone

- Given a milestone M1 and one registered repository
- When the owner runs `b42 feature "export to PDF" --milestone M1`
- Then the feature stands at once in M1's row under later

Scenario: release

- Given a parked feature and a free place in `now`
- When the owner selects it and presses `p`
- Then it goes to `next`, and Shape starts for it by itself

Scenario: the owner's order, not the issue number

- Given two features in `now`, and in `next` F24 before F25
- When the owner moves F25 earlier with `K` and a place in `now` gets free
- Then F25 starts and F24 stays in `next`

Scenario: park

- Given a feature in `next`
- When the owner runs `b42 feature park` on it
- Then the tab shows it in `later`, and it does not start

Scenario: regroup

- Given a feature in milestone M1
- When the owner presses `m` until the pane says no milestone
- Then the feature stands in the row `no milestone`

Scenario: a requirement's window

- Given a selected feature with one of four stories shipped
- When the owner opens its stakeholder requirement
- Then the window shows its text, `1 of 4 stories shipped`, links and stories

Scenario: the chat plans

- Given F24 before F25 in `next`, a fake herdr and a fake `claude` on `PATH`
- When `b42 up` builds the Plan tab and `b42 feature earlier F25` is run
- Then `b42 feature list` shows F25 before F24 in `next`
- And the command that starts `plan-chat` names the planning commands
- And it says to change something only after the owner says yes

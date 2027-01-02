# System requirements

IDs are stable: never renumbered, deprecated instead. v1's requirements are
cited as `v1 SYS-n`. Values marked `ASSUMPTION` are not confirmed by the owner.

## G1: a bug fixes itself

From [the G1 design](../design/G1-a-bug-fixes-itself.md), 2026-12-22. The
owner chose every recommended answer; SYS-1 to SYS-15 are approved when the
design PR merges. Decisions: ADR-0001 to ADR-0004.

### SYS-1 Bug intake

WHEN an issue labelled `bug` is opened on a registered repository, THE SYSTEM
SHALL record it as a bug within 2 minutes (`ASSUMPTION`: polling every 30 s).

### SYS-2 Reproduce

WHEN a bug is recorded, THE SYSTEM SHALL run a reproduce step that pushes a
branch `bug/<issue>` whose first commit adds tests and changes nothing else.

### SYS-3 Red proof

WHEN the reproduce commit is pushed, THE SYSTEM SHALL accept it only if the
repository's CI fails on it, every failing test is one the commit added, and it
added at least one. An added test is a test case, by class name and name without
the parametrization suffix, that the JUnit report of the commit has and the
report of its base commit has not; no source is read. A test the base report
could not collect is not added. WHILE CI of the base commit is pending THE
SYSTEM SHALL wait, up to the CI timeout; IF the base commit has no readable
report, THEN THE SYSTEM SHALL raise an Inbox exception and SHALL NOT take any
test for added. (G5 Q3 A.)

ASSUMPTION: the repository's CI runs on every commit of the default branch and
its report names every test, red runs included (for `cargo nextest`,
`--no-fail-fast`). The shape of a nextest report is taken from its
documentation and not yet confirmed on a real one; an ignored test is not in it
and counts as added once it runs.

### SYS-4 Fix

WHEN the red proof holds, THE SYSTEM SHALL run a fix step that adds commits on
the branch and SHALL reject a fix that changes or deletes a test the
reproduce commit added.

### SYS-5 Green proof and pull request

WHEN CI passes on the fix's head, THE SYSTEM SHALL open a pull request that
links the issue and both CI runs, and SHALL put it into the merge queue.

### SYS-6 Merge queue

THE SYSTEM SHALL merge queued pull requests of one repository one at a time:
bring the branch up to date with `main`, wait for CI on the new head, merge
with a merge commit. WHEN CI fails after the update, THE SYSTEM SHALL return
the bug to the fix step once with the failure output, and then raise an
exception.

### SYS-7 Done

WHEN the pull request is merged and CI on `main` passes, THE SYSTEM SHALL
close the issue with a link to the merge commit and mark the bug done.

### SYS-8 Exceptions

WHEN a step cannot reproduce the bug, CI stays red after one retry, a fix
touches a `never:` path or a step exceeds its budget, THE SYSTEM SHALL stop
the bug and raise an Inbox item that says what happened and what the owner
can do.

### SYS-9 Rerun only with new input

THE SYSTEM SHALL refuse to rerun a step with the same input as a failed run;
new input is failure output, an owner answer, text the owner typed into the
run or a changed `main`.

### SYS-10 Inbox

THE SYSTEM SHALL list open Inbox items in the `b42` CLI and in a TUI pane, let
the owner answer one with one of its options, and accept exactly one answer
per item when several are given at the same time.

### SYS-11 Inbox in herdr

WHEN an Inbox item is raised, THE SYSTEM SHALL show a herdr toast, and
`prefix+i` SHALL open the Inbox as an overlay in the active herdr session.

### SYS-12 Live state

THE SYSTEM SHALL keep all live state (bugs, steps, runs, queue, Inbox) in
Postgres, written by the daemon only, and SHALL commit no status to git.

### SYS-13 Demo reset

WHEN the owner runs `b42 demo reset`, THE SYSTEM SHALL put the demo
repository's `main` back to its `baseline` tag, close its open pull requests
and bug issues, delete its other branches and remove its live state.

### SYS-14 Restart

WHEN the daemon starts after a crash, THE SYSTEM SHALL resume or fail each
step and queue entry that was in flight, and SHALL not merge a pull request
twice. WHEN herdr restarts, THE SYSTEM SHALL reopen its panes.

### SYS-15 Cost per run

THE SYSTEM SHALL record per step run its model, tokens and plan usage from the
transcript, and its wall time.

## G2: a feature walks Shape → Cut with two touches

From [the G2 design](../design/G2-a-feature-walks-shape-to-cut.md) and
[the UI design](../design/UI-bureau-herdr.md), 2026-12-23. The owner chose
every recommended answer in both; SYS-16 to SYS-29 are approved when the G2
design PR merges. Decisions: ADR-0005 to ADR-0008.

### SYS-16 Feature intake

WHEN an issue labelled `feature` is opened on a registered repository, THE
SYSTEM SHALL record it as a feature in state `idea` within 2 minutes
(`ASSUMPTION`: the same 30 s polling as SYS-1). `b42 feature "<text>"` SHALL
open such an issue.

WHILE a feature is in state `idea`, WHEN the owner edits its issue, THE SYSTEM
SHALL take over the new title and body (#260). `ASSUMPTION`: later, until the
feature is accepted or dropped, an edit SHALL raise an Inbox item and leave the
feature unchanged.

### SYS-17 Shape

WHEN a feature is recorded, THE SYSTEM SHALL run a Shape step that opens a
design pull request from branch `feature/<issue>` whose first commit drafts
the vision, the stakeholder requirements (StR), the system requirements (SYS)
and the acceptance demo. The step SHALL list what it could not know as
`ASSUMPTION` at the top of the feature's design document.

### SYS-18 Runnable acceptance demo

THE SYSTEM SHALL reject a Shape result whose acceptance demo has no scenario
written as Given/When/Then, and SHALL rerun Shape once with the rejection as
its new input (SYS-9).

### SYS-19 T1 intent

WHEN Shape succeeds, THE SYSTEM SHALL raise one Inbox item of kind `intent`
that links to the design pull request and offers `approve`, `send back` and
`drop`.

### SYS-20 Answer with a note

THE SYSTEM SHALL let the owner add a free-text note to an Inbox answer, and
SHALL require one for `send back`. WHEN a step is sent back, THE SYSTEM SHALL
rerun that step on the same pull request with the note as its new input. WHEN
a feature is dropped, THE SYSTEM SHALL close its pull request and its issue.

### SYS-21 Design

WHEN T1 is approved, THE SYSTEM SHALL run a Design step that adds commits with
the changed arc42 sections (§3 to §9) and any new ADRs to the same pull
request. Design SHALL run no spikes.

### SYS-22 Cut

WHEN Design succeeds, THE SYSTEM SHALL run a Cut step that adds a
`stories.toml` to the pull request: per story an id, a title, the stories it
comes `after`, the paths it may touch and a spec outline. THE SYSTEM SHALL
reject a story plan whose `after` links form a cycle or name an unknown
story.

### SYS-23 T2 cut and its auto-pass

WHEN Cut succeeds, THE SYSTEM SHALL pass T2 without the owner if the pull
request adds no ADR and no story's paths match a `never:` path in
`bureau42.toml`; otherwise it SHALL raise one Inbox item of kind `cut` with
the same options as T1.

### SYS-24 Design pull request merge

WHEN T2 passes, THE SYSTEM SHALL put the design pull request in the merge
queue with no further approval, on the demo project only, and WHEN it is
merged SHALL load its `stories.toml` into Postgres and set the feature to
`planned`.

### SYS-25 Context pack

THE SYSTEM SHALL give each Shape, Design and Cut run a context pack, built by
the daemon: the issue, the sections of StR, SYS and ADRs that the feature
cites by ID, the previous step's result and the owner's note, within a size
limit per step (`ASSUMPTION`: 40 000 characters).

### SYS-26 Two touches

THE SYSTEM SHALL bring a feature from `idea` to `planned` with at most two
owner Inbox items (T1 and T2) when no step fails.

### SYS-27 Feature seeds

WHEN the owner runs `b42 demo seed-feature <n>`, THE SYSTEM SHALL file the
prepared feature idea `n` on the demo repository, and `b42 demo reset` SHALL
also close feature issues and design pull requests and remove their live
state.

### SYS-28 Board

THE SYSTEM SHALL show a `b42 board` pane on a Board tab of bureau42's herdr,
refreshed every 2 s from Postgres: what needs the owner, what runs, and what
shipped today. `b42 board --demo` SHALL show the same screen with fake data.

### SYS-29 Runs tab

THE SYSTEM SHALL open each agent run's run pane on a Runs tab and SHALL
close it 10 minutes after the run ends; the run's transcript SHALL stay in
`runs/<id>` and be listed on the Board.

### SYS-30 Self-contained inbox items

THE SYSTEM SHALL put into every inbox item all the owner needs to decide it:
what is proposed or happened, its context, each option and what it does. An
item SHALL NOT refer the owner to GitHub, a file or another document. (Owner,
2026-12-24.)

### SYS-31 Check

WHEN Shape succeeds, and WHEN Cut succeeds, THE SYSTEM SHALL run a Check step
that reviews the design pull request against the accepted ADRs and arc42
sections, the requirements, the code and the upcoming work, before it raises
T1 or decides T2. THE SYSTEM SHALL keep only findings whose quoted source it
finds verbatim, SHALL rerun the named step once with them as new input, and
SHALL show the findings still open in the T1 or T2 item. T2 SHALL NOT pass on
its own while a finding is open. WHEN Check itself fails (budget, timeout, no
usable report, a commit), THE SYSTEM SHALL rerun it once and then raise the
item anyway, saying in its first line that it was not checked. (Owner,
2026-12-24, ADR-0011.)

### SYS-32 Brief on every pull request

WHEN a step that commits to a pull request branch (Shape, Design, Cut, Rebase,
Reproduce, Fix) succeeds, THE SYSTEM SHALL require it to have written a
handoff file in the branch with the sections State, Assumptions, Owner answers
and Next, and SHALL treat a missing file or a missing section like any other
missing output of the step. THE SYSTEM SHALL build the description of every
pull request it opens from the run, the commits of the branch (oldest first,
without merge commits and `Co-Authored-By:` lines) and each handoff file in
full, capped at 60 000 characters, and SHALL rebuild it after each later step
that pushes. THE SYSTEM SHALL keep the newest handoff of each pull request in
the database. The Check step makes no commit (ADR-0011) and so writes no
handoff. ASSUMPTION: the handoff of a feature is
`docs/features/<n>/handoffs/<step>.md`; that of a bug is
`docs/bugs/<n>/handoffs/<step>.md`. (Owner, 2026-12-24.)

### SYS-33 PRs pane

THE SYSTEM SHALL show, in a pane `prs` of the board tab in place of the daemon
pane, every open pull request bureau42 made, read from the database: its
number, its feature or bug, its current step, what it waits for (a step
running, CI, the merge queue, the owner at T1 or T2, or an exception) and its
CI state, and below the list the brief of the selected pull request, its
newest handoff. THE SYSTEM SHALL run the daemon in a pane `daemon` on the
`runs` tab, and WHEN `b42 up` finds the daemon in the board tab's old pane, it
SHALL restart the daemon in the new pane and turn the old pane into `prs`.
Where that pane sits on the `runs` tab is set by SYS-46. (Owner, 2026-12-24.)

### SYS-34 No duplicate features

WHEN the owner runs `b42 demo seed-feature N`, THE SYSTEM SHALL refuse, naming
the existing issue or feature and saying to run `b42 demo reset` or drop that
feature, if an open `feature` issue on the repository already carries prepared
idea N (same title, or the hidden marker `b42-seed-feature: N` in its body), or
if its database holds a feature for the idea that is not `dropped`. WHEN Shape
writes requirements, THE SYSTEM SHALL have it read the existing StR and SYS of
the target repository first, reuse an existing one instead of restating it, list
the reused IDs in the intent, and write new IDs only for what is genuinely new.
(Owner, 2026-12-24.)

## G3: three stories build in parallel

From [the G3 design](../design/G3-three-slices-build-in-parallel.md),
2026-12-24. The owner chose every recommended answer ("as recommended").
Decisions: ADR-0012 to ADR-0015.

### SYS-35 Test, then Build

WHEN a story starts, THE SYSTEM SHALL run a Test step that writes the story's
scenarios as tests only (with empty stubs where SYS-68 allows them), and CI
SHALL fail on exactly them; THEN THE SYSTEM
SHALL run a Build step that writes the code, SHALL NOT let it change tests, and
CI SHALL pass. Which tests the Test step added, and that a named test is still
there, is read from the reports of its commit and of its base commit, as in
SYS-3. The Test step MAY add tests, and of the existing tests it SHALL
change only those the story plan names, keeping their file and name; in an
existing test file that holds no named test it SHALL only add lines. CI SHALL
fail on the named tests too. A rejected result reruns the step once with the
reason as new input; a second rejection is an Inbox exception. (Owner,
2026-12-24, ADR-0012; owner decision 2026-12-25.)

ASSUMPTION (owner's decision 2026-12-24, text not yet confirmed, no ID yet): IF
the story's behaviour is already on the default branch, THEN the Test step MAY
end with a verdict `satisfied` instead of a failing test: it commits nothing,
writes `.b42/test.json` (`{"verdict": "satisfied", "tests": [...]}`) and its
handoff naming the existing tests that cover each acceptance point. THE SYSTEM
SHALL accept the verdict only if every named test exists in the clone (the file
is there and the function name is found); otherwise it SHALL reject it like any
Test run, rerun once with the reason, then raise an exception. An accepted
story is `satisfied`: no branch, no pull request.

### SYS-36 Story pull request

THE SYSTEM SHALL open one pull request per story from the default branch, on
branch `story/<n>/<id>`, and the merge queue SHALL merge it on its CI proof
with no owner approval on the demo project. (Owner, 2026-12-24, ADR-0013.)

### SYS-37 Story scheduling

WHEN every story in a story's `after` list is `shipped` (ASSUMPTION: or
`satisfied`, see SYS-35), THE SYSTEM SHALL
start it, with at most 3 stories building at once per repository
(`ASSUMPTION`: default 3, `story_cap` in `bureau42.toml`). THE SYSTEM SHALL
schedule without an agent. (Owner, 2026-12-24, ADR-0013.)

WHILE a run of a story goes on, THE SYSTEM SHALL handle other work of the
repository on its next scheduler pass, drive no story twice at once, and hold
the cap across passes and features. (Owner, 2026-12-25.)

### SYS-38 Usage guard

WHILE plan usage is at 85 % or more of its window, THE SYSTEM SHALL NOT start
a run; runs in flight SHALL finish. (Owner, 2026-12-24, ADR-0013.)

This holds for the 5-hour and the seven-day window: either one stops new runs,
and THE SYSTEM SHALL say which window holds and when it frees. (Issue #233.)
ASSUMPTION: one limit applies to both windows, and what is expected of runs in
flight is counted against the 5-hour window only.

WHILE runs are in flight, THE SYSTEM SHALL start a run only if the usage, the
usage expected of the runs in flight and that of the new run together stay
under 85 % of the window. (Owner, 2026-12-25.) ASSUMPTION: a step's expected
usage is the 0.75 quantile of its last 20 runs with usage, 0.25 pu when it has
none; a run still `running` after 120 minutes counts no more.

The 85 % is the default: `usage_limit_percent` (1 to 100) in the host's settings
file `~/.config/bureau42/config.toml` replaces it from the next pass on, without
a restart. At 100, runs in flight keep nothing free. While the file is not
valid, no new run starts and the daemon log says why. (Owner, 2026-12-26.)

THE SYSTEM SHALL NOT estimate the plan usage already spent, neither for the
guard nor in the cost pane or the cost line. WHEN the newest reading of the plan
usage is older than 30 minutes or its window has reset, THE SYSTEM SHALL read
the actual usage from Claude Code on the host, at most once a minute after a
failure. IF the usage cannot be read, THEN THE SYSTEM SHALL NOT start a run and
SHALL say why in the daemon log and the cost pane. (Owner, 2026-12-26, #145.)

THE SYSTEM SHALL NOT start a run on a reading older than a few minutes; it
SHALL read the usage again first. WHEN the usage read has a week line and no
current-session line, THE SYSTEM SHALL take the 5-hour window as 0 % used.
(Issue #208.) ASSUMPTION: "a few minutes" is 5, and the usage is read anew
from 4 minutes on; the cost pane still shows a reading for 30 minutes.

IF a run hits Claude's usage limit, THEN THE SYSTEM SHALL end it with the reason
`usage-limit`, treat it as a wait and not as a failure, and start no run before
the reset time Claude named. (Issue #159.) ASSUMPTION: the message is a
transcript line of the model `<synthetic>`; when its reset time cannot be read,
the guard decides from the next valid reading, and the wait for the limit itself
ends after 30 minutes at the latest.

### SYS-39 Story paths

IF a story diff changes a file outside the story's `paths`, or a `never:`
path, THEN THE SYSTEM SHALL reject it, rerun the step once with the reason,
and then raise an exception. (Owner, 2026-12-24, ADR-0013.)

### SYS-40 Story conflict

WHEN the queue reports a conflict on a story pull request, THE SYSTEM SHALL
run Rebase and, if CI is then red or Rebase fails, run one Resolve step with
the two diffs, both story specs and the failing output; a second failure
SHALL raise an Inbox exception. (Owner, 2026-12-24, ADR-0014.)

### SYS-41 Built feature

WHEN every story of a feature is `shipped` and CI on the default branch is
green, THE SYSTEM SHALL set the feature to `built`. (Owner, 2026-12-24,
ADR-0015.)

ASSUMPTION (owner's decision 2026-12-24, text not yet confirmed, no ID yet): a
story that is `satisfied` counts as `shipped` here. CI is judged at the merge
commit of the last shipped story's pull request; when every story is
`satisfied` there is none, and ASSUMPTION: CI is judged at the current head of
the default branch. ASSUMPTION (#155): a `dropped` story keeps the feature from
`built` until the owner answers. Once no other story can move on, one Inbox item
asks: `go on without` drops the waiting stories too, and the feature is `built`
without them; `drop` drops the feature. With no story `shipped` only `drop` is
offered.

### SYS-42 Feature workspace

WHILE a feature is `building`, THE SYSTEM SHALL show a herdr workspace with
its steps, stories, DAG and run panes, and SHALL close it 10 minutes after the
feature is `built`, also when it is `accepted` sooner. (Owner, 2026-12-24,
ADR-0015; 2026-12-25.)

### SYS-43 No touch to built

THE SYSTEM SHALL bring a feature from `planned` to `built` without an owner
touch unless an exception is raised. (Owner, 2026-12-24, ADR-0015.) An Inbox
answer given after `built` does not count as a touch. (Owner, 2026-12-25.)

### SYS-44 Runs without prompts

WHEN an interactive step starts, THE SYSTEM SHALL start it with its directories
trusted and tell it to use only allowed tools, so that a step raises no
permission prompt in normal work; a prompt that still happens is raised as an
inbox item (ADR-0010) and counted. (Owner, 2026-12-24.)

### SYS-45 Cost and DB panes

THE SYSTEM SHALL show, on a `data` tab of herdr, a cost pane (what the step
runs cost in pu and in dollars: today, this month, per step kind and per
container, with the plan window and the mark where new runs wait) and a
read-only database pane (migration, size, daemon heartbeat, what to watch, row
counts per table). A pu SHALL cost $4 and the monthly budget SHALL be $200.

### SYS-46 Runs tab strip

THE SYSTEM SHALL keep the run panes of the `runs` tab on top, side by side as
columns (a grid from the fourth run on), and along the bottom of the tab a
fixed strip, 20 % of its height, split into columns: the pane `daemon` (the
daemon's log) and the pane `cli`, a login shell of the owner's `$SHELL` in the
bureau42 checkout, from which the owner runs `b42` commands and can start
another daemon. THE SYSTEM SHALL hold the place of the run panes with a pane
`runs` that the first run pane splits off, so that the strip stays at the
bottom while no run exists. WHEN `b42 up` finds a `runs` tab built with the
daemon pane on top, it SHALL move the daemon pane to the strip, and where that
is not possible restart the daemon in a new pane of the strip; WHEN it finds a
pane `cost-line` in the strip, it SHALL close it. ASSUMPTION: the
columns take 50 % (`daemon`) and 50 % (`cli`). (Owner, 2026-12-24.)

## G4: a milestone is reached and closes itself

From [the G4 design](../design/G4-a-goal-is-reached-and-closes-itself.md),
decided 2026-12-25 (Q1 to Q13 A). Decisions: ADR-0017, ADR-0018 and ADR-0019.

### SYS-47 Accept step

WHEN a feature is `built`, THE SYSTEM SHALL run an Accept step that writes
acceptance tests from the feature's `## Acceptance demo` and the public
interface of the code, with no story test or story diff in its context pack, one
test per scenario, and only under `tests/acceptance/<n>/` (ASSUMPTION: the
`acceptance` key of `bureau42.toml`, a folder or one file with `<n>` for the
feature, names another place, such as `crates/b42-acceptance/tests/f<n>.rs`;
SYS-48, SYS-49 and SYS-54 mean that place too). THE SYSTEM SHALL
reject a result that changes any other file (the handoff excepted) or a `never:`
path, or that leaves no test. THE SYSTEM SHALL also reject a green CI run
whose JUnit report does not show at least one acceptance test that ran and
passed in every test file of the step, or is missing or unreadable; a skipped
test did not run. A rejected result reruns the step once with the reason as new
input; a second rejection is an Inbox exception. That each scenario has its own
test is not checked. A feature with no `## Acceptance demo` is an Inbox
exception. The tests go through `accept/<n>` and a pull request into the merge
queue on their CI proof, with no owner approval (demo project only). The step
runs with the runner's default model, budget and timeout; a cap for Accept is
set after the first real runs are measured. The acceptance scenarios must be
runnable as plain tests. (G4 Q1 A, section 2; owner decision 2026-12-25.)

### SYS-48 Accepted feature

WHEN the acceptance tests are merged and CI on the default branch is green at
the merge commit, THE SYSTEM SHALL set the feature `accepted`. The feature
stays `built` until then, also while an Accept exception waits for the owner.
IF CI is red at that merge commit on an acceptance test, THEN THE SYSTEM SHALL
raise no exception: the monitor opens the bug (SYS-54), and THE SYSTEM SHALL set
the feature `accepted` once CI on the head of the default branch is green. IF CI
is red there with no red acceptance test, THEN THE SYSTEM SHALL raise an Inbox
exception whose `retry` reads CI at the merge commit again. IF the merge queue
entry of the acceptance pull request fails or is cancelled, THEN THE SYSTEM
SHALL queue the pull request again once; a second failure is an Inbox
exception, and `retry` counts afresh. (G4 Q1 A and Q3 A; owner decisions
2026-12-25.)

### SYS-49 Red acceptance test

WHEN an acceptance test is red on its own scenario, THE SYSTEM SHALL open one
issue labelled `bug` per failing test, with the feature's scenarios, the test
output and the marker `<!-- b42:acceptance feature=<n> test=<path>::<name> -->`,
and none while an open issue carries the same marker. A test run that names no
failing test, names one outside `tests/acceptance/<n>/`, or has no readable
report is a rejected result, not a red scenario (SYS-47). WHEN the bug lane has
fixed every one of these bugs, THE SYSTEM SHALL run the Accept step again. A
bug issue closed before the bug lane took it in counts as dropped. THE
SYSTEM SHALL raise an Inbox exception when an acceptance test is red a second
time, and when one of these bugs was dropped. (G4 Q2 A.)

### SYS-50 Milestones in Postgres

THE SYSTEM SHALL keep milestones as tags in Postgres: a name, one demo sentence
and a state (`open` or `closed`); a feature has at most one milestone, and a
feature without a milestone is allowed. Milestone names are unique across all
repositories. A milestone is addressed by its number; the name is a label. WHEN
a feature is dropped, THE SYSTEM SHALL clear its milestone link in the same
write, and SHALL refuse to put a dropped feature into a milestone. (Owner,
2026-12-25, G4 Q4 and B1 decisions 1, 3, 4.)

### SYS-51 Milestone commands

THE SYSTEM SHALL let the owner create a milestone, rename it, list milestones,
put a feature into a milestone and move a feature to another milestone with `b42
milestone`, with no pull request; `add`, `move` and `rename` take the
milestone's number, and `list` shows it. A built feature may go to `accepted` or
`dropped`, not to `exception`. The Plan tab move is added with its own step (G4
B6). (Owner, 2026-12-25, G4 Q5 and Q10, and B1 decisions 2 and 4.)

### SYS-52 Milestone closes itself

WHEN every feature of a milestone is `accepted` or `dropped`, at least one is
`accepted`, and CI on the default branch of every repository with a feature in
the milestone is green, THE SYSTEM SHALL close the milestone without an owner
touch, and SHALL reopen it when this stops holding. WHEN the features meet the
rule, no repository's CI is red and one is pending or cannot be read, THE SYSTEM
SHALL leave the milestone as it is. (Owner, 2026-12-25, G4 Q6 and ADR-0018.)

### SYS-53 The monitor watches the default branch

THE SYSTEM SHALL read CI of the head of every registered repository's default
branch after it moved, and SHALL run CI of that head again once a day
(`ASSUMPTION`: 24 h) while the repository has an `accepted` feature, without an
agent and without plan usage. THE SYSTEM SHALL read the same commit once per CI
run, SHALL start one run after a downtime, and SHALL say in one status line per
repository when the run cannot be started, when a green run shows no passed
acceptance test of an `accepted` feature, and when the head is red with no red
acceptance test (then no issue and no Inbox item; Owner decision 2026-12-25).
(G4 Q7 A, ADR-0019.)

### SYS-54 A red acceptance test is a bug

WHEN CI of the head of the default branch is red on a test under
`tests/acceptance/<n>/` and feature `<n>` is `accepted` or `built`, THE SYSTEM
SHALL open one `bug` issue for that test, and none while an open issue carries
its marker, and SHALL keep the feature's milestone open while that issue is
open. THE SYSTEM SHALL count the marked test as red proof in the bug lane
(SYS-3), and SHALL tolerate there the tests that the report of CI at the commit
the reproduce branch started from shows red. A marked test with a
parametrization suffix stands for that case only. A red test that is neither
marked, added by the reproduce commit nor red at that commit SHALL reject the
proof, and so SHALL a run in which neither an added nor the marked test is red.
For that commit's report, pending or missing, SYS-3 holds. The fix still has to
turn every test green (SYS-5). WHEN CI of the head of the default branch is
green and its report shows the marked test passed, THE SYSTEM SHALL close the
bug issue with a comment instead of running the reproduce step or the first fix
step, and instead of the "cannot reproduce" rerun and exception. A test that is
absent or skipped, or CI that is pending, red or without a readable report, is
not green. A bug with a pushed fix goes on. (G4 Q8 A; owner decisions
2026-12-25; ADR-0019.)

### SYS-55 Milestones in the Plan tab

Deprecated by SYS-80, SYS-81 and, for its last sentence, SYS-85.

THE SYSTEM SHALL show the milestones in the Plan tab, each with its features and
their stories, and the features without a milestone in a last group `no
milestone`, shown only while it has a feature. A dropped feature is not shown.
THE SYSTEM SHALL let the owner move a feature to another milestone there, and
make a new milestone with the marked features in one transaction. The tab has no
way to take a feature out of its milestone. (Owner, 2026-12-25, G4 Q9 and Q10,
and the G4 B6 decisions.)

### SYS-56 From accepted to closed without the owner

WHEN a feature is `built`, THE SYSTEM SHALL bring it to `accepted`, and its
milestone to `closed` once SYS-52 allows it; WHEN the monitor finds a red
acceptance test, THE SYSTEM SHALL bring its bug to `done` and the milestone back
to `closed`; both without an owner touch unless an exception is raised. (G4 Q11
A; shown by the live run in [the G4 results](../design/G4-results.md).)

### SYS-57 A feature says which stakeholder requirements it serves

WHEN Shape commits, THE SYSTEM SHALL reject the result unless `feature.md` has
exactly one line `Serves: StR-1, StR-2`, naming at least one entry, and each StR
it names is a heading of `docs/requirements/stakeholder.md` on the feature's
branch, new or reused. (ADR-0020 decision 2.)

### SYS-58 A story says which system requirements it builds

WHEN Cut commits, THE SYSTEM SHALL reject the plan unless every story has
`builds` with at least one `SYS-n` that is a heading of
`docs/requirements/system.md` on the feature's branch, and every SYS the branch
adds to the default branch's file is built by a story. A reused SYS may be named
and needs no story. WHEN the plan is merged, THE SYSTEM SHALL load `builds` into
Postgres. (ADR-0020 decision 2 and Q5 A.)

### SYS-59 A story number is never reused

WHEN Cut commits, THE SYSTEM SHALL reject the plan unless every story has a
positive `n` that no other story of the plan has, and that no earlier accepted
plan of the feature gave to another slug. WHEN the plan is merged, THE SYSTEM
SHALL load `n` into Postgres; a story loaded without one takes its position.
(ADR-0020 decision 3 and Q4 A.)

### SYS-60 Names on screen

THE SYSTEM SHALL name a milestone `M1`, a feature `F54` (its issue number) and a
story `F54.2 <slug>` in the Plan tab, `b42 feature`, `b42 feature list`, `b42
feature report`, `b42 milestone`, the feature workspace, the titles and texts of
the Inbox items about a feature or story, and the title of a story's pull
request (`F54.2 csv-export: <title>`). The reference column of the board, steps,
PRs, runs, inbox and data panes, the run pane titles and permission items, and
the daemon's feed SHALL name a feature `demo F54`, a story (a story's run or
Inbox item) `demo F54.2`, and a bug `demo#16`. The Plan tab SHALL print each
story's level in the build order. A story's exception item SHALL show the story
with its levels above it (`M1 › F54 › F54.2 csv-export`, or without `M1`). `b42`
SHALL accept `54` or `F54`, and `1` or `M1`. Stored Inbox subjects, branch
names, bugs and pull request numbers keep their forms. (ADR-0020 decision 3;
`ASSUMPTION`: a list that can hold several repositories keeps the repository
name, `demo F54`.)

### SYS-61 The host runs nothing an agent left in its clone

WHEN an agent has run, THE SYSTEM SHALL run no git command on the host in the
agent's clone, and SHALL read the result and push it from a repository the
daemon made itself, so that no hook, configuration or attribute of the clone
runs a program or changes where a push goes. THE SYSTEM SHALL refuse a clone
whose `.git` is not a plain directory or leads to another place (symlink,
`commondir`, alternates). WHEN the host reads or writes a file an agent can
write (the clone, the run's home), THE SYSTEM SHALL follow no symlink in any
part of its path, read only a regular file up to a size limit, and never block
on it. (`ASSUMPTION`, to be confirmed by the owner.)

## G5: bureau42 builds itself

### SYS-62 Protected paths ask the owner

WHEN a pull request in the merge queue changes, adds, deletes or renames a file
under an `ask` path of the default branch's `bureau42.toml`, THE SYSTEM SHALL
NOT merge it before the owner approves, and SHALL raise one Inbox item with the
paths, the pull request's link and a summary, and the options `approve`, `send
back` (note needed, the step's new input) and `drop` (closes the pull request).
THE SYSTEM SHALL ask again when the protected files' content at the head to be
merged differs from what was approved. WHEN a pull request touches a `never`
path, THE SYSTEM SHALL NOT merge it. THE SYSTEM SHALL match `ask` and `never`
without regard to case, and WHERE either is set SHALL count a path with
non-ASCII characters as protected. (G5.Q2 A; ADR-0021.)

WHEN the owner sends a bug's pull request back, THE SYSTEM SHALL give the note
to every later fix run. WHERE the note asks for a test, THE SYSTEM SHALL accept
new tests despite the rule against changing test files, still reject a change
to a file of the reproduce commit, and, when no test is added, say so at the
top of the pull request's description. (`ASSUMPTION`, to be confirmed by the
owner; bug #187.)

### SYS-63 Required checks succeed

WHERE `bureau42.toml` names `checks`, THE SYSTEM SHALL count a commit of a
branch `bug/`, `story/` or `accept/` as green only when each named check (a
check run of that name, or of a called workflow, as `ci / <name>`) succeeded on
it; a skipped, neutral or missing one is pending. The merge queue and the lanes
SHALL use the same rule. (G5.Q2 A; ADR-0021.)

### SYS-64 A deploy goes live or goes back

WHEN `b42 deploy` is given a commit or `--main`, THE SYSTEM SHALL build it from
a clone of its own into a release of its own, start no new step and no new
merge, wait up to a limit until none runs, back up the database and check that
the backup restores, apply the new migrations to the restored copy before the
live database, and switch `current` to the release. WHEN no heartbeat of the new
commit arrives within 2 minutes, THE SYSTEM SHALL bring back the old release,
restore the backup only if a migration ran, lift the hold and raise an Inbox
exception with the reason and the last log lines. THE SYSTEM SHALL record every
step, so that running `b42 deploy` again finishes or undoes a deploy that died.
(G5.Q4 A; ADR-0022.)

### SYS-65 The daemon is supervised

WHEN `b42d` crashes, THE SYSTEM SHALL start it again after a growing pause, and
SHALL stop and say why at the third crash within 10 minutes (`ASSUMPTION`). WHEN
the daemon is stopped by a signal or ends with success, THE SYSTEM SHALL NOT
start it again. THE SYSTEM SHALL never run two daemons for one `B42_HOME`, and
SHALL leave none behind without its supervisor. (G5.Q5 A; ADR-0022.)

### SYS-66 A deploy needs the owner's answer

WHILE a green default branch of bureau42's own repository (a setting, none by
default) is ahead of the running commit, THE SYSTEM SHALL keep one open Inbox
item `deploy` for its head, with the merged pull request titles, whether it has
migrations, and the options `approve` and `later`. WHEN the answer is
`approve`, THE SYSTEM SHALL start the deploy of that commit; WHEN it is `later`,
THE SYSTEM SHALL wait for the next green head. THE SYSTEM SHALL NOT deploy
without that answer or a person's command. (G5.Q4 A; ADR-0022.)

### SYS-67 The live database is closed to the agents

THE SYSTEM SHALL publish the database ports on 127.0.0.1 only and SHALL keep the
password of the live database in the Keychain, in no file of the repository.
WHEN `B42_DATABASE_URL` is not set, `b42` and `b42d` SHALL connect with the
password of that item. THE SYSTEM SHALL put the password in no command line,
log, error text, pane or container of a run. WHEN `b42 db rotate-password` runs,
THE SYSTEM SHALL give the role a new random password, sent as a SCRAM verifier,
and SHALL prove a new login with it before it replaces the old item; WHEN a step
fails, the database SHALL stay reachable with the old password or with one kept
in the Keychain. (G5.Q6 A. `ASSUMPTION`: the port alone does not keep a
container out, so the password does.)

### SYS-68 A Test step may add empty stubs

WHERE `bureau42.toml` sets `stubs = "todo!()"`, THE SYSTEM SHALL let the Test
step of a story add, outside the test paths, `.rs` lines that only declare:
signatures, types, `trait`, `impl`, `mod` and `use` items, `#[derive]`, comments
and functions whose body is exactly `todo!()` or `unimplemented!()`. THE SYSTEM
SHALL reject a Test commit that removes or changes a line there, adds anything
else or touches a `never` path, or whose handoff does not name the files with
stubs. THE SYSTEM SHALL reject a Build step that leaves more `todo!()` or
`unimplemented!()` in a file than the default branch has in it. WHEN CI fails on
a Test commit and no test is reported as failed, THE SYSTEM SHALL tell the step
to add a stub. The reproduce step of a bug gets no stubs. (G5 Q3 A; ADR-0012.)

ASSUMPTION (bug #268): the Test step may also add the manifest of a new crate,
`crates/<name>/Cargo.toml`: `[package]`, `name = "<name>"` and the keys
`version`, `edition`, `license` and `publish` with `.workspace = true`, with no
dependencies and nothing else.

ASSUMPTION: the daemon reads the added lines only, not where they land, and no
Rust beyond this list; a new variant of an enum that is matched exhaustively
cannot be stubbed.

### SYS-69 A repository's own rules reach every step

WHERE the default branch's `bureau42.toml` has `notes`, THE SYSTEM SHALL end the
prompt of every agent step of that repository with them. THE SYSTEM SHALL refuse
`notes` of more than 2000 characters (`ASSUMPTION`). (G5.B8.)

## Feature 141: show when the factory is stuck

From [the feature](../features/141/feature.md). Approved with design PR #142.
The limits are first guesses and may be constants.

### SYS-70 The stuck command

WHEN `b42 stuck` is run, THE SYSTEM SHALL read Postgres once, print one line for
each thing that is stuck with what it is and since when (except a daemon that
never had a heartbeat, SYS-71), and end with exit code 1, or, when nothing is
stuck, print only `nothing is stuck` and end with exit code 0. (StR-1.)

### SYS-71 A silent daemon

WHILE no deploy is under way, WHEN `b42 stuck` finds no daemon heartbeat for 2
minutes, THE SYSTEM SHALL report the daemon as stuck since its last heartbeat,
or, when there never was one, as `no heartbeat yet` with no time. (StR-1.
`ASSUMPTION`: a deploy is under way while its hold is at most 60 minutes old;
a database with no heartbeat ever counts as silent, and the wording for it.)

### SYS-72 An unanswered Inbox item

WHEN `b42 stuck` finds an Inbox item, other than one the observer raised
(SYS-79), without an answer for 10 minutes, THE SYSTEM SHALL report that item as
stuck since it was raised. (StR-1. `ASSUMPTION`: the observer's own items do not
count as stuck.)

### SYS-73 A long-running step

WHEN `b42 stuck` finds a step run that has been running for 30 minutes, THE
SYSTEM SHALL report that step as stuck since it started. (StR-1.)

### SYS-74 A queue entry that does not move

WHEN `b42 stuck` finds a pull request that has been in the merge queue for 30
minutes without a change, THE SYSTEM SHALL report it as stuck since its last
change. (StR-1. `ASSUMPTION`: the states `queued`, `updating` and `checking`,
and the entry's `updated_at`.) THE SYSTEM SHALL NOT report a `queued` entry
while an entry of the same repository that was added before it is `updating` or
`checking`, nor, while a queue run holds the repository, while any of its
entries is. WHILE a queue run holds the repository, THE SYSTEM SHALL report an
entry in `checking` only after 60 minutes without a change. (Bug #202.
`ASSUMPTION`: the 60 minutes, and that the run's lock shows it is waiting for
CI.)

### SYS-75 An unreadable database is not "nothing is stuck"

IF `b42 stuck` cannot read the database, THEN THE SYSTEM SHALL say so and end
with exit code 1. (StR-1. `ASSUMPTION`: also when it does not answer within 10
seconds.)

### SYS-76 The stuck command only reads

THE SYSTEM SHALL change nothing, neither in Postgres nor elsewhere, when `b42
stuck` runs. (StR-1.)

### SYS-77 The observer looks every minute

WHILE `b42 supervise` runs, also after it gave up starting `b42d`, THE SYSTEM
SHALL look every minute, outside `b42d` and without delaying its supervision,
for what is stuck by the rules of SYS-71 to SYS-74 and SYS-79, and repair
nothing. (StR-2. Owner, 2026-12-26. `ASSUMPTION`: it goes on after the give-up
of SYS-65, and first looks after one minute.)

### SYS-78 The observer on the daemon pane

WHEN the observer looks, THE SYSTEM SHALL show on the daemon pane that it is
alive and one line for each thing that became stuck or has cleared since its
last look, an unreadable database being shown there only and clearing nothing.
(StR-2. Owner, 2026-12-26. `ASSUMPTION`: the sign of life is one line per look,
and nothing is called cleared while the database cannot be read.)

### SYS-79 The observer's Inbox item

WHEN a daemon, step or queue entry becomes stuck and waits for no open Inbox
item, THE SYSTEM SHALL raise one Inbox item that says what is stuck, since when
and what the owner can do, with the one answer `ok`, never a second one while
that thing stays stuck, close it if it is still unanswered when the thing has
cleared, write nothing else, and count no such item as a stuck thing, neither
in the observer nor in `b42 stuck`. (StR-2. Owner, 2026-12-26: the observer
writes only its own items, an exception to "by the daemon only" of SYS-12, and
raises no item about an item. `ASSUMPTION`: no choice is offered, and a step or
entry that waits for an item gets none.)

## Feature 149: a roadmap in the Plan tab, and planning in it

From [the feature](../features/149/feature.md). Approved with design PR #150.
SYS-80 and SYS-81 replace the tree and the marking of SYS-55, SYS-85 replaces
its "no way to take a feature out of its milestone", and SYS-82 and SYS-83
replace the start of Shape on recording in SYS-17. SYS-80 and SYS-81 also
replace SYS-60's sentence that the Plan tab prints each story's level in the
build order (`ASSUMPTION`: the drawing has no levels); the rest of SYS-60
holds. SYS-85 narrows SYS-51: a feature in `done` can no longer be put into or
moved to a milestone (`ASSUMPTION`).

### SYS-80 The roadmap

THE SYSTEM SHALL show in the Plan tab a roadmap with one row per milestone, a
last row for the features without one, and the columns `done` (accepted), `now`
(started and not accepted), `next` (released and not started, in the owner's
order) and `later` (parked), leaving out dropped features. (StR-11.)

### SYS-81 What a feature shows

THE SYSTEM SHALL show each feature on the roadmap with its state, its stories
with theirs, the day of acceptance when it is in `done`, and its place when it
is in `next`, and SHALL show no estimate and no date for anything not done.
(StR-11.)

### SYS-82 A new idea waits

WHEN a feature is recorded, THE SYSTEM SHALL put it into `later` and SHALL start
no step for it until the owner releases it. (StR-12.)

### SYS-83 The next feature in the owner's order

WHILE a repository has fewer features in `now` than its feature cap
(`ASSUMPTION`: 2, `feature_cap` in `bureau42.toml`), THE SYSTEM SHALL start the
first of that repository's features in the owner's order of `next`, whatever its
issue number. (StR-12.)

### SYS-84 Order, park and release

WHEN the owner moves a feature of `next` earlier or later, parks it, or releases
a feature of `later`, THE SYSTEM SHALL keep the new column and order in
Postgres, putting a released feature last in `next`, and SHALL refuse each of
these for a feature that has started. (StR-12. `ASSUMPTION`: the last two
rules.)

### SYS-85 Planning on the selected feature

THE SYSTEM SHALL let the owner, in the Plan tab, order, park or release the
selected feature, move it to a milestone or to none, create a milestone and file
a new idea, and SHALL offer no action that the feature's column does not allow,
moving a feature in `done` being refused also by `b42 milestone add`, `move` and
`remove`. (StR-12. `ASSUMPTION`: a feature in `done` cannot be moved; this
narrows SYS-51.)

### SYS-86 Every planning action is a command

THE SYSTEM SHALL offer every planning action of the Plan tab also as a `b42`
command with the same rules, where `b42 feature "<text>" --milestone M<n>` opens
no issue for an unknown milestone and otherwise opens it, records the feature
and puts it into that milestone before it ends, and SHALL tell the plan chat
these commands and to run one that changes something only after the owner's yes.
(StR-12. `ASSUMPTION`: the option and its steps; the yes is not enforced.)

### SYS-87 The requirements of the selected feature

WHEN a feature is selected in the Plan tab, THE SYSTEM SHALL list the
stakeholder and system requirements it fulfils by ID and title, and say so when
it has none yet. (StR-13.)

### SYS-88 A requirement's window

WHEN the owner opens a listed requirement, THE SYSTEM SHALL show in a window its
full text, whether it is fulfilled, the linked requirements, each of which can
be opened, the stories that build it with their states, and the feature and file
it is from. (StR-13.)

### SYS-89 The tab follows the drawing

THE SYSTEM SHALL lay out the Plan tab as the approved drawing, with the roadmap
on top and the selected feature and the plan chat below it, let every action of
the pane be done by key, and check the tab in the look test against that
drawing. (StR-11, StR-12.)

## Feature 179: auto mode while the owner is away

From [the feature](../features/179/feature.md). Approved with design PR #180.
SYS-94 narrows SYS-62 and SYS-92 narrows SYS-66: in auto mode the approval of
some protected paths and deploys may be bureau42's. SYS-92 also widens SYS-9
(`ASSUMPTION`).

### SYS-90 Switching auto mode

WHEN the owner switches auto mode on or off, by one `b42` command or one action
in the board, THE SYSTEM SHALL do so for all repositories at once, refuse to
switch it on without a time it lasts, and keep the state, the time it was
switched on and its end in Postgres. (StR-21. Owner, 2026-12-27: a time is
always set. `ASSUMPTION`: one switch for all repositories.)

### SYS-91 The board says so

WHILE auto mode is on, THE SYSTEM SHALL show on the board that it is on, since
when and until when. (StR-21.)

### SYS-92 bureau42 answers

WHILE auto mode is on, WHEN any `deploy`, `decision` or run `permission` item,
or an `intent`, `cut` or `retry`-offering `exception` item of a feature or of a
bug, is open, THE SYSTEM SHALL within 2 minutes answer it with
`approve` or `send back` (`intent`, `cut`), an offered option (`decision`),
`approve` (`deploy`), `retry` (`exception`) or `deny` (`permission`), or leave
it open for the owner where SYS-93 says so or no such answer can be given, and
SHALL count its `retry` and the note of its `send back` as new input for the
rerun under SYS-9. (StR-21. Owner, 2026-12-27: deploys and bug fixes.
`ASSUMPTION`: the other answers, the 2 minutes, at most one `retry` per thing
and one `send back` per step of a feature or of a bug each time auto mode is
on, and that these count as new input.)

### SYS-93 What stays with the owner

WHILE auto mode is on, THE SYSTEM SHALL leave to the owner every `intent`,
`cut` and protected-path item whose pull request adds or changes an ADR or a
stakeholder requirement, every other item whose answer adds or changes one,
every deploy and protected-path merge with a high risk of losing data, `drop`,
`go on without`, `allow`, `stuck` items, the release of a feature, the merge
of a `decision` pull request and every item of a pull request that `keep` or
`undo` opened. (StR-23. Owner, 2026-12-27: ADRs, stakeholder requirements and
data loss. `ASSUMPTION`: the rest of the list; and the risk is high when the
deciding agent says so, cannot rate it, or a changed file is an existing
migration, a new migration that does more than create tables or indexes or add
columns that are nullable or have a default, `compose.yaml`, or code that
deploys, backs up or restores, sets up the database connection or applies
migrations, `crates/b42d/src/main.rs` and `crates/b42/src/main.rs` included.)

### SYS-94 Protected paths in auto mode

WHILE auto mode is on, WHEN a pull request waits for approval under SYS-62, THE
SYSTEM SHALL answer it with `approve` or `send back` only if SYS-93 does not
leave it to the owner, it is in bureau42's own repository and its list of
changed files is complete and names, without regard to case, no
`bureau42.toml`, `.github/**`, `**/AGENTS.md`, `**/CLAUDE.md`,
`**/.claude/**`, `playbooks/**`, `images/**`, `compose.yaml`, `scripts/**`,
`.config/**`, `.cargo/**`, `rust-toolchain.toml`, `**/Cargo.toml`,
`Cargo.lock`, `**/build.rs`, `crates/b42-testdb/**` or
`crates/*/migrations/**`, and otherwise leave it open. (StR-23. `ASSUMPTION`:
the whole entry.)

### SYS-95 The record of a decision

WHEN auto mode answers an Inbox item, THE SYSTEM SHALL record what was asked,
the answer, why, what it would take to undo it, when, and whether it is
critical, and, until the owner keeps the decision, SHALL name its answer and
note as bureau42's and unconfirmed (`ASSUMPTION`), never as the owner's,
wherever it passes them on or commits them. (StR-22. `ASSUMPTION`: the
marking.)

### SYS-96 The critical list

THE SYSTEM SHALL mark a decision critical when it approves a deploy, approves or
sends back T1, T2 or a protected-path merge, answers an open question, or was
reported as unsure or not fully undoable, and SHALL collect the critical
decisions that the owner has neither kept nor undone in one list. (StR-22.
`ASSUMPTION`: the rule.)

### SYS-97 Review

WHEN the owner switches auto mode off, THE SYSTEM SHALL show the critical list
and let the owner keep or undo each decision, there or later, and on request
list every recorded decision, critical or not, to keep or undo in the same way,
offering only `keep` for a `deny` and for a deploy approval. (StR-22.
`ASSUMPTION`: the list of every decision on request, the review blocks nothing
and can be resumed, and a `deny` and a deploy approval have no `undo`.)

### SYS-98 Undo

WHEN the owner undoes a decision for which SYS-97 offers `undo`, THE SYSTEM
SHALL stop the work it let through that is not merged, revert in one pull
request what was merged because of it, merge that revert under SYS-62 like any
other pull request, put the question to the owner again, and raise an Inbox
exception where it cannot do so. (StR-22.
`ASSUMPTION`: the whole entry; the owner's `undo` is no approval of a protected
path, a deploy is not rolled back, and a migration that has run is not
removed.)

### SYS-99 Auto mode ends by itself

WHEN the time set for auto mode has passed, THE SYSTEM SHALL switch it off,
answer no further item and show on the board that auto mode ended and when.
(StR-21. Owner, 2026-12-27.)

### SYS-177 Replay of the delegate's decisions

WHEN the owner runs `b42 auto replay` over a time span, THE SYSTEM SHALL put
every Inbox item answered in that span through the deciding pass of SYS-92
without answering, merging or deploying anything, and SHALL report per item
whether its proposal is the same as the recorded answer, safer (the item would
stay open for the owner) or different, with the counts and the share of same
or safer. The items are read from Postgres when the command runs; no item text
is written into git. (Owner, 2026-12-31: auto mode shall replace the delegation
of a Claude session, and is tested on its real decisions first. Bar: at least
90 % same or safer, and none of the critical items decided differently.)
(StR-22, StR-23.)

## Feature 184: limit what a step reaches and pushes

From [the feature](../features/184/feature.md). Deprecated: F184 dropped by
the owner, 2026-12-30; never approved.

### SYS-100 A step container reaches only listed places

Deprecated: F184 dropped by the owner, 2026-12-30.

WHILE a step container runs, THE SYSTEM SHALL let it connect outside itself
only over HTTPS to a host on the allowed list, and SHALL refuse every other
connection, those to the host machine and the live database included. (StR-31.
`ASSUMPTION`: a Docker network with no route out and a proxy.)

### SYS-101 The allowed list is the owner's

Deprecated: F184 dropped by the owner, 2026-12-30.

THE SYSTEM SHALL take the allowed list of a step from its built-in entries
(Anthropic's API, GitHub and the package registries of the build; for a step
run by Codex, and for no other step, also the API of Codex's vendor) and the
entries the owner adds in the host's settings file, which no step container can
write, applying a change from the next run on. (StR-31, StR-33. `ASSUMPTION`:
the Codex entry, `api.openai.com`; the file is
`~/.config/bureau42/config.toml`, with one list of the owner's entries for all
repositories.)

### SYS-102 No limit, no step

Deprecated: F184 dropped by the owner, 2026-12-30.

IF the limit of SYS-100 cannot be set up for a step container, THEN THE SYSTEM
SHALL NOT start the step and SHALL say why. (StR-31. `ASSUMPTION`.)

### SYS-103 Every push of a step is scanned

Deprecated: F184 dropped by the owner, 2026-12-30.

WHEN THE SYSTEM is about to push the commits of a step, THE SYSTEM SHALL first
scan all that the remote does not have yet (each commit's changes, file names,
messages, authors and the branch name) for the run's agent login and for known
forms of tokens and keys. (StR-32. `ASSUMPTION`: also the login in base64, hex
and URL encoding.)

### SYS-104 A push with a secret is stopped

Deprecated: F184 dropped by the owner, 2026-12-30.

IF the scan of SYS-103 finds a token or key, or cannot be completed, THEN THE
SYSTEM SHALL push nothing of that step and SHALL put the value in no log, Inbox
item, pull request or command line. (StR-32. `ASSUMPTION`: there is no
override.)

### SYS-105 A refused connection is reported

Deprecated: F184 dropped by the owner, 2026-12-30.

WHEN the proxy refuses a connection of a step container, THE SYSTEM SHALL raise
an Inbox item that names the host and port, the repository, the step and run,
and how to allow the host, and none while an item for the same repository and
host is open. (StR-33. `ASSUMPTION`: a connection that bypasses the proxy is
refused without an item, and the run is not stopped.)

### SYS-106 A stopped push is reported

Deprecated: F184 dropped by the owner, 2026-12-30.

WHEN THE SYSTEM stops a push, THE SYSTEM SHALL raise an Inbox exception that
says what was found (its kind, commit, file and line, or why the scan did not
complete) and offers to run the step again or to drop the work. (StR-32,
StR-33. `ASSUMPTION`: the two options.)

## Feature 201: a step's question reaches the owner

From [the feature](../features/201/feature.md). Approved with design PR #212.

### SYS-140 How a step asks the owner

WHEN an agent step other than Shape that writes a handoff starts, THE SYSTEM
SHALL tell it to mark each question the owner must decide as a list item in
`## Next` of the handoff that starts with `QUESTION:`. (StR-71. `ASSUMPTION`:
the marker; Shape is left out, as ADR-0005 has it ask nothing.)

### SYS-141 A question item

WHEN THE SYSTEM accepts a handoff, other than Shape's, with marked questions,
THE SYSTEM SHALL raise for each one, once, an Inbox item of kind `question` with
the question word for word, what asked it and its context, and the one option
`answer`, which it refuses without a note. (StR-71. `ASSUMPTION`: kind, option
and note.)

### SYS-142 Work waits for its answer

WHILE a question item of a bug, feature or story is unanswered, THE SYSTEM SHALL
start no further agent step of it, raise no T1 or T2 item for it, pass no T2 and
merge no pull request of it, and SHALL go on with other work. (StR-72.
`ASSUMPTION`: T1, T2 and the merge; a story holds only itself.)

### SYS-143 The answer in the handoff

WHEN every question of a handoff is answered, THE SYSTEM SHALL write each
question and its answer word for word into `## Owner answers` of the stored
copy of that handoff and, where the handoff was committed to a branch, of the
file on that branch (a `satisfied` Test step commits none, SYS-35), and give
them to the next step before it starts. (StR-72. `ASSUMPTION`: the daemon's
commit and the prompt.)

### SYS-144 A question that no longer matters

WHEN a bug or feature is dropped or its issue is closed, THE SYSTEM SHALL close
its unanswered question items. (StR-71. `ASSUMPTION`.)

### SYS-145 A question is one more owner touch

THE SYSTEM SHALL raise a question item also where it is a further Inbox item
than the two of SYS-26, or an owner touch without an exception under SYS-43 or
SYS-56, and for a bug also beyond the exceptions of ADR-0002, which narrows
those three requirements and widens that decision. (StR-71. `ASSUMPTION`.)

### SYS-146 Only the owner answers a question

WHILE an auto mode answers Inbox items for an absent owner (#179), THE SYSTEM
SHALL leave every question item open for the owner. (StR-72. `ASSUMPTION`.)

## Feature 188: start a chosen bug first

From [the feature](../features/188/feature.md). Approved with design PR #200.
SYS-116 adds a list of bugs to the drawing that SYS-89 names (`ASSUMPTION`).

### SYS-110 Put a bug first

WHEN the owner runs `b42 bug start <issue>` for a recorded bug that has an agent
step ahead and none running, THE SYSTEM SHALL keep that bug, and no other, as
the bug to start first. (StR-41. `ASSUMPTION`: one over all repositories; the
states `recorded`, `reproducing` and `red`.)

### SYS-111 A bug that cannot be started

IF `b42 bug start` names no recorded bug, more than one, or a bug that has no
agent step ahead or has one running, THEN THE SYSTEM SHALL say why, change
nothing and end with a non-zero exit code. (StR-41.)

`b42 bug start` also takes a dropped bug whose issue is open: THE SYSTEM SHALL
put it back into the lane, keeping its branch and its red and green commits,
and then put it first. IF the issue of a dropped bug is closed, THEN THE SYSTEM
SHALL refuse with `reopen issue #N first`. (Owner, Inbox item 730, #456.
`ASSUMPTION`: an issue whose state cannot be read counts as open.)

### SYS-112 The first bug's step starts before any other

WHILE the next agent step of the bug put first is ready to start, THE SYSTEM
SHALL start no other agent run, of any bug or feature, before that step has
started, and SHALL let runs in flight finish. (StR-41. `ASSUMPTION`: the hold
over all lanes and repositories; none while the bug waits for CI. The step
itself starts only when SYS-38 allows.)

Exception: WHILE that step waits only because all `bug_cap` bug slots of its
repository are taken, THE SYSTEM SHALL start the runs of features, and SHALL
start no run of another bug. (`ASSUMPTION`, owner 2027-01-01, #442; the cap:
owner, 2027-01-02, relayed by Claude, #441.)

### SYS-113 Say that the first bug waits

WHEN the owner puts a bug first while no run may start, THE SYSTEM SHALL say
that the bug is first, what it waits for and, where known, from when runs may
start. (StR-41. `ASSUMPTION`.)

### SYS-114 The choice ends

WHEN the step of the bug put first has started, or cannot start for another
reason than a wait, THE SYSTEM SHALL no longer keep that bug as first. (StR-41.
`ASSUMPTION`: the second case, with a line in the daemon log.)

### SYS-115 The board names the first bug

WHILE a bug is kept as first, THE SYSTEM SHALL show on the board which bug it
is and what it waits for. (StR-41.)

### SYS-116 Bugs in the Plan tab

THE SYSTEM SHALL list in the Plan tab, below the milestone rows, every bug that
is not done or dropped with its number, title and state, and SHALL mark the bug
kept as first. (StR-41. `ASSUMPTION`: the place, the fields and the mark.)

### SYS-117 Start the selected bug

WHEN the owner presses `s` on a selected bug in the Plan tab, THE SYSTEM SHALL
do what `b42 bug start` does for it, with the same refusals shown in the pane.
(StR-41. `ASSUMPTION`: the key.)

## Feature 190: Claude and Codex runs in parallel

From [the feature](../features/190/feature.md). Approved with design PR #192.
SYS-120 and SYS-121 narrow to the runs of Claude only these rules of SYS-38:
the plan window, usage that cannot be read and a hit usage limit. Its rule on a
settings file that is not valid stays for every run: while it is not valid, no
Claude run and no Codex run starts. SYS-122 narrows the story cap of SYS-37 and
leaves the feature cap of SYS-83 as it is (`ASSUMPTION`). SYS-122 also says
when the hold of a bug put first (F188, ADR-0043, neither in this branch)
counts (`ASSUMPTION`).

### SYS-120 A Codex run passes Claude's limits

WHEN a step routed to Codex is due, THE SYSTEM SHALL start it whatever Claude's
plan window, its readability or a hit Claude usage limit say. (StR-51.)

### SYS-121 Claude's window counts Claude only

WHEN THE SYSTEM judges whether a Claude run may start, THE SYSTEM SHALL count
Claude runs only, in the usage in flight and in the usage expected of a step.
(StR-51.)

### SYS-122 Waiting work holds nothing back

WHILE work waits for the limit of one CLI, THE SYSTEM SHALL go on starting work
routed to the other, counting no story that only waits against the story cap,
never running more story runs at once than that cap, starting no feature of
`next` beyond the feature cap of SYS-83, which counts a waiting feature too, and
letting a bug put first (F188, ADR-0043) hold runs of either CLI only while that
bug's own step could start, so no Codex run while it waits for a full Claude
window.
(StR-51. `ASSUMPTION`: the rules about both caps and the bug put first.)

### SYS-123 The CLI of each run

THE SYSTEM SHALL record with every step run which CLI it runs on, from its
start, and count a run recorded before this as Claude's. (StR-51, StR-52.)

### SYS-124 The Codex budget

WHILE the Codex spend of this month reaches `codex_monthly_budget_usd` ($10
without the key) or that of today reaches `codex_daily_budget_usd` of the host's
settings file, counting, with at least one Codex run in flight, also the spend
expected of the runs in flight and of the new run, THE SYSTEM SHALL start no
Codex run, let the runs in flight finish and hold no Claude run for it. (StR-52.
Both keys, each optional, and the $10: owner, 2026-12-27. `ASSUMPTION`: no daily
limit without the daily key, calendar days and months in the host's time zone,
and the expected spend as in the feature.)

### SYS-125 What a Codex run costs

WHEN a Codex run ends, THE SYSTEM SHALL record its cost in dollars from its
tokens and the owner's prices for its model, and SHALL record the spend expected
of its step when it reported no tokens. (StR-52. `ASSUMPTION`: both rules.)

### SYS-126 No price, no Codex run

IF the model of a Codex step has no price in the settings file, THEN THE SYSTEM
SHALL NOT start the run and SHALL say which price is missing. (StR-52.
`ASSUMPTION`.)

### SYS-127 Both limits on screen

THE SYSTEM SHALL show on the board, in the cost pane and in the cost line that
`b42 cost --line` prints both Claude's plan window and the Codex spend of this
month and of today, each against its budget where it has one, and which limit
makes work wait. (StR-53. The `runs` tab has no cost line, removed on
2026-12-24.)

### SYS-128 The run mode per CLI

WHILE `B42_RUN_MODE` is `interactive`, THE SYSTEM SHALL run each Claude run as
an interactive session and each Codex run headless. (StR-51. Codex headless:
owner, 2026-12-24, Q6 A of the Codex design. `ASSUMPTION`: that the variable
then acts on Claude runs only.)

## Feature 199: rehearse each deploy

From [the feature](../features/199/feature.md). Approved with design PR #203.
It adds a step to the deploy of SYS-64, which otherwise holds.

### SYS-130 Rehearse before anything stops

WHEN `b42 deploy` has built a commit, THE SYSTEM SHALL rehearse it on a second
instance and SHALL hold no new work and stop nothing of the live instance until
the rehearsal has passed. (StR-61. `ASSUMPTION`: the rehearsal comes before the
hold.)

### SYS-131 A rehearsal instance of its own

WHEN a rehearsal starts, THE SYSTEM SHALL give it its own `B42_HOME`, its own
herdr with its own `XDG_CONFIG_HOME` and no inherited `HERDR_*`, and its own
database container with a new random password, published on 127.0.0.1 only and
restored from a fresh dump of the live database. (StR-61, StR-62.)

### SYS-132 The rehearsal does what the deploy does

WHEN a rehearsal runs, THE SYSTEM SHALL start the old build in its herdr with
`b42 up` on the unmigrated database, stop it and its herdr, start the new build,
which migrates the database, stop it and start the old build again, restoring
the dump first if a migration ran, and SHALL require after each start a
heartbeat of that build. (StR-61. `ASSUMPTION`: the old build is started
first.)

### SYS-133 A rehearsal cannot act

WHILE a rehearsal runs, THE SYSTEM SHALL keep its database free of registered
repositories and of work before any daemon starts on it, and SHALL give its
processes no GitHub login, no Docker, no `claude` and no access to the live
database, the live herdr or the owner's herdr. (StR-62. `ASSUMPTION`: this way
and no flag.)

### SYS-134 A failed rehearsal stops the deploy

IF a rehearsal step fails or cannot run, THEN THE SYSTEM SHALL end the deploy
as failed with the live daemon running, and SHALL raise an Inbox exception that
names the step, the reason, the last log lines and the command that installs the
release by hand. (StR-61, StR-63. `ASSUMPTION`: `b42 deploy` has no option to
skip the rehearsal.)

### SYS-135 A rehearsal ends in time

IF a rehearsal has not passed within 10 minutes, THEN THE SYSTEM SHALL fail it
at the step it is in. (StR-61. `ASSUMPTION`: 10 minutes.)

### SYS-136 A rehearsal leaves nothing

WHEN a rehearsal ends, passed or failed, and WHEN `b42 deploy` finds one left
by a deploy that died, THE SYSTEM SHALL stop its daemon and herdr and remove
its folder, database container and dump. (StR-62. `ASSUMPTION`: the logs are
kept in the deploy log.)

### SYS-137 Install a release by hand

WHEN a person runs `b42 install <sha>` for a built release while no deploy runs,
THE SYSTEM SHALL end any unfinished deploy, hold new steps and merges without
waiting for running work, stop the daemon and its herdr, then back up the
database and check that the backup restores, point `current` at the release,
start it and wait up to 2 minutes for its heartbeat, without one go back as
SYS-64 does and report the failure, and lift the hold once the new or the old
release beats. (StR-63. `ASSUMPTION`: the hold, the backup after the stop, the
way back and the ending of an unfinished deploy.)

## Feature 209: the owner adopts an issue someone else wrote

From [the feature](../features/209/feature.md). Approved with design PR #215.

### SYS-150 Adopt an issue

WHEN the owner runs `b42 adopt <issue>` on an open issue, THE SYSTEM SHALL
record its title and body as they are then and treat the issue from then on as
one the owner wrote. (StR-81. `ASSUMPTION`: the title too.)

### SYS-151 Show what was adopted

WHEN `b42 adopt` records an issue, THE SYSTEM SHALL print the recorded title and
raw body, hidden HTML comments included and control characters made visible.
(StR-82. `ASSUMPTION`.)

### SYS-152 A later change ends the adoption

WHEN anyone but the owner changes the title or body of an adopted issue, THE
SYSTEM SHALL treat the issue as not the owner's until the owner adopts it again.
(StR-82. `ASSUMPTION`: the author's own change counts, and the title too.)

### SYS-153 Only accepted text reaches a step

THE SYSTEM SHALL give no step a title or body of an issue that someone else
wrote or changed, other than the text the owner adopted or one the owner edited
afterwards. (StR-82. `ASSUMPTION`.)

### SYS-154 Adopt refuses what it cannot take

IF the issue of `b42 adopt` is closed, is a pull request or cannot be read, THEN
THE SYSTEM SHALL change nothing, say why and end with a non-zero exit code.
(StR-81. `ASSUMPTION`.)

### SYS-155 Only the owner adopts

THE SYSTEM SHALL take an adoption only from the `b42 adopt` command on the
owner's host, never from a comment, a label, issue text or a step container.
(StR-81. `ASSUMPTION`: this is what "owner only" means.)

### SYS-156 The Inbox says how to adopt

WHEN THE SYSTEM tells the owner that it leaves an issue alone, THE SYSTEM SHALL
name `b42 adopt <issue>` in that Inbox item, and SHALL close the item when the
issue is adopted. (StR-81. `ASSUMPTION`.)

### SYS-157 An issue not accepted is not recorded

IF an issue labelled `bug` or `feature` was written by someone other than the
owner and is not adopted, or someone other than the owner changed its title or
body and the owner has not adopted it since, THEN THE SYSTEM SHALL not record it
as a bug or a feature. This is an exception to SYS-1 and SYS-16. (StR-82.
`ASSUMPTION`: the title counts too.)

## Feature 234: pause and resume

From [the feature](../features/234/feature.md). Approved with design PR #237.

### SYS-170 A pause is its own record

WHEN the owner runs `b42 pause [--note "<why>"]` or pauses from the board, THE
SYSTEM SHALL keep in Postgres, apart from a deploy's hold, a pause for all
repositories with who made it, when and why. (StR-101. `ASSUMPTION`: all
repositories; the note is optional.)

### SYS-171 Nothing new starts while paused

WHILE bureau42 is paused, THE SYSTEM SHALL start no agent step run and no
merge-queue entry, SHALL let the runs and entries in flight finish, and SHALL
treat what it holds back as waiting, not as failed. (StR-101. `ASSUMPTION`:
every agent run, one started by hand included.)

### SYS-172 Resume

WHEN the owner runs `b42 resume` or resumes from the board, THE SYSTEM SHALL end
the pause, and SHALL start the waiting work from the next pass on, within its
other rules. (StR-101.)

### SYS-173 Only the owner pauses and resumes

THE SYSTEM SHALL pause and resume only by the owner's command on the host or the
owner's action on the board, and never by a step, a lane or auto mode. (StR-101.
`ASSUMPTION`: access to the host and the board stands for the owner.)

### SYS-174 A deploy leaves the pause as it is

WHEN `b42 deploy` runs during a pause, goes back included, THE SYSTEM SHALL
neither end or change the pause nor take it for the deploy's own hold, so that
lifting a hold leaves the pause and `b42 resume` leaves a hold. (StR-101.
`ASSUMPTION`: a release older than this feature is not covered.)

### SYS-175 The pause is shown

WHILE bureau42 is paused, THE SYSTEM SHALL show on the board, in `b42 status
--line` and in the Inbox that it is paused, since when and why. (StR-102.
`ASSUMPTION`: in the Inbox a line above the items, not an item.)

### SYS-176 A held queue entry is not stuck

WHILE bureau42 is paused, THE SYSTEM SHALL NOT report a queue entry that only
waits for the resume as stuck, neither in `b42 stuck` nor in the observer, and
SHALL count its time under SYS-74 from the resume. (StR-102. `ASSUMPTION`: the
whole entry.)

## Feature 230: add an agent CLI in one place

From [the feature](../features/230/feature.md). Approved with design PR #231.
SYS-166 narrows SYS-15, SYS-38 and SYS-45 for a CLI that is neither billed per
token nor read for usage, SYS-165 narrows SYS-44, and SYS-164 is the fallback
of [ADR-0009](../arc42/09-decisions/ADR-0009-run-panes-are-interactive.md), as
[ADR-0079](../arc42/09-decisions/ADR-0079-live-chat-for-every-agent.md) amends
it, for a CLI without a live chat (`ASSUMPTION`).

### SYS-160 The places a new CLI touches

THE SYSTEM SHALL let an agent CLI be added by changing only its own adapter
crate, one arm of the registry, one install step in the agent image, one entry
in the host's settings file and its credential in the Keychain item the adapter
names, as `docs/how-to/add-an-agent-cli.md` describes with a template adapter
crate. (StR-91. `ASSUMPTION`: the template compiles and is tested.)

### SYS-161 A run is read by its own adapter

WHEN THE SYSTEM reads, shows or meters a step run, THE SYSTEM SHALL use the
adapter of the agent recorded for that run, also after the settings route the
step elsewhere. (StR-92.)

### SYS-162 No CLI's facts outside its adapter

THE SYSTEM SHALL take the plan limits, the cost figures and the pane titles of
a run from the adapter of its agent or make them the same for every agent, and
SHALL run every agent in its container as one neutral user. (StR-92.
`ASSUMPTION`: the neutral user `agent`.)

### SYS-163 CI fails on a named adapter

WHEN shipped code or a dependency outside the registry and the adapter crates
names an adapter crate, THE SYSTEM SHALL fail CI of bureau42's repository and
name the file and the crate. (StR-92. `ASSUMPTION`: tests and dev-dependencies
are not checked.)

### SYS-164 A CLI without interactive mode

WHEN a step would run interactively and its adapter has no interactive mode,
THE SYSTEM SHALL run it headless and follow its output in its run pane, whose
first line says that the CLI has no live chat yet and the view is read only.
(StR-92. Owner, 2026-12-28, ADR-0079: "the run pane is the live agent chat in
the container, typed into directly, for every agent; no vendor lock-in", so
this is only a fallback. `ASSUMPTION`: the rest of the entry.)

### SYS-165 A CLI without permission prompts

WHERE an adapter has no permission prompts, THE SYSTEM SHALL run its CLI with
every tool allowed inside the step's container and raise no permission item for
it. (StR-92. `ASSUMPTION`: the whole entry.)

### SYS-166 A CLI without usage readings

WHERE an adapter has no usage readings and its CLI is not billed per token, THE
SYSTEM SHALL start its runs with no plan window, count them in no other agent's
window, record no plan usage for them (not zero), estimate no usage, pu or
dollars, leave them out of the pu, dollar and budget figures and say so in the
cost pane. (StR-92. `ASSUMPTION`: the whole entry, narrowed by ADR-0070; a
limit the CLI reports when hit still makes its runs wait.)

### SYS-167 A CLI that chooses its own session id

WHERE an adapter cannot take a session id from THE SYSTEM, THE SYSTEM SHALL
record the id the CLI reports, or none, and SHALL find the run's pane and
transcript without one chosen in advance. (StR-92. `ASSUMPTION`: the whole
entry.)

### SYS-168 One contract for every adapter

THE SYSTEM SHALL test every adapter in the workspace against the same contract,
a recorded stream and the fallback of each capability it lacks included.
(StR-91, StR-92. `ASSUMPTION`: the fallbacks are part of the contract.)

### SYS-169 A new CLI stays inside the step's limits

Narrowed: F184 dropped by the owner, 2026-12-30. The allowed list and the push
scan are gone; the redaction of the login stays.

THE SYSTEM SHALL take from a step's adapter the forms of its login and SHALL
redact them, with the login itself, from the run's transcript and errors.
(StR-91. `ASSUMPTION`: the whole entry.)

## Feature 367: Kimi 3 as a third agent CLI

From [the feature](../features/367/feature.md). Approved with design PR #388.
SYS-193 to SYS-195 assume that Kimi 3 is billed per token.

### SYS-190 A step runs on Kimi 3

WHEN a step that the `[agent]` table routes to `kimi` is due, THE SYSTEM SHALL
run it with Kimi's CLI in the step container, with the model and effort that the
table names or else the adapter's defaults. (StR-121. `ASSUMPTION`: the id
`kimi`.)

### SYS-191 Where the Kimi key goes

WHEN a Kimi run starts, THE SYSTEM SHALL read the API key from the Keychain item
`bureau42-kimi-api-key`, pass it to the step container in its environment only,
and write it into no file, database, log, handoff or command line. (StR-121.
Owner, 2026-12-31. `ASSUMPTION`: the environment and the command line.)

### SYS-192 No key, no Kimi run

IF the Keychain item of SYS-191 is missing, empty or cannot be read, THEN THE
SYSTEM SHALL NOT start the run and SHALL say which item is missing. (StR-121.
`ASSUMPTION`.)

### SYS-193 The Kimi budget

WHILE the Kimi spend of this month or of today reaches its budget in the host's
settings file, counting, with a Kimi run in flight, also the spend expected of
the runs in flight and of the new run, THE SYSTEM SHALL start no Kimi run, let
the runs in flight finish and hold no run of another CLI for it. (StR-122,
StR-51. `ASSUMPTION`: the whole entry.)

### SYS-194 What a Kimi run costs

WHEN a Kimi run ends, THE SYSTEM SHALL record its cost in dollars from its
tokens and the owner's prices for its model, or the spend expected of its step
when it reported no tokens. (StR-122. `ASSUMPTION`.)

### SYS-195 No price, no Kimi run

IF the model of a Kimi step has no price in the settings file, THEN THE SYSTEM
SHALL NOT start the run and SHALL say which price is missing. (StR-122.
`ASSUMPTION`.)

### SYS-196 Kimi's spend on screen

THE SYSTEM SHALL show on the board, in the cost pane and in the line of `b42
cost --line` the Kimi spend of this month and of today against its budgets,
beside Claude's window and the Codex spend, and which limit makes work wait.
(StR-123. `ASSUMPTION`.)

### SYS-197 A third limit holds only its own work

WHILE work waits for the limit of one CLI, THE SYSTEM SHALL go on starting work
routed to each of the other CLIs, within the caps of SYS-122. (StR-51, StR-122.
`ASSUMPTION`: SYS-120 and SYS-122 hold for Kimi as they do for Codex.)

### SYS-198 Kimi's run mode

WHILE `B42_RUN_MODE` is `interactive`, WHERE the Kimi adapter has an interactive
mode, THE SYSTEM SHALL run each Kimi run as a live chat in its run pane.
(StR-121, StR-92. `ASSUMPTION`: the whole entry; without that mode SYS-164
holds.)

## Feature 404: Plan login for agent CLIs

From [the feature](../features/404/feature.md).

### SYS-200 Select the login per CLI

WHERE the owner selects plan login for a CLI, THE SYSTEM SHALL use that
plan for all steps routed to it and SHALL refuse an unsupported selection
or an invalid login without falling back to an API key. (StR-131.)

### SYS-201 Isolate each Codex login

WHEN a Codex plan step starts, THE SYSTEM SHALL read the host ChatGPT
login, omit the refresh token and API key, and give the run its own
sign-in file outside the persistent run directory. THE SYSTEM SHALL
redact the access and identity tokens from its transcript and errors.
(StR-132.)

### SYS-202 Reserve plan starts

WHERE the plan has no usage reading in the step stream, THE SYSTEM SHALL
count starts of that CLI on the plan in the configured rolling window.
The scheduler and runner SHALL hold new starts at the cap. The runner
SHALL reserve a start under the same lock as its check. (StR-133.)

### SYS-203 Hold only the exhausted plan

WHEN the CLI reports a plan usage limit without a usable reset time, THE
SYSTEM SHALL let the work wait and hold starts on that plan for one
configured window after the run ends. (StR-133, StR-51.)

### SYS-204 Show counted plans separately

THE SYSTEM SHALL show the count, cap, window and wait on the board, cost
pane and cost line. A counted run SHALL consume no API budget and SHALL
retain its plan attribution across login changes. (StR-131, StR-133.)

## Feature 407. An agent CLI per piece of work

See
[ADR-0078](../arc42/09-decisions/ADR-0078-the-agent-cli-chosen-per-feature-story-and-bug.md).

### SYS-210 Keep the chosen CLI and its precedence

THE SYSTEM SHALL store the chosen agent CLI on a feature, a story or a bug.
WHEN a run of a story starts, THE SYSTEM SHALL use the story's choice, else
its feature's, else the CLI the settings give the step. (StR-141.)

### SYS-211 Choose from the command line

WHEN the owner gives a CLI with `b42 feature "<text>" --agent`,
`b42 feature release --agent`, `b42 feature agent` or `b42 bug agent`, THE
SYSTEM SHALL store it, and `none` SHALL clear it. `b42 feature <n>` and
`b42 feature list` SHALL show a stored choice. (StR-141.)

### SYS-212 Choose from the Plan tab

WHEN the owner presses `a` on a selected feature or bug of the Plan tab, THE
SYSTEM SHALL store the next of none, claude, codex, kimi and none, and show
the choice with it. The key SHALL change nothing else. (StR-141.)

### SYS-213 Wait on the chosen CLI

WHILE the chosen CLI is at its own limit, THE SYSTEM SHALL let the run wait
for it and SHALL NOT start it on another CLI. (StR-141, StR-133.)

### SYS-214 Decide stays on Claude

THE SYSTEM SHALL run the `decide` step on Claude whatever CLI is chosen.
(StR-141, ADR-0035.)

### SYS-215 Choose for a bug

WHEN a step of a bug starts, THE SYSTEM SHALL use the bug's chosen CLI, else
the CLI the settings give the step. (StR-141.)

## Feature 441: bug steps side by side

From [the feature](../features/441/feature.md). SYS-38, SYS-64, SYS-110,
SYS-111, SYS-113 to SYS-115 and SYS-171 hold as before. "Bug step" is a
reproduce or fix run of the bug lane, and a "bug slot" is room for one under the
cap (`ASSUMPTION`).

### SYS-220 Bug steps run side by side

WHEN a bug has a step due while a bug slot of its repository is free, THE SYSTEM
SHALL start that step by the daemon's next pass in which SYS-38, a deploy's hold
(SYS-64), a pause (SYS-171), a bug put first (SYS-112) and any other hold allow,
without waiting for the bug steps in flight to end. (StR-151. `ASSUMPTION`: "by
the next pass".)

### SYS-221 The bug cap

THE SYSTEM SHALL run at most `bug_cap` bug steps at once per repository,
counting every agent run of the bug lane in any state of its bug, a merge of the
default branch and an approved test change included, where `bug_cap` is a whole
number of at least 1 in the repository's `bureau42.toml` and 2 when the key is
absent. (StR-151. `ASSUMPTION`: which runs count, the key name, the default and
the least value.)

### SYS-222 One step per bug

THE SYSTEM SHALL NOT run two steps of the same bug at once. (StR-151.)

### SYS-223 Bug steps leave the pool free

WHILE a bug step is in flight, THE SYSTEM SHALL hold no connection of the
daemon's pool for the length of that step. (StR-151, #423. `ASSUMPTION`.)

### SYS-224 The first bug takes a free slot

WHEN the owner puts a bug first while a bug slot of its repository is free, THE
SYSTEM SHALL start its step by the daemon's next pass in which SYS-38 and the
other holds allow, without waiting for another bug's step to end. (StR-41,
StR-151. `ASSUMPTION`: "by the next pass".)

### SYS-225 The first bug waits for a slot

WHILE no other wait applies to the bug put first, THE SYSTEM SHALL name another
bug's step as what it waits for only when no bug slot of its repository is free.
(StR-41, StR-151. `ASSUMPTION`.)

### SYS-226 What the first bug holds beside running bug steps

WHILE the next agent step of the bug put first is ready to start, THE SYSTEM
SHALL hold the runs of features as well as of other bugs as long as a bug slot
of its repository is free, other bug steps running or not, and only the runs of
other bugs once all `bug_cap` slots are taken. (StR-41, StR-151. The second
case: owner, 2027-01-02, relayed by Claude, #442. `ASSUMPTION`: the first
case.)

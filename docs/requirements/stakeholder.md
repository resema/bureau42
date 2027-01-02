# Stakeholder requirements

IDs are stable: never renumbered, deprecated instead. Values marked
`ASSUMPTION` are not confirmed by the owner.

## Features

### StR-1 Know when the factory is stuck

The owner learns that bureau42 is stuck, on what and since when, without
looking for it in the panes. (Issue #141.)

### StR-2 Be told on the daemon pane and in the Inbox

An observer watches bureau42 by itself: the daemon pane shows what it finds and
that it is alive, and the Inbox tells the owner what is stuck and what they can
do. (Owner, 2026-12-26, issue #141.)

### StR-11 See the roadmap

The owner sees per milestone what is done and when, what bureau42 works on or
waits for them with, what comes next and what is parked, with no estimate and no
date for anything ahead. (Issue #149.)

### StR-12 Decide what is built next

The owner decides which features bureau42 starts, in which order and in which
milestone, by themselves or with the plan chat, and no new feature starts before
they release it. (Issue #149.)

### StR-13 See what a feature fulfils

The owner reads which requirements a feature fulfils, their full text, whether
they are fulfilled and which stories build them. (Issue #149.)

### StR-21 Work goes on while the owner is away

The owner switches an auto mode on when they leave, for a time they always set,
in which bureau42 takes the decisions itself instead of waiting; it ends by
itself when the time runs out, and the owner sees that it is on and since when.
(Issue #179; owner, 2026-12-27.)

### StR-22 Review what was decided in the owner's absence

The owner sees afterwards what bureau42 decided for them, why, and which of it
is critical, and keeps or undoes each decision. (Issue #179.)

### StR-23 Some decisions stay with the owner

While the owner is away, bureau42 waits for them on a decision that changes an
ADR or a stakeholder requirement, or has a high risk of losing data. (Owner,
2026-12-27, issue #179.) Also on one that throws work away or starts new
work. (Owner, 2027-01-01.)

### StR-31 A step cannot send data where it likes

Deprecated: F184 dropped by the owner, 2026-12-30.

A prompt that an agent reads cannot make a step send the owner's Claude login
or other data to a place the step does not need. (Owner, issue #184.)

### StR-32 No push carries a token

Deprecated: F184 dropped by the owner, 2026-12-30.

Nothing bureau42 pushes for a step holds a token or a key, above all not the
owner's Claude login. (Owner, issue #184.)

### StR-33 Widen the limit on purpose

Deprecated: F184 dropped by the owner, 2026-12-30.

The owner learns in the Inbox what was refused or stopped, and widens the list
of allowed places themselves. (Owner, issue #184.)

### StR-71 Be asked what a step needs from me

The owner gets every question a step has for them in the Inbox, word for word,
without reading handoffs to find it. (Issue #201.)

### StR-72 My answer reaches the work

The work that asked does not go on until the owner has answered, and what runs
next reads the answer, with no edit of the database by hand. (Issue #201.)

### StR-41 Say which bug is next

The owner says which bug bureau42 works on next, from the command line or the
Plan tab, and sees that choice until work on it has started. (Issue #188.)

### StR-51 Use Claude and Codex in parallel

The owner has bureau42 work with Claude and Codex at the same time, and
one provider's limit does not hold the other's work. (Owner, 2026-12-27,
issue #190.)

### StR-52 A limit of its own for Codex

The owner bounds what Codex runs may use, apart from Claude's plan window, in
money per month and per day. (Owner, 2026-12-27, issue #190.)

### StR-53 See both limits

The owner sees on the board and in the cost pane how full Claude's window is and
what Codex has spent against its limit. (Issue #190.)

### StR-61 A deploy that cannot come up is found before bureau42 stops

The owner has each deploy tried on a second bureau42 first, herdr restart and
rollback included. When the try fails, the live one keeps running and the Inbox
says which step failed. (Owner, 2026-12-27, issue #199.)

### StR-62 A rehearsal touches nothing

Trying a deploy changes nothing that the owner or the live bureau42 has: no
GitHub write, no agent run, not the owner's herdr, and nothing of it is left
afterwards. (Owner, 2026-12-27, issue #199.)

### StR-63 The owner can install a release by hand

When a rehearsal blocks a deploy, the owner has a tested way to install the
release all the same, and the Inbox says how. (Owner, 2026-12-27, issue #199.)

### StR-81 Take on someone else's issue

The owner lets bureau42 work on an issue someone else wrote, one issue at a
time, and nobody else can. (Issue #209.)

### StR-82 Work only on text the owner accepted

bureau42 does not act on text in an issue that someone else wrote or changed
unless the owner adopted that text. (Issue #209; `ASSUMPTION`: the wording.)

### StR-101 Stop new work at once

The owner stops bureau42 from starting new work at once, without a deploy and
without editing the database, lets what runs finish, and starts it again when
they choose. (Owner, 2026-12-28, issue #234.)

### StR-102 See that bureau42 is paused

The owner sees that bureau42 is paused, since when and why, on the board, in the
status line and in the Inbox. (Issue #234.)

### StR-91 Add another agent CLI easily

The owner extends bureau42 with a third or fourth agent CLI, like Claude Code
or Codex CLI, in an easy way: by a guide, in a few known places. (Owner,
2026-12-28, issue #230.)

### StR-92 No vendor lock-in

bureau42 does not tie the owner to one vendor of an agent CLI: what runs, shows
and limits a step works with each of them, also with one that can do less.
(Owner, 2026-12-28, issue #230. `ASSUMPTION`: the second half.)

### StR-121 Run steps on Kimi 3

The owner has bureau42 run the steps they choose on Kimi 3, as a third agent CLI
beside Claude and Codex. (Owner, 2026-12-31, issue #367.)

### StR-122 A limit of its own for Kimi 3

The owner bounds what Kimi 3 runs may use, apart from Claude's plan window and
the Codex budget. (Issue #367. `ASSUMPTION`: in money per month and per day.)

### StR-123 See what Kimi 3 used

The owner sees what Kimi 3 runs have used against their limit, beside Claude's
and Codex's. (Issue #367. `ASSUMPTION`: the whole entry.)

### StR-131 Use a subscription for coding steps

The owner chooses plan or API billing for each supported CLI. The owner
can run Codex on a ChatGPT plan without an API key. (Issue #404.)

### StR-132 Keep parallel logins independent

The owner can run Codex steps at the same time without one run changing
the sign-in of another or of the host. (Issue #404.)

### StR-133 See and bound plan use

The owner can see when a plan holds work and can limit starts when the
CLI gives no usage reading. Other agents can still run. (Issue #404,
StR-51, StR-52.)

## Feature 407. An agent CLI per piece of work

### StR-141 Choose the CLI for each run

"add the possibility that every story/feature/idea can be run in one of the
cli's. I should be configurable per run. Such that this agent can trigger
claude all the time, while another agent can use codex or kimi". (Owner,
2027-01-01, issue #407.)

## Feature 441. Bug steps side by side

### StR-151 Work on more than one bug at a time

The owner has bureau42 work on several bugs of one repository at once, up to a
cap of 2, so that one long bug step does not keep the next bug waiting. (Owner,
2027-01-01, relayed by Claude: "Feature, cap of 2", issue #441.
`ASSUMPTION`: the reason.)

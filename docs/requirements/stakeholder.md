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

### StR-51 Use Claude and Codex in parallel

The owner has bureau42 work with Claude and Codex at the same time, and one
provider's limit does not hold the other's work. (Owner, 2026-12-27, issue
#190.)

### StR-52 A limit of its own for Codex

The owner bounds what Codex runs may use, apart from Claude's plan window, in
money per month and per day. (Owner, 2026-12-27, issue #190.)

### StR-53 See both limits

The owner sees on the board and in the cost pane how full Claude's window is and
what Codex has spent against its limit. (Issue #190.)

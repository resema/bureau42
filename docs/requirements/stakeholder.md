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

### StR-31 A step cannot send data where it likes

A prompt that an agent reads cannot make a step send the owner's Claude login
or other data to a place the step does not need. (Owner, issue #184.)

### StR-32 No push carries a token

Nothing bureau42 pushes for a step holds a token or a key, above all not the
owner's Claude login. (Owner, issue #184.)

### StR-33 Widen the limit on purpose

The owner learns in the Inbox what was refused or stopped, and widens the list
of allowed places themselves. (Owner, issue #184.)

### StR-81 Take on someone else's issue

The owner lets bureau42 work on an issue someone else wrote, one issue at a
time, and nobody else can. (Issue #209.)

### StR-82 Work only on text the owner accepted

bureau42 does not act on text in an issue that someone else wrote or changed
unless the owner adopted that text. (Issue #209; `ASSUMPTION`: the wording.)

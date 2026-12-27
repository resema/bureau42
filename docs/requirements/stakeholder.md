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

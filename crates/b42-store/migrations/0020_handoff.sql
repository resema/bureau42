-- SYS-32: the newest handoff of a pull request's branch, for the board's PRs pane (SYS-33).
-- Live state: it lives here and is never written to a git file by the daemon. The handoff
-- files in the branch are the agents' own output; this column keeps a copy of the newest one.
alter table features
    add column handoff text not null default '',
    add column handoff_step text;
alter table bugs
    add column handoff text not null default '',
    add column handoff_step text;

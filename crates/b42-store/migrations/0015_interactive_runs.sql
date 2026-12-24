-- U8 (ADR-0009): interactive run panes.
-- `session_id` is the Claude session id of an interactive run (null for a
-- headless one); the pane manager attaches only to runs that have one.
-- `typed_into` is set when the owner typed into the run's session (SYS-9:
-- such a run counts as having new input).
alter table step_runs
    add column session_id text,
    add column typed_into boolean not null default false;

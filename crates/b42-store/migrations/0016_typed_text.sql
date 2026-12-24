-- SYS-9 A: the plain text the owner typed into an interactive run (U8), one entry per
-- line of the pane, so the next run of the same step takes it as part of its input.
-- Null while nothing was typed.
alter table step_runs
    add column typed_text text;

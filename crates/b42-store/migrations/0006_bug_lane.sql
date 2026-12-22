-- S4: what the bug lane persists between ticks (all columns written by the
-- lane only; the state machine itself lives in bugs.state).
alter table bugs
    add column branch text,
    add column red_sha text,
    add column green_sha text,
    add column red_ci_url text,
    add column green_ci_url text,
    add column pr_number int,
    add column queue_entry_id bigint,
    add column inbox_item_id bigint,
    add column merge_sha text,
    -- one automatic retry per phase (reproduce, fix); the queue has its own
    add column retries int not null default 0,
    add column queue_retries int not null default 0,
    -- failure text that is the new input of the next run of a step
    add column input text,
    -- the state an exception goes back to on `retry`: recorded or red
    add column resume_state text check (resume_state in ('recorded', 'red')),
    add column failing_tests text[] not null default '{}',
    -- paths the reproduce commit touched and the tests it added
    add column repro_files text[] not null default '{}',
    add column repro_tests text[] not null default '{}',
    add column detail text not null default '';

-- G3 B2 (SYS-35, SYS-36, SYS-39): the Test and Build steps of a slice.
--
-- `step_runs` gets the two steps and the slice a run belongs to. `slices.state` has no check
-- yet: B1 adds it (design §2: waiting, ready, testing, building, queued, shipped, exception,
-- dropped); B2 also writes `green` (PR open, CI green, waiting for B3's queueing), which that
-- check must allow. The columns below are what the slice lane keeps between ticks, as the bug
-- lane keeps them on `bugs` (0006).
alter table step_runs drop constraint step_runs_step_check;
alter table step_runs add constraint step_runs_step_check
    check (step in ('reproduce', 'fix', 'shape', 'design', 'cut', 'rebase', 'check', 'test', 'build'));
alter table step_runs add column slice_id text;

alter table slices
    add column if not exists branch text,
    add column if not exists pr_number int,
    add column red_sha text,
    add column green_sha text,
    add column red_ci_url text,
    add column green_ci_url text,
    add column inbox_item_id bigint,
    -- one automatic rerun per phase (test, build)
    add column retries int not null default 0,
    -- failure text that is the new input of the next run of a step
    add column input text,
    -- the state an exception goes back to on `retry`: ready or building
    add column resume_state text check (resume_state in ('ready', 'building')),
    -- the files the Test commit touched and the tests it added (`file::name`)
    add column test_files text[] not null default '{}',
    add column test_ids text[] not null default '{}',
    add column failing_tests text[] not null default '{}',
    add column detail text not null default '',
    -- SYS-32: the newest handoff of the slice's branch, as on `bugs` and `features`
    add column handoff text not null default '',
    add column handoff_step text;

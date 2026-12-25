-- G4 B2 (SYS-47, SYS-48, ADR-0017): the Accept step of a `built` feature.
-- 0027 is reserved for G4 B4.
alter table step_runs drop constraint step_runs_step_check;
alter table step_runs add constraint step_runs_step_check
    check (step in (
        'reproduce', 'fix', 'shape', 'design', 'cut', 'rebase', 'check', 'test', 'build',
        'resolve', 'accept'
    ));

-- One row per feature that has reached the Accept step. The feature stays `built` until its
-- acceptance tests are on the default branch and green (it never goes to `exception`, SYS-51), so
-- the lane's own state, retries and Inbox item live here, as they do on `slices`.
create table accepts (
    feature_id bigint primary key references features (id) on delete cascade,
    -- ready: run the step; testing: wait for CI on the pushed branch; green: pull request open,
    -- to be queued; queued: in the merge queue; accepted: merged and `main` green (the feature
    -- is `accepted`); exception: waits for the owner; dropped: the owner stopped Accept
    state text not null default 'ready'
        check (state in ('ready', 'testing', 'green', 'queued', 'accepted', 'exception', 'dropped')),
    branch text,
    pr_number int,
    head_sha text,
    ci_url text,
    -- the test files the step committed, under tests/acceptance/<n>/
    test_files text[] not null default '{}',
    inbox_item_id bigint,
    retries int not null default 0,
    input text,
    resume_state text check (resume_state in ('ready', 'green', 'queued')),
    detail text not null default '',
    queue_entry_id bigint,
    merge_sha text,
    handoff text,
    started_at timestamptz not null default now(),
    accepted_at timestamptz
);

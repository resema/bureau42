-- ADR-0011 (SYS-31): the Check step before T1 and T2. A Check run reviews the
-- design pull request at one head commit; its result is kept here, keyed by
-- that head, so a crash or a second tick never runs Check twice for the same
-- head and round, and no new feature state is needed.
alter table step_runs drop constraint step_runs_step_check;
alter table step_runs add constraint step_runs_step_check
    check (step in ('reproduce', 'fix', 'shape', 'design', 'cut', 'rebase', 'check'));

create table feature_checks (
    id bigint generated always as identity primary key,
    feature_id bigint not null references features (id) on delete cascade,
    -- t1: Shape's draft before the intent item; t2: Design and Cut before T2
    stage text not null check (stage in ('t1', 't2')),
    -- the head commit of the design pull request that was checked
    head_sha text not null,
    -- 0: the first check; 1: the check after the one revise round
    round int not null check (round >= 0),
    -- pass | revise | failed (Check did not produce a result, see `note`)
    verdict text not null check (verdict in ('pass', 'revise', 'failed')),
    -- every finding Check reported whose quote the daemon verified
    findings jsonb not null default '[]',
    -- the verified findings the owner is shown (empty on `pass`)
    open_findings jsonb not null default '[]',
    -- why Check failed, for the first line "Not checked: ..."
    note text not null default '',
    run_id bigint references step_runs (id) on delete set null,
    created_at timestamptz not null default now(),
    unique (feature_id, stage, head_sha, round)
);

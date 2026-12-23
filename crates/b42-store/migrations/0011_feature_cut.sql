-- G2 F5 (SYS-22 to SYS-24): the Cut step in `step_runs`, the design pull
-- request's queue entry on the feature, and the slice plan loaded from
-- `slices.toml` when that pull request merges.
alter table step_runs drop constraint step_runs_step_check;
alter table step_runs add constraint step_runs_step_check
    check (step in ('reproduce', 'fix', 'shape', 'design', 'cut'));

alter table features add column queue_entry_id bigint;

-- Slice state lives only here (ADR-0007). `state` has no check: ASSUMPTION,
-- G3 decides the slice states; `waiting` is the one value F5 writes.
create table slices (
    feature_id bigint not null references features (id) on delete cascade,
    slice_id text not null,
    -- position in slices.toml, to show the plan in its written order
    position int not null,
    title text not null,
    after text[] not null default '{}',
    paths text[] not null,
    spec text not null,
    state text not null default 'waiting',
    primary key (feature_id, slice_id)
);

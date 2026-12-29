-- F179 (ADR-0034): the switch, the record of decisions and who answered
-- (arc42 05 "Data of auto mode").

-- At most one row. The first switching on makes it, so a new database has no
-- rows.
create table auto_mode (
    id int primary key default 1 check (id = 1),
    period bigint not null,
    on_since timestamptz not null,
    ends_at timestamptz not null,
    switched_off_at timestamptz,
    list_opened_at timestamptz
);

-- A record outlives its item and its run: it copies what was asked, item_id is
-- no foreign key, and a deleted run only clears run_id.
create table auto_decisions (
    number bigint generated always as identity primary key,
    period bigint not null,
    item_id bigint not null,
    item_case text not null,
    thing text not null,
    asked text not null,
    answer text not null,
    note text,
    why text not null,
    undo text not null,
    critical boolean not null,
    -- the judged head and diff fingerprint; null where no diff was judged
    head text,
    fingerprint text,
    run_id bigint references step_runs (id) on delete set null,
    decided_at timestamptz not null default now(),
    -- null until the owner keeps or undoes it
    review text check (review in ('kept', 'undone')),
    -- removal of the unconfirmed mark is asked for
    unmark_asked boolean not null default false
);

-- An item left to the owner. No foreign key: the item can be deleted.
create table auto_left (
    item_id bigint not null,
    period bigint not null,
    why text not null,
    primary key (item_id, period)
);

-- The request to undo a decision (ADR-0034) and how it went.
create table auto_undos (
    decision bigint primary key references auto_decisions (number),
    state text not null,
    revert_pr bigint,
    failure text
);

alter table inbox_items
    add column answered_by text not null default 'owner'
    check (answered_by in ('owner', 'bureau42'));

-- A `decide` run belongs to no bug and no feature; every other run to exactly
-- one of them.
alter table step_runs drop constraint step_runs_one_owner;
alter table step_runs add constraint step_runs_one_owner check (
    case
        when step = 'decide' then bug_id is null and feature_id is null
        else (bug_id is null) <> (feature_id is null)
    end
);
alter table step_runs drop constraint step_runs_step_check;
alter table step_runs add constraint step_runs_step_check
    check (step in (
        'reproduce', 'fix', 'shape', 'design', 'cut', 'rebase', 'check', 'test', 'build',
        'resolve', 'accept', 'decide'
    ));

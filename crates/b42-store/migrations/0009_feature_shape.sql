-- G2 F3 (SYS-17 to SYS-20): what the feature lane persists between ticks, and
-- the Shape step in `step_runs`.
alter table features
    add column inbox_item_id bigint,
    -- one automatic rerun per step; the new input of the next run
    add column retries int not null default 0,
    add column input text,
    add column detail text not null default '';

-- A step run belongs to a bug or, for Shape, to a feature: exactly one of
-- `bug_id` and `feature_id` is set. SYS-9's unique key holds for each kind.
alter table step_runs alter column bug_id drop not null;
alter table step_runs
    add column feature_id bigint references features (id) on delete cascade;
alter table step_runs add constraint step_runs_one_owner
    check ((bug_id is null) <> (feature_id is null));
alter table step_runs drop constraint step_runs_bug_id_step_input_hash_key;
create unique index step_runs_bug_step_input
    on step_runs (bug_id, step, input_hash) where bug_id is not null;
create unique index step_runs_feature_step_input
    on step_runs (feature_id, step, input_hash) where feature_id is not null;
alter table step_runs drop constraint step_runs_step_check;
alter table step_runs add constraint step_runs_step_check
    check (step in ('reproduce', 'fix', 'shape'));

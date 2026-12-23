-- The Rebase step of a feature: the design pull request is brought up to
-- date with the default branch when the merge queue reports a conflict.
alter table step_runs drop constraint step_runs_step_check;
alter table step_runs add constraint step_runs_step_check
    check (step in ('reproduce', 'fix', 'shape', 'design', 'cut', 'rebase'));

-- Whether the feature was rebased after the last queue failure. At most one
-- automatic rebase per failure: a conflict right after it raises an exception.
alter table features add column rebased boolean not null default false;

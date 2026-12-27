-- #159: a run that hit Claude's usage limit (exit_reason 'usage-limit') holds new runs until
-- the reset time Claude named (null: that time could not be read).
alter table step_runs add column limit_reset_at timestamptz;

-- SYS-9: such a run is no attempt. The same input may run again after the reset.
drop index step_runs_bug_step_input;
create unique index step_runs_bug_step_input
    on step_runs (bug_id, step, input_hash)
    where bug_id is not null and exit_reason is distinct from 'usage-limit';
drop index step_runs_feature_step_input;
create unique index step_runs_feature_step_input
    on step_runs (feature_id, step, input_hash)
    where feature_id is not null and exit_reason is distinct from 'usage-limit';

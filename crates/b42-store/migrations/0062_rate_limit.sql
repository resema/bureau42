-- #403: a run that broke off on a tokens-per-minute limit (exit_reason 'rate-limit') is no
-- attempt (SYS-9). The same input may run again.
drop index step_runs_bug_step_input;
create unique index step_runs_bug_step_input
    on step_runs (bug_id, step, input_hash)
    where bug_id is not null
      and exit_reason is distinct from 'usage-limit'
      and exit_reason is distinct from 'rate-limit';
drop index step_runs_feature_step_input;
create unique index step_runs_feature_step_input
    on step_runs (feature_id, step, input_hash)
    where feature_id is not null
      and exit_reason is distinct from 'usage-limit'
      and exit_reason is distinct from 'rate-limit';

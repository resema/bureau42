-- G2 F4 (SYS-21): the Design step in `step_runs`.
alter table step_runs drop constraint step_runs_step_check;
alter table step_runs add constraint step_runs_step_check
    check (step in ('reproduce', 'fix', 'shape', 'design'));

-- #441 (ADR-0083): the bug slots. The cap is the bug lane's last reading of
-- `bug_cap`; a slot is taken by a `running` run that has `bug_slot`.
alter table repos add column bug_cap bigint not null default 2;
alter table step_runs add column bug_slot boolean not null default false;

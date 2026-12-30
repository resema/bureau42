-- #190: every step run records the CLI it ran on (the adapter's id). The rows from before are
-- Claude's. The plan window reads Claude's rows only.
alter table step_runs add column agent text not null default 'claude';
-- A run's cost in dollars; null for a Claude run.
alter table step_runs add column cost_usd double precision;
alter table step_runs add column cost_estimated boolean not null default false;

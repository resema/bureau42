-- F404. Keep the admission policy of a run even after the owner switches login.
alter table step_runs add column counted_plan boolean not null default false;
create index step_runs_counted_plan on step_runs (agent, started_at)
    where counted_plan;
alter table step_runs add constraint counted_plan_has_no_api_cost
    check (not counted_plan or (cost_usd is null and not cost_estimated));

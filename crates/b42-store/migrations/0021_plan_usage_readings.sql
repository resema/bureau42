-- The plan's real usage, as Claude Code reports it to the status line of a run's container
-- (`rate_limits`, claude.ai subscription only). The runner records a reading when it changes.
-- Live state: it lives here and is never written to a git file. A reading holds while now is
-- before its window's resets_at; after that the window has rolled and the value is unknown.
create table plan_usage_readings (
    id bigserial primary key,
    at timestamptz not null,
    five_hour_pct double precision,
    five_hour_resets_at timestamptz,
    seven_day_pct double precision,
    seven_day_resets_at timestamptz,
    run_id bigint references step_runs (id) on delete set null
);
create index plan_usage_readings_at on plan_usage_readings (at desc);

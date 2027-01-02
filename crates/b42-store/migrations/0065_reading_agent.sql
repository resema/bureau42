-- F230: a reading of the plan usage is one agent's. The rows from before, and those a binary
-- of before writes, are Claude's. Expand only (ADR-0022).
alter table plan_usage_readings add column agent text not null default 'claude';

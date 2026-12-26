-- SYS-38 (bug #145): bureau42 reads the plan usage itself when no current reading exists. A
-- read that failed is a row with its reason and no figures: the cost pane says why, and the
-- next try waits a minute. Expand only (ADR-0022).
alter table plan_usage_readings add column read_error text;

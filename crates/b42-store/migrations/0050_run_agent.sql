-- #229: the agent that ran a step run (the adapter's id). `model` already holds the model it
-- was routed to. Null for runs recorded before this column: their agent is not known.
alter table step_runs add column agent text;

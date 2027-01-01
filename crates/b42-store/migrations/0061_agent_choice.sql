-- F407 (ADR-0078): the agent CLI chosen for a feature, a story or a bug. Null: none, the
-- host's per step config holds (a story takes its feature's choice first).
-- ASSUMPTION: the checks list the three known CLIs; a new CLI adds a migration.
alter table features add column agent text
    constraint features_agent_check check (agent in ('claude', 'codex', 'kimi'));
alter table stories add column agent text
    constraint stories_agent_check check (agent in ('claude', 'codex', 'kimi'));
alter table bugs add column agent text
    constraint bugs_agent_check check (agent in ('claude', 'codex', 'kimi'));

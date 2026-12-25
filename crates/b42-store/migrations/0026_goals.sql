-- G4 B1 (SYS-50, SYS-51, ADR-0018): goals as tags in Postgres. A goal has a name, one demo
-- sentence and a state; a feature has at most one goal (the single column is the rule). Closing and
-- reopening is the goal pass (B4); until then every goal stays `open`.
-- Goal names are unique across all repositories (owner, 2026-12-25).
create table goals (
    id bigint generated always as identity primary key,
    name text not null unique check (btrim(name) <> ''),
    demo text not null check (btrim(demo) <> ''),
    state text not null default 'open' check (state in ('open', 'closed')),
    created_at timestamptz not null default now()
);

alter table features add column goal_id bigint references goals (id);
create index features_goal_id_idx on features (goal_id);
-- A dropped feature has no goal (owner, 2026-12-25): `store::save` clears the link with the drop.
alter table features add constraint features_dropped_has_no_goal
    check (state <> 'dropped' or goal_id is null);

-- `accepted` follows `built` (G4 Q3 A); written by the Accept step (B2). It is never a resume state.
alter table features drop constraint features_state_check;
alter table features add constraint features_state_check check (state in (
    'idea', 'shaped', 'intent-ok', 'designed', 'cut', 'cut-ok',
    'planned', 'building', 'built', 'accepted', 'exception', 'dropped'
));

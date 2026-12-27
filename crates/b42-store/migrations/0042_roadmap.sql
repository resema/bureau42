-- F149 (SYS-82, SYS-84, ADR-0030): the owner's order, the start of a feature and
-- the data of the Plan tab (arc42 05 "Data of the roadmap").

-- next_rank is the place in the owner's order, null is parked. started_at is
-- when the lane first claimed the feature.
alter table features
    add column next_rank bigint,
    add column started_at timestamptz;
create sequence features_next_rank_seq owned by features.next_rank;

-- At most one row: what both panes of the Plan tab share. The first writer
-- makes it, so a new database has no rows.
create table plan_view (
    id int primary key default 1 check (id = 1),
    feature_id bigint references features (id) on delete set null,
    link text,
    open_window text
);

-- A row without a feature is the default branch's, one with a feature is its
-- branch's before the merge.
create table requirements (
    repo_id bigint not null references repos (id),
    feature_id bigint references features (id) on delete cascade,
    id text not null,
    title text not null,
    text text not null,
    file text not null,
    -- for a SYS, the StR its entry names
    str_id text,
    unique nulls not distinct (repo_id, feature_id, id)
);

create table feature_requirements (
    feature_id bigint not null references features (id) on delete cascade,
    requirement_id text not null,
    primary key (feature_id, requirement_id)
);

create table requirement_heads (
    repo_id bigint not null references repos (id),
    feature_id bigint references features (id) on delete cascade,
    head text not null,
    unique nulls not distinct (repo_id, feature_id)
);

-- The switch (ADR-0030 point 6): what is under way counts as started. No
-- feature gets a rank.
update features f set started_at = now()
where f.state <> 'idea'
    or f.pr_number is not null
    or exists (
        select 1 from step_runs r where r.feature_id = f.id and r.step = 'shape'
    );

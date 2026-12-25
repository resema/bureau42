-- G4 B5 (SYS-53, SYS-54, ADR-0019): what the monitor knows about the default branch of each
-- registered repository, and the bug issues it opened or found for red acceptance tests.
create table monitor (
    repo_id bigint primary key references repos (id) on delete cascade,
    -- the head commit whose CI result has been read; null: read the head's result again
    judged_sha text,
    -- when the last daily run was started (the row's creation counts); null: due now
    daily_at timestamptz,
    -- the commit whose daily run is going on
    daily_sha text,
    -- one line for `b42 monitor` and the daemon's log
    status text not null default ''
);

create table monitor_bugs (
    feature_id bigint not null references features (id) on delete cascade,
    issue_number int not null,
    -- `<path>::<name>`, as in the issue's marker
    test text not null,
    opened_at timestamptz not null default now(),
    -- set when the issue is no longer open; the milestone stays open until then
    closed_at timestamptz,
    primary key (feature_id, issue_number, test)
);

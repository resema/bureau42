create table repos (
    id bigint generated always as identity primary key,
    name text not null unique,
    github text not null,
    default_branch text not null default 'main',
    created_at timestamptz not null default now()
);

create table bugs (
    id bigint generated always as identity primary key,
    repo_id bigint not null references repos (id),
    issue_number int not null,
    title text not null,
    body text not null default '',
    state text not null check (state in (
        'recorded', 'reproducing', 'red', 'fixing',
        'green', 'queued', 'done', 'exception'
    )),
    created_at timestamptz not null default now(),
    updated_at timestamptz not null default now(),
    unique (repo_id, issue_number)
);

-- SYS-9: the unique key forbids a rerun with the same input.
create table step_runs (
    id bigint generated always as identity primary key,
    bug_id bigint not null references bugs (id),
    step text not null check (step in ('reproduce', 'fix')),
    input_hash text not null,
    status text not null check (status in ('running', 'succeeded', 'failed')),
    model text,
    tokens_in bigint,
    tokens_out bigint,
    cache_read bigint,
    cache_write bigint,
    plan_usage numeric,
    wall_s numeric,
    started_at timestamptz not null default now(),
    ended_at timestamptz,
    unique (bug_id, step, input_hash)
);

create table queue_entries (
    id bigint generated always as identity primary key,
    repo_id bigint not null references repos (id),
    pr_number int not null,
    branch text not null,
    state text not null check (state in (
        'queued', 'updating', 'checking', 'merged', 'failed', 'cancelled'
    )),
    merged_sha text,
    detail text not null default '',
    created_at timestamptz not null default now(),
    updated_at timestamptz not null default now()
);

-- A PR has at most one entry in a non-final state.
create unique index queue_entries_one_open_per_pr
    on queue_entries (repo_id, pr_number)
    where state in ('queued', 'updating', 'checking');

create table inbox_items (
    id bigint generated always as identity primary key,
    kind text not null check (kind in (
        'intent', 'cut', 'question', 'exception'
    )),
    subject text not null,
    title text not null,
    body text not null default '',
    options text[] not null,
    answer text,
    answered_at timestamptz,
    created_at timestamptz not null default now(),
    check (answer is null or answer = any (options))
);

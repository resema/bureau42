-- #188: the one bug the owner put first (ADR-0043).

create table bug_first (
    bug_id bigint not null references bugs (id) on delete cascade,
    chosen_at timestamptz not null default now()
);

-- At most one row.
create unique index bug_first_one_row on bug_first ((true));

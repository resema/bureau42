-- F209 (ADR-0065): adoptions, the mark of a taken text and the mark of an
-- issue the owner was told about.

-- One row per adopted issue, replaced when adopted again (arc42 05).
create table adoptions (
    repo_id bigint not null references repos (id),
    issue_number int not null,
    title text not null,
    body text not null,
    changed_at timestamptz not null,
    adopted_at timestamptz not null default now(),
    primary key (repo_id, issue_number)
);

-- Null until the bug lane first takes the text for a step.
alter table bugs add column text_taken_at timestamptz;
update bugs b set text_taken_at = now()
    where b.state <> 'recorded'
    or exists (select 1 from step_runs r where r.bug_id = b.id);

-- The mark of a told issue is the "left alone" item of #183 itself. A forgotten
-- item stays in the Inbox's history and no longer counts as told.
alter table inbox_items
    add column told_forgotten boolean not null default false;

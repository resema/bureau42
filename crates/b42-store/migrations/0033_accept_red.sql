-- Accept's failed queue entries (owner decision 2026-12-25): one automatic second entry.
alter table accepts add column queue_retries int not null default 0;

-- G4 B3 (SYS-49): the red path. `fixing`: the bug issues of a red acceptance test are with the
-- bug lane. `red_rounds` counts the red runs that opened bugs, `bug_issues` holds their numbers.
alter table accepts drop constraint accepts_state_check;
alter table accepts add constraint accepts_state_check
    check (state in (
        'ready', 'testing', 'fixing', 'green', 'queued', 'accepted', 'exception', 'dropped'
    ));
alter table accepts add column red_rounds int not null default 0;
alter table accepts add column bug_issues int[] not null default '{}';

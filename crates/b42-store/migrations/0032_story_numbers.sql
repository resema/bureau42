-- ADR-0020: a story has a number in its cut plan (`n`) and the SYS it builds. Existing rows
-- take their position as the number. `n` may stay null for rows written around the loader;
-- readers then use the position.
alter table stories
    add column n integer check (n > 0),
    add column builds text[] not null default '{}';
update stories set n = position + 1;
create unique index stories_feature_n on stories (feature_id, n);

-- Every number an accepted plan of a feature gave, so a rerun of Cut cannot give it to another
-- story (the plan file only holds the latest version).
create table story_numbers (
    feature_id bigint not null references features (id) on delete cascade,
    n integer not null,
    story_id text not null,
    primary key (feature_id, n)
);

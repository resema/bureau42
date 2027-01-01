-- #386: why the last run of a story was refused, since when it has been refused and when it was
-- asked last; all null while it is not.
alter table stories
    add column refusal text,
    add column refused_since timestamptz,
    add column refused_at timestamptz;

-- SYS-13: a repo's live state can be removed, so an inbox item may name its repo.
alter table inbox_items add column repo_id bigint references repos (id);

-- #155: the owner answered `go on without`. The story is `dropped` and no longer keeps its
-- feature from `built`.
alter table stories add column left_out boolean not null default false;

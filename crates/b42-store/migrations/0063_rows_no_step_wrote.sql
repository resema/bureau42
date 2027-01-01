-- Bug #387: the Inbox item about rows that no step wrote, and what the owner accepted of them.
alter table features add column rows_item_id bigint;
alter table features add column spec_accepted boolean not null default false;
alter table stories add column run_accepted boolean not null default false;

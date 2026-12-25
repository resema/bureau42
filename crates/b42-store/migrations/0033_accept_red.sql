-- Accept's failed queue entries (owner decision 2026-12-25): one automatic second entry.
alter table accepts add column queue_retries int not null default 0;

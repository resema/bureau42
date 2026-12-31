-- #319: an accepted feature's issue is closed by the Accept lane. False until that succeeded (or
-- the issue was found closed), so a later pass tries again. Features accepted before this get the
-- same check once.
alter table accepts add column issue_closed boolean not null default false;

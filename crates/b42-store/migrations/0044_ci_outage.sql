-- #182: CI that does not start. JSON: whether the owner has the Inbox item, and the commits
-- that wait for CI (`b42_bug::ci_outage`); null when no outage was ever seen.

alter table repos add column ci_outage text;

-- SYS-54: the commit the reproduce branch started from. A bug for a red acceptance test
-- tolerates the tests that are red there already.
alter table bugs add column base_sha text;

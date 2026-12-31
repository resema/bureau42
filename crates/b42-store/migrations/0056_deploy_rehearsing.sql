-- Feature #199 (SYS-132, SYS-134, ADR-0058): a deploy is rehearsed after the build and before
-- it holds new work.
alter table deploys drop constraint deploys_state_check;
alter table deploys add constraint deploys_state_check check (state in (
    'building', 'rehearsing', 'waiting', 'backup', 'trial', 'switching', 'checking',
    'rolling_back', 'done', 'failed', 'rolled_back'
));

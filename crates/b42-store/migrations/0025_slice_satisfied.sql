-- ASSUMPTION (owner's decision, 24 Dec; no ID yet): a slice whose behaviour is already on the
-- default branch ends `satisfied`: terminal like `shipped`, with no branch and no pull request.
alter table slices drop constraint slices_state_check;
alter table slices add constraint slices_state_check
    check (state in (
        'waiting', 'ready', 'testing', 'building', 'green', 'queued', 'shipped', 'satisfied',
        'exception', 'dropped'
    ));

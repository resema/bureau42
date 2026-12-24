-- G3 B3 (SYS-36, SYS-40): slice queueing and the Resolve step.
--
-- ASSUMPTION: 0024 is the next free number; the Codex design reserved it for its S4, which is
-- not started. If S4 lands first, one of the two renumbers before it merges.
alter table step_runs drop constraint step_runs_step_check;
alter table step_runs add constraint step_runs_step_check
    check (step in (
        'reproduce', 'fix', 'shape', 'design', 'cut', 'rebase', 'check', 'test', 'build',
        'resolve'
    ));

alter table slices
    -- the merge queue entry of the slice's pull request (`queued`)
    add column queue_entry_id bigint,
    -- Resolve runs since the last time the queue took the pull request (at most one is
    -- automatic, as the lane's `retries` for the other steps)
    add column resolves int not null default 0,
    -- the merge commit on the default branch once the slice is `shipped`
    add column merge_sha text;

-- An exception raised while `queued` (the queue failed twice, or Resolve failed) goes back there.
alter table slices drop constraint slices_resume_state_check;
alter table slices add constraint slices_resume_state_check
    check (resume_state in ('ready', 'building', 'queued'));

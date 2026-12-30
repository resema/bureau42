-- Bug #205: an exception over a merge conflict resumes in `queued`, where the lane merges
-- `main` into the bug branch again.
alter table bugs drop constraint bugs_resume_state_check;
alter table bugs add constraint bugs_resume_state_check
    check (resume_state in ('recorded', 'red', 'queued'));

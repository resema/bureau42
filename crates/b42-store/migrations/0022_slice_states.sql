-- G3 B1 (SYS-37, SYS-41): the slice states of G3 design section 2 plus `green` (PR open, CI green,
-- waiting for the queue; written by B2), and the feature
-- states `building` and `built`. The transition rule for features lives in
-- b42-feature (`state::allowed`); the checks below only keep a typo out of the columns.
alter table slices add constraint slices_state_check
    check (state in (
        'waiting', 'ready', 'testing', 'building', 'green', 'queued', 'shipped',
        'exception', 'dropped'
    ));
-- `if not exists`: B2 (0021) adds branch and pr_number too.
alter table slices
    add column if not exists pr_number int,
    add column if not exists branch text,
    add column if not exists started_at timestamptz,
    add column if not exists shipped_at timestamptz;

alter table features drop constraint features_state_check;
alter table features add constraint features_state_check check (state in (
    'idea', 'shaped', 'intent-ok', 'designed', 'cut', 'cut-ok',
    'planned', 'building', 'built', 'exception', 'dropped'
));
-- An exception raised while planned or building goes back there.
alter table features drop constraint features_resume_state_check;
alter table features add constraint features_resume_state_check check (resume_state in (
    'idea', 'shaped', 'intent-ok', 'designed', 'cut', 'cut-ok', 'planned', 'building'
));

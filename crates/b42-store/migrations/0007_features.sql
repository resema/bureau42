-- G2 slice F1 (SYS-16): the features table. Intake inserts `idea`; the later
-- slices (Shape, Design, Cut) move the state. The transition rule lives in
-- b42-feature, the check below only keeps a typo out of the column.
create table features (
    id bigint generated always as identity primary key,
    repo_id bigint not null references repos (id),
    issue_number int not null,
    title text not null,
    body text not null default '',
    state text not null default 'idea' check (state in (
        'idea', 'shaped', 'intent-ok', 'designed', 'cut', 'cut-ok',
        'planned', 'exception', 'dropped'
    )),
    -- the state an exception goes back to
    resume_state text check (resume_state in (
        'idea', 'shaped', 'intent-ok', 'designed', 'cut', 'cut-ok'
    )),
    pr_number int,
    created_at timestamptz not null default now(),
    updated_at timestamptz not null default now(),
    unique (repo_id, issue_number)
);

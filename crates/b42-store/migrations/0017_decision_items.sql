-- U10 (UI design Q6 B): an open question of a decision PR is an inbox item of
-- kind `decision`. `decision_items` ties the item to its place in the PR's
-- document: one row per (repo, PR, document, question), so a pass never raises
-- the same question twice.
alter table inbox_items drop constraint inbox_items_kind_check;
alter table inbox_items add constraint inbox_items_kind_check check (kind in (
    'intent', 'cut', 'question', 'exception', 'decision'
));

create table decision_items (
    inbox_item_id bigint primary key references inbox_items (id),
    repo_id bigint not null references repos (id),
    pr_number int not null,
    path text not null,
    q_id text not null,
    -- Questions of the PR that are still open, and all of its questions
    -- (refreshed every pass while the item is open).
    open_count int not null,
    total_count int not null,
    -- Set when the answer is in the PR's document (or someone decided it there).
    committed_at timestamptz,
    unique (repo_id, pr_number, path, q_id)
);

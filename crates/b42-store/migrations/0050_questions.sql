-- SYS-141: one row per question a step marked in its handoff (arc42 08, "Questions to the
-- owner"). Answer and note stay on the Inbox item.

create table questions (
    inbox_item_id bigint primary key references inbox_items (id) on delete cascade,
    bug_id bigint references bugs (id) on delete cascade,
    feature_id bigint references features (id) on delete cascade,
    -- null for a feature and for its acceptance (step `accept`)
    story_id text,
    step text not null,
    -- place of the question in its handoff, from 1
    seq int not null,
    question text not null,
    -- the handoff file; `branch` is null when it was never committed
    branch text,
    path text not null,
    -- when the answer was written; null until then
    settled_at timestamptz,
    check (num_nonnulls(bug_id, feature_id) = 1),
    check (story_id is null or feature_id is not null)
);

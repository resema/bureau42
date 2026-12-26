-- F141 (ADR-0023, arc42 05 "Data"): Inbox items of kind `stuck`, and what has had one.

alter table inbox_items drop constraint inbox_items_kind_check;
alter table inbox_items add constraint inbox_items_kind_check check (kind in (
    'intent', 'cut', 'question', 'exception', 'decision', 'permission', 'deploy', 'stuck'
));

-- One row per stuck thing that has had an item. `key` and `since` name one time of being stuck.
create table stuck_things (
    key text primary key,
    since timestamptz,
    inbox_item_id bigint not null references inbox_items (id)
);

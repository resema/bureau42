-- #425: the lanes unlink an item from its record once they read the answer. The
-- item keeps what it was about, so that a replay can still classify it. Items
-- unlinked before this migration stay empty.
alter table inbox_items
    add column thing_kind text
        check (thing_kind in ('bug', 'feature', 'story', 'accept')),
    add column thing_id bigint,
    add column thing_story text;

-- Arguments: the kind, and the column of the record that holds `thing_id`.
create function keep_item_thing() returns trigger language plpgsql as $$
declare
    record jsonb := to_jsonb(old);
begin
    update inbox_items set
        thing_kind = tg_argv[0],
        thing_id = (record ->> tg_argv[1])::bigint,
        thing_story =
            case when tg_argv[0] = 'story' then record ->> 'story_id' end
    where id = old.inbox_item_id;
    return null;
end $$;

create trigger keep_item_thing after update of inbox_item_id on bugs
    for each row when (old.inbox_item_id is distinct from new.inbox_item_id)
    execute function keep_item_thing('bug', 'id');
create trigger keep_item_thing after update of inbox_item_id on features
    for each row when (old.inbox_item_id is distinct from new.inbox_item_id)
    execute function keep_item_thing('feature', 'id');
create trigger keep_item_thing after update of inbox_item_id on stories
    for each row when (old.inbox_item_id is distinct from new.inbox_item_id)
    execute function keep_item_thing('story', 'feature_id');
create trigger keep_item_thing after update of inbox_item_id on accepts
    for each row when (old.inbox_item_id is distinct from new.inbox_item_id)
    execute function keep_item_thing('accept', 'feature_id');

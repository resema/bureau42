-- F184: Inbox items of kind `refused`.

alter table inbox_items drop constraint inbox_items_kind_check;
alter table inbox_items add constraint inbox_items_kind_check check (kind in (
    'intent', 'cut', 'question', 'exception', 'decision', 'permission', 'deploy', 'stuck',
    'refused'
));

-- G5.B5 (SYS-62, ADR-0021): a queue entry that waits for the owner's word on protected paths
-- stays `queued` and names its Inbox item; `ask_fingerprint` is what the item asked about.
-- 0037 is taken by G5.B2.
alter table queue_entries add column ask_item_id bigint references inbox_items (id);
alter table queue_entries add column ask_fingerprint text;

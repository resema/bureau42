-- #259: since when a story has waited for a story slot; null while it does not.
alter table stories add column slot_wait_since timestamptz;

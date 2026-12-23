-- G2 F3 (SYS-20, ADR-0006): an answer can carry a free-text note. `send back`
-- requires one; the lane reads it as the rerun's new input.
alter table inbox_items add column note text;

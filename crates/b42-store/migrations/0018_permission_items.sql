-- An interactive run's permission prompts become inbox items (ADR-0010): kind `permission`.
-- Another change (U10) adds kind `decision` in 0017 to the same check. This migration drops
-- and recreates the check as the superset of all kinds, so either merge order ends with the
-- same constraint.
alter table inbox_items drop constraint if exists inbox_items_kind_check;
alter table inbox_items add constraint inbox_items_kind_check check (kind in (
    'intent', 'cut', 'question', 'exception', 'decision', 'permission'
));

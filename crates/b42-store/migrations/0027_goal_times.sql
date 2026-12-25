-- G4 B4 (SYS-52): the goal pass writes the time of each change, so the report can show it.
-- `closed_at` is set when the goal closes and cleared when it reopens; `reopened_at` is the time of
-- the last reopening (null until a goal has reopened).
alter table goals add column closed_at timestamptz;
alter table goals add column reopened_at timestamptz;

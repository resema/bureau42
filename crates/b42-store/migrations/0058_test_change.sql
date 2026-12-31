-- Bug #366: when the Test or Reproduce run that made an approved test change was accepted;
-- null until then, and for every other question.
alter table questions add column applied_at timestamptz;

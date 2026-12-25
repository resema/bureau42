-- G4 B7: a reopening clears `closed_at`, and the Demo bar times the first close. The milestone
-- pass sets this once and never clears it.
alter table milestones add column first_closed_at timestamptz;

-- A milestone that never reopened was closed once, at `closed_at`; for a reopened one the first
-- close is not known.
update milestones set first_closed_at = closed_at where reopened_at is null;

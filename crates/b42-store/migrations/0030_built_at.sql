-- The moment a feature entered `built`, kept when Accept moves it on; `b42 feature report`
-- measures the G3 bar to it.
alter table features add column built_at timestamptz;

-- ASSUMPTION: for rows from before this column, a `built` feature was built at `updated_at`
-- (what the report used), and an `accepted` one when its `accepts` row was inserted (the daemon
-- does that right after `built`, so it is a little late at best).
update features set built_at = updated_at where state = 'built';
update features f set built_at = a.started_at
    from accepts a where a.feature_id = f.id and f.state = 'accepted';

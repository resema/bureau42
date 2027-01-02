-- The run's mode, decided once by the runner (ADR-0069). A session id no longer
-- says it: a CLI may choose its own id, or report none.
alter table step_runs add column interactive boolean not null default false;

-- Until now only interactive runs had a session id.
update step_runs set interactive = true where session_id is not null;

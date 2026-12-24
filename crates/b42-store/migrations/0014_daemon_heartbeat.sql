-- U3: the daemon writes its last pass here on every pass; `b42 board` and
-- `b42 status --line` read it. One row, never more.
create table daemon_heartbeat (
    id int primary key check (id = 1),
    at timestamptz not null
);

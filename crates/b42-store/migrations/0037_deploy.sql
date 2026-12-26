-- G5.B2 (SYS-64 to SYS-66, ADR-0022): `b42 deploy` and its Inbox item.

-- One row while a deploy holds new steps and merges.
create table deploy_hold (
    id int primary key check (id = 1),
    sha text not null,
    since timestamptz not null default now()
);

-- One row per deploy, a mirror of the journal under B42_HOME (the journal survives a restore
-- of this database).
create table deploys (
    id bigint primary key,
    sha text not null,
    prev_sha text not null,
    state text not null check (state in (
        'building', 'waiting', 'backup', 'trial', 'switching', 'checking', 'rolling_back',
        'done', 'failed', 'rolled_back'
    )),
    reason text not null default '',
    migrates boolean not null default false,
    updated_at timestamptz not null default now()
);

alter table inbox_items drop constraint inbox_items_kind_check;
alter table inbox_items add constraint inbox_items_kind_check check (kind in (
    'intent', 'cut', 'question', 'exception', 'decision', 'permission', 'deploy'
));

-- The commit a `deploy` item offers.
create table deploy_offers (
    inbox_item_id bigint primary key references inbox_items (id),
    sha text not null unique,
    started boolean not null default false
);

-- The commit the running daemon was released from.
alter table daemon_heartbeat add column sha text;

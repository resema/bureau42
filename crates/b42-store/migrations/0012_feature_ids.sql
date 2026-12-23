-- G2: ID blocks reserved per feature, so two features shaped in parallel never
-- number their StR, SYS or ADR entries alike. One row per feature and kind;
-- `first` and `count` give the block `first .. first + count - 1`. A repo's
-- blocks never overlap: the reserving code takes a lock per repo (see
-- `b42_feature::ids::reserve`). Gaps are allowed; IDs are never renumbered.
create table feature_ids (
    feature_id bigint not null references features (id) on delete cascade,
    kind text not null check (kind in ('StR', 'SYS', 'ADR')),
    first int not null check (first >= 1),
    count int not null check (count >= 1),
    primary key (feature_id, kind)
);

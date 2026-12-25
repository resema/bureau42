-- Owner's decision, 25 Dec (no ID): the existing tests a slice changes, from `changes_tests` in
-- slices.toml.
alter table slices add column changes_tests text[] not null default '{}';

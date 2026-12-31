-- F188 (story plan-bugs): a bug selected in the Plan tab, stored instead of
-- the selected feature (arc42 05 "Plan tab").
alter table plan_view
    add column bug_id bigint references bugs (id) on delete set null;

-- ADR-0020 (owner, 2026-12-25): the product goal is a milestone, a slice is a story. Only names
-- change; every row stays. No step name, state or kind holds an old word.
alter table goals rename to milestones;
alter sequence goals_id_seq rename to milestones_id_seq;
alter table milestones rename constraint goals_pkey to milestones_pkey;
alter table milestones rename constraint goals_name_key to milestones_name_key;
alter table milestones rename constraint goals_name_check to milestones_name_check;
alter table milestones rename constraint goals_demo_check to milestones_demo_check;
alter table milestones rename constraint goals_state_check to milestones_state_check;

alter table features rename column goal_id to milestone_id;
alter table features rename constraint features_goal_id_fkey to features_milestone_id_fkey;
alter table features rename constraint features_dropped_has_no_goal
    to features_dropped_has_no_milestone;
alter index features_goal_id_idx rename to features_milestone_id_idx;

alter table slices rename to stories;
alter table stories rename column slice_id to story_id;
alter table stories rename constraint slices_pkey to stories_pkey;
alter table stories rename constraint slices_feature_id_fkey to stories_feature_id_fkey;
alter table stories rename constraint slices_state_check to stories_state_check;
alter table stories rename constraint slices_resume_state_check to stories_resume_state_check;

alter table step_runs rename column slice_id to story_id;

-- The subject of a story's exception item is read back by `b42 feature report`.
-- `stories.branch` keeps a stored `slice/<n>/<id>`: the lane works on the stored name.
update inbox_items set subject = regexp_replace(subject, '^(feature #[0-9]+) slice ', '\1 story ')
    where subject ~ '^feature #[0-9]+ slice ';

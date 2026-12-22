-- S3: why a step run ended and where its transcript lives.
alter table step_runs
    add column exit_reason text,
    add column transcript_path text;

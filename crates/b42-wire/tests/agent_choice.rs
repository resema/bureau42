//! F407 (SYS-213): the gate judges the limit of the chosen agent, not the step's.
mod common;

use b42_agents::{AgentTable, Registry};
use b42_bug::ports::Step;
use b42_feature::ports::StepGate;
use b42_store::agent_choice::{self, Target};
use b42_wire::gate::RegistryGate;
use common::TestDb;

#[tokio::test]
async fn f407_a_run_waits_on_the_chosen_agents_plan_and_takes_no_other_cli() {
    let db = TestDb::migrated().await;
    let repo = db.repo("demo", "o/r").await;
    let feature: i64 = sqlx::query_scalar(
        "insert into features (repo_id, issue_number, title, body, state) \
         values ($1, 4, 't', '', 'idea') returning id",
    )
    .bind(repo)
    .fetch_one(&db.pool)
    .await
    .unwrap();
    // Claude has room; Codex's one run of the window is taken.
    b42_testdb::seed_usage_reading(&db.pool, 0.0).await;
    sqlx::query(
        "insert into step_runs (feature_id, step, input_hash, status, model, agent, \
         counted_plan) values ($1, 'shape', 'h', 'succeeded', '', 'codex', true)",
    )
    .bind(feature)
    .execute(&db.pool)
    .await
    .unwrap();
    let table = "[agent.steps.test]\nagent = \"claude\"\n\
                 [agent.login.codex]\nauth = \"plan\"\nruns = 1\nhours = 5\n";
    let registry = Registry::from_table(AgentTable::parse(table).unwrap()).unwrap();
    let gate = RegistryGate::new(db.pool.clone(), registry, 2.0);
    let story = Target::Story(feature, "a".into());

    assert_eq!(
        gate.waits_of(Step::Test, story.clone()).await.unwrap(),
        None
    );
    agent_choice::set(&db.pool, &Target::Feature(feature), Some("codex"))
        .await
        .unwrap();
    let why = gate
        .waits_of(Step::Test, story)
        .await
        .unwrap()
        .expect("Codex's window is full");
    assert!(why.contains("codex plan"), "{why}");
    // The step alone is still the config's.
    assert_eq!(gate.waits(Step::Test).await.unwrap(), None);
    db.drop().await;
}

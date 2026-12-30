//! Bug #247: a card said it waits for the owner while no Inbox item was open
//! to answer.

mod common;

use b42_board::db::load_plan;
use b42_board::plan::PlanApp;
use b42_board::plan_render;
use common::TestDb;

/// The roadmap with one started feature, F230, in `state` and without an Inbox
/// item. Wide, so that no card text is cut off.
async fn roadmap_without_an_item(state: &str) -> String {
    let db = TestDb::migrated().await;
    db.exec("insert into repos (name, github) values ('demo', 'o/demo')")
        .await
        .unwrap();
    db.exec(&format!(
        "insert into features (repo_id, issue_number, title, state, started_at) \
         select id, 230, 'export', '{state}', now() from repos"
    ))
    .await
    .unwrap();
    let app = PlanApp::new(load_plan(&db.pool).await.unwrap());
    let text = plan_render::frame_text(&app, 300, 20);
    db.drop().await;
    assert!(text.contains("F230 export"), "the card is shown:\n{text}");
    text
}

#[tokio::test]
async fn bug247_a_cut_card_without_an_item_names_the_check_not_the_owner() {
    let text = roadmap_without_an_item("cut").await;
    // The header says `later · waits for you`; only a card has the colon.
    assert!(
        !text.contains("waits for you:"),
        "nothing to approve:\n{text}"
    );
    assert!(text.contains("Check"), "waits for the Check step:\n{text}");
}

#[tokio::test]
async fn bug247_a_shaped_card_without_an_item_does_not_wait_for_the_owner() {
    let text = roadmap_without_an_item("shaped").await;
    assert!(
        !text.contains("waits for you:"),
        "nothing to approve:\n{text}"
    );
}

//! SYS-66: the `deploy` item of the Inbox, with a fake GitHub.

mod common;

use async_trait::async_trait;
use b42_bug::ports::RepoRef;
use b42_inbox::{Notifier, store};
use b42_wire::deploy::{MainState, Offers};
use common::TestDb;
use std::sync::Mutex;

struct Main {
    head: Mutex<(String, bool)>,
}

impl Main {
    fn set(&self, sha: &str, green: bool) {
        *self.head.lock().unwrap() = (sha.into(), green);
    }
}

#[async_trait]
impl MainState for Main {
    async fn head(&self, _: &RepoRef) -> anyhow::Result<(String, bool)> {
        Ok(self.head.lock().unwrap().clone())
    }

    async fn titles(&self, _: &RepoRef, base: &str, head: &str) -> anyhow::Result<Vec<String>> {
        // `behind` is a commit the running one already has; so is `aaaaaaaaaa` for `bbbbbbbbbb`.
        Ok(match head {
            "behind" => vec![],
            "aaaaaaaaaa" if base == "bbbbbbbbbb" => vec![],
            _ => vec![format!("#7 fix: in {head}")],
        })
    }

    async fn migrations(&self, _: &RepoRef, at: &str) -> anyhow::Result<Vec<String>> {
        Ok(match at {
            "bbbbbbbbbb" => vec!["0001.sql".into(), "0002.sql".into()],
            _ => vec!["0001.sql".into()],
        })
    }
}

struct Quiet;

impl Notifier for Quiet {
    fn notify(&self, _: &str, _: &str) {}
}

#[tokio::test]
async fn sys66_one_item_offers_a_green_main_and_only_approve_deploys() {
    let db = TestDb::migrated().await;
    db.repo("bureau42", "o/bureau42").await;
    let main = Main {
        head: Mutex::new(("running".into(), true)),
    };
    let started = Mutex::new(Vec::<String>::new());
    let start = |sha: &str| -> anyhow::Result<()> {
        started.lock().unwrap().push(sha.into());
        Ok(())
    };
    let offers = Offers {
        pool: &db.pool,
        host: &main,
        notifier: &Quiet,
        repo: "o/bureau42",
        running: "running",
        start: &start,
    };
    let open = || async { store::list(&db.pool, false).await.unwrap() };

    for (sha, green) in [("running", true), ("aaaaaaaaaa", false), ("behind", true)] {
        main.set(sha, green);
        offers.pass().await.unwrap();
        assert!(open().await.is_empty(), "{sha}");
    }

    main.set("aaaaaaaaaa", true);
    offers.pass().await.unwrap();
    offers.pass().await.unwrap();
    let items = open().await;
    assert_eq!(items.len(), 1);
    assert_eq!(
        (items[0].kind.as_str(), items[0].title.as_str()),
        ("deploy", "Deploy aaaaaaa")
    );
    assert_eq!(items[0].options, ["approve", "later"]);
    assert!(items[0].body.contains("#7 fix: in aaaaaaaaaa"));
    assert!(items[0].body.contains("No database migration."));

    // A newer green main replaces the open item.
    main.set("bbbbbbbbbb", true);
    offers.pass().await.unwrap();
    let items = open().await;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title, "Deploy bbbbbbb");
    assert!(items[0].body.contains("Database migrations: 0002.sql."));

    // `later` waits for the next green main; nothing is deployed.
    store::answer(&db.pool, items[0].id, "later", None)
        .await
        .unwrap();
    offers.pass().await.unwrap();
    assert!(open().await.is_empty());
    assert!(started.lock().unwrap().is_empty());

    main.set("cccccccccc", true);
    offers.pass().await.unwrap();
    store::answer(&db.pool, open().await[0].id, "approve", None)
        .await
        .unwrap();
    offers.pass().await.unwrap();
    offers.pass().await.unwrap();
    assert_eq!(*started.lock().unwrap(), ["cccccccccc"]);

    // While a deploy holds, nothing is offered.
    b42_store::hold::set(&db.pool, "cccccccccc").await.unwrap();
    main.set("dddddddddd", true);
    offers.pass().await.unwrap();
    assert!(open().await.is_empty());
}

/// The offers not marked started.
async fn waiting(db: &TestDb) -> Vec<String> {
    sqlx::query_scalar("select sha from deploy_offers where not started order by 1")
        .fetch_all(&db.pool)
        .await
        .unwrap()
}

/// Bug #275: the running build moved past the offered commit before the offer was started.
#[tokio::test]
async fn sys66_an_approved_offer_the_running_build_contains_is_not_deployed() {
    let db = TestDb::migrated().await;
    db.repo("bureau42", "o/bureau42").await;
    let main = Main {
        head: Mutex::new(("aaaaaaaaaa".into(), true)),
    };
    let started = Mutex::new(Vec::<String>::new());
    let start = |sha: &str| -> anyhow::Result<()> {
        started.lock().unwrap().push(sha.into());
        Ok(())
    };
    let before = Offers {
        pool: &db.pool,
        host: &main,
        notifier: &Quiet,
        repo: "o/bureau42",
        running: "running",
        start: &start,
    };
    before.pass().await.unwrap();
    let item = store::list(&db.pool, false).await.unwrap()[0].id;
    store::answer(&db.pool, item, "approve", None)
        .await
        .unwrap();

    // `bbbbbbbbbb` was deployed by hand; its daemon finds the approved offer.
    main.set("bbbbbbbbbb", true);
    let after = Offers {
        running: "bbbbbbbbbb",
        ..before
    };
    after.pass().await.unwrap();

    assert_eq!(*started.lock().unwrap(), Vec::<String>::new());
    assert!(waiting(&db).await.is_empty());
}

/// Bug #275: of several approved offers only the newest is deployed.
#[tokio::test]
async fn sys66_of_several_approved_offers_only_the_newest_is_deployed() {
    let db = TestDb::migrated().await;
    db.repo("bureau42", "o/bureau42").await;
    let main = Main {
        head: Mutex::new(("running".into(), true)),
    };
    for sha in ["aaaaaaaaaa", "bbbbbbbbbb"] {
        sqlx::query(
            "with i as (insert into inbox_items (kind, subject, title, body, options, answer) \
             values ('deploy', 'bureau42', $1, '', '{approve,later}', 'approve') returning id) \
             insert into deploy_offers (inbox_item_id, sha) select id, $1 from i",
        )
        .bind(sha)
        .execute(&db.pool)
        .await
        .unwrap();
    }
    let started = Mutex::new(Vec::<String>::new());
    let start = |sha: &str| -> anyhow::Result<()> {
        started.lock().unwrap().push(sha.into());
        Ok(())
    };
    let offers = Offers {
        pool: &db.pool,
        host: &main,
        notifier: &Quiet,
        repo: "o/bureau42",
        running: "running",
        start: &start,
    };

    offers.pass().await.unwrap();

    assert_eq!(*started.lock().unwrap(), ["bbbbbbbbbb"]);
    assert!(waiting(&db).await.is_empty());
}

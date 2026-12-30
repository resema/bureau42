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
        // `behind` is a commit the running one already has; `newer` has every commit.
        Ok(match (base, head) {
            (_, "behind") | ("newer", _) => vec![],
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

/// #275: an offer approved while a newer build went live is not deployed: that would go back.
#[tokio::test]
async fn bug275_an_approved_offer_the_running_build_has_is_not_deployed() {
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
    let old = Offers {
        pool: &db.pool,
        host: &main,
        notifier: &Quiet,
        repo: "o/bureau42",
        running: "running",
        start: &start,
    };
    old.pass().await.unwrap();
    let items = store::list(&db.pool, false).await.unwrap();
    store::answer(&db.pool, items[0].id, "approve", None)
        .await
        .unwrap();

    // Meanwhile `newer` went live by `b42 deploy --main`; the new daemon sees the approval.
    let new = Offers {
        running: "newer",
        ..old
    };
    new.pass().await.unwrap();
    new.pass().await.unwrap();
    assert!(started.lock().unwrap().is_empty());
}
